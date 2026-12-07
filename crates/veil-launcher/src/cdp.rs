use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::oneshot;
use tokio::time::sleep;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, warn};
use veil_core::{FingerprintConfig, OsType, Result, VeilError};
use veil_stealth::{build_stealth_script, build_worker_stealth_script};

#[derive(Debug, Clone)]
pub struct CdpEndpoints {
    pub browser_ws_url: String,
    pub page_ws_url: String,
}

#[derive(Debug, Deserialize)]
struct VersionResp {
    #[serde(rename = "webSocketDebuggerUrl")]
    web_socket_debugger_url: String,
}

pub struct CdpGuardHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl CdpGuardHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for CdpGuardHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

static CDP_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn cdp_http_client() -> Result<&'static reqwest::Client> {
    if let Some(c) = CDP_HTTP_CLIENT.get() {
        return Ok(c);
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| VeilError::Launcher(e.to_string()))?;
    let _ = CDP_HTTP_CLIENT.set(client);
    Ok(CDP_HTTP_CLIENT.get().expect("initialized"))
}

/// Poll CDP `/json/version` until the browser WebSocket URL is ready.
pub async fn wait_for_cdp_endpoint(port: u16, timeout: Duration) -> Result<CdpEndpoints> {
    let client = cdp_http_client()?;
    let deadline = tokio::time::Instant::now() + timeout;
    let version_url = format!("http://127.0.0.1:{port}/json/version");
    let intervals_ms = [15u64, 25, 40, 60];
    let mut attempt = 0usize;

    loop {
        if let Ok(v_resp) = client.get(&version_url).send().await {
            if let Ok(ver) = v_resp.json::<VersionResp>().await {
                if !ver.web_socket_debugger_url.is_empty() {
                    return Ok(CdpEndpoints {
                        browser_ws_url: ver.web_socket_debugger_url,
                        page_ws_url: String::new(),
                    });
                }
            }
        }

        if tokio::time::Instant::now() >= deadline {
            return Err(VeilError::Launcher(format!(
                "timed out waiting for Chromium CDP endpoint on port {port}"
            )));
        }
        let delay = intervals_ms[attempt.min(intervals_ms.len() - 1)];
        attempt += 1;
        sleep(Duration::from_millis(delay)).await;
    }
}

fn build_user_agent_metadata(fp: &FingerprintConfig) -> Value {
    let major = fp.browser_version.split('.').next().unwrap_or("136");
    let (platform_name, arch) = match fp.os {
        OsType::Windows => ("Windows", "x86"),
        OsType::MacOS => ("macOS", "arm"),
        OsType::Linux => ("Linux", "x86"),
    };

    let platform_version = if fp.os == OsType::Windows && cfg!(target_os = "windows") {
        let host_ver = veil_core::detect_host_windows_platform_version();
        if host_ver != "10.0.0" && fp.os_version == "10.0.0" {
            host_ver
        } else {
            fp.os_version.as_str()
        }
    } else {
        fp.os_version.as_str()
    };

    json!({
        "brands": [
            { "brand": "Chromium", "version": major },
            { "brand": "Google Chrome", "version": major },
            { "brand": "Not_A Brand", "version": "24" }
        ],
        "fullVersionList": [
            { "brand": "Chromium", "version": &fp.browser_version },
            { "brand": "Google Chrome", "version": &fp.browser_version },
            { "brand": "Not_A Brand", "version": "24.0.0.0" }
        ],
        "platform": platform_name,
        "platformVersion": platform_version,
        "architecture": arch,
        "model": "",
        "mobile": false,
        "bitness": "64",
        "wow64": false
    })
}

async fn feed_flat_cmd(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    id: &mut u64,
    session_id: Option<&str>,
    method: &str,
    params: Value,
) -> Result<()> {
    *id += 1;
    let mut payload = json!({
        "id": *id,
        "method": method,
        "params": params,
    });
    if let Some(sid) = session_id {
        payload["sessionId"] = json!(sid);
    }
    ws.feed(Message::Text(payload.to_string().into()))
        .await
        .map_err(|e| VeilError::Launcher(format!("CDP feed {method} failed: {e}")))
}

async fn send_flat_cmd(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    id: &mut u64,
    session_id: Option<&str>,
    method: &str,
    params: Value,
) -> Result<()> {
    feed_flat_cmd(ws, id, session_id, method, params).await?;
    ws.flush()
        .await
        .map_err(|e| VeilError::Launcher(format!("CDP flush {method} failed: {e}")))
}

struct PreparedCdpConfig {
    ua_override_params: Value,
    timezone_params: Option<Value>,
    locale_params: Option<Value>,
    geo_params: Option<Value>,
    hc_params: Value,
}

impl PreparedCdpConfig {
    fn from_fingerprint(fp: &FingerprintConfig) -> Self {
        let accept_lang = if fp.languages.is_empty() {
            "en-US,en".to_string()
        } else {
            fp.languages.join(",")
        };
        let ua_override_params = json!({
            "userAgent": fp.user_agent,
            "acceptLanguage": accept_lang,
            "platform": fp.platform,
            "userAgentMetadata": build_user_agent_metadata(fp),
        });
        let timezone_params = (!fp.timezone.trim().is_empty())
            .then(|| json!({ "timezoneId": fp.timezone }));
        let locale_params = fp
            .languages
            .first()
            .map(|locale| json!({ "locale": locale }));
        let geo_params = fp.geolocation.as_ref().map(|geo| {
            json!({
                "latitude": geo.latitude,
                "longitude": geo.longitude,
                "accuracy": geo.accuracy.max(10.0),
            })
        });
        let hc_params = json!({ "hardwareConcurrency": fp.hardware_concurrency });

        Self {
            ua_override_params,
            timezone_params,
            locale_params,
            geo_params,
            hc_params,
        }
    }
}

fn auto_attach_params() -> Value {
    json!({
        "autoAttach": true,
        "waitForDebuggerOnStart": false,
        "flatten": true
    })
}

async fn apply_emulation_overrides(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    next_id: &mut u64,
    session_id: &str,
    cfg: &PreparedCdpConfig,
) -> Result<()> {
    feed_flat_cmd(
        ws,
        next_id,
        Some(session_id),
        "Emulation.setUserAgentOverride",
        cfg.ua_override_params.clone(),
    )
    .await?;

    if let Some(tz) = &cfg.timezone_params {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Emulation.setTimezoneOverride",
            tz.clone(),
        )
        .await?;
    }

    if let Some(locale) = &cfg.locale_params {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Emulation.setLocaleOverride",
            locale.clone(),
        )
        .await?;
    }

    if let Some(geo) = &cfg.geo_params {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Emulation.setGeolocationOverride",
            geo.clone(),
        )
        .await?;
    }

    feed_flat_cmd(
        ws,
        next_id,
        Some(session_id),
        "Emulation.setHardwareConcurrencyOverride",
        cfg.hc_params.clone(),
    )
    .await?;

    Ok(())
}

async fn apply_to_page_or_frame(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    next_id: &mut u64,
    session_id: &str,
    cfg: &PreparedCdpConfig,
    is_page: bool,
    script: &str,
    inject_js: bool,
    resume_debugger: bool,
    navigate_to: Option<&str>,
) -> Result<()> {
    // Enable Page domain + nested autoAttach only for top-level pages; avoid pausing child frames/workers.
    if is_page {
        feed_flat_cmd(ws, next_id, Some(session_id), "Page.enable", json!({})).await?;
    }
    if inject_js && !script.is_empty() {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": script, "runImmediately": navigate_to.is_none() }),
        )
        .await?;
    }

    apply_emulation_overrides(ws, next_id, session_id, cfg).await?;

    if is_page {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Target.setAutoAttach",
            auto_attach_params(),
        )
        .await?;
    }

    if resume_debugger {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Runtime.runIfWaitingForDebugger",
            json!({}),
        )
        .await?;
    }

    if let Some(url) = navigate_to.filter(|u| !u.trim().is_empty()) {
        feed_flat_cmd(
            ws,
            next_id,
            Some(session_id),
            "Page.navigate",
            json!({ "url": url.trim() }),
        )
        .await?;
    }

    ws.flush()
        .await
        .map_err(|e| VeilError::Launcher(format!("CDP flush failed: {e}")))?;

    Ok(())
}

/// Keep a persistent browser-level CDP session alive so Emulation overrides and
/// `Page.addScriptToEvaluateOnNewDocument` remain active across the browser lifetime
/// and automatically apply to every new tab, iframe, and Web Worker without calling `Runtime.enable`.
pub async fn spawn_cdp_stealth_guard(
    browser_ws_url: &str,
    fp: FingerprintConfig,
    inject_js_via_cdp: bool,
    initial_navigate_url: Option<String>,
) -> Result<CdpGuardHandle> {
    let (mut ws, _) = connect_async(browser_ws_url)
        .await
        .map_err(|e| VeilError::Launcher(format!("failed to connect browser CDP ws: {e}")))?;

    let script = build_stealth_script(&fp);
    let worker_script = build_worker_stealth_script(&fp);
    let prepared_cfg = PreparedCdpConfig::from_fingerprint(&fp);
    let mut next_id = 0u64;

    // Auto-attach all existing and newly created targets without pausing on debugger start.
    send_flat_cmd(
        &mut ws,
        &mut next_id,
        None,
        "Target.setAutoAttach",
        auto_attach_params(),
    )
    .await?;
    let auto_attach_cmd_id = next_id;

    let (ready_tx, ready_rx) = oneshot::channel::<Result<()>>();
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

    tokio::spawn(async move {
        let mut ready_tx = Some(ready_tx);
        let mut navigated_initial = false;
        let mut last_nav_cmd_id: Option<u64> = None;
        let mut applied_sessions: HashSet<String> = HashSet::new();

        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    let _ = ws.close(None).await;
                    break;
                }
                msg = ws.next() => {
                    match msg {
                        Some(Ok(Message::Text(txt))) => {
                            let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                                continue;
                            };

                            if let Some(method) = val.get("method").and_then(|v| v.as_str()) {
                                if method == "Target.detachedFromTarget" {
                                    if let Some(sid) = val["params"]["sessionId"].as_str() {
                                        applied_sessions.remove(sid);
                                    }
                                    continue;
                                }
                                if method == "Target.attachedToTarget" {
                                    let params = &val["params"];
                                    let session_id = params["sessionId"].as_str().unwrap_or("");
                                    let target_type = params["targetInfo"]["type"].as_str().unwrap_or("");
                                    let waiting = params["waitingForDebugger"].as_bool().unwrap_or(false);

                                    if session_id.is_empty() {
                                        continue;
                                    }
                                    if !applied_sessions.insert(session_id.to_string()) {
                                        if waiting {
                                            let _ = send_flat_cmd(
                                                &mut ws,
                                                &mut next_id,
                                                Some(session_id),
                                                "Runtime.runIfWaitingForDebugger",
                                                json!({}),
                                            ).await;
                                        }
                                        continue;
                                    }

                                    if target_type == "page" || target_type == "iframe" {
                                        let is_page = target_type == "page";
                                        let is_first_page = is_page && !navigated_initial;
                                        let nav = if is_first_page {
                                            navigated_initial = true;
                                            initial_navigate_url.as_deref()
                                        } else {
                                            None
                                        };
                                        if let Err(err) = apply_to_page_or_frame(
                                            &mut ws,
                                            &mut next_id,
                                            session_id,
                                            &prepared_cfg,
                                            is_page,
                                            &script,
                                            inject_js_via_cdp,
                                            waiting,
                                            nav,
                                        ).await {
                                            warn!("failed to apply stealth to CDP {target_type}: {err}");
                                        } else if nav.is_some() {
                                            last_nav_cmd_id = Some(next_id);
                                        } else if last_nav_cmd_id.is_none() && is_page {
                                            last_nav_cmd_id = Some(next_id);
                                        }
                                    } else if matches!(target_type, "worker" | "service_worker" | "shared_worker") {
                                        if let Err(err) = apply_emulation_overrides(&mut ws, &mut next_id, session_id, &prepared_cfg).await {
                                            warn!("failed to apply emulation overrides to CDP {target_type}: {err}");
                                        }
                                        let _ = feed_flat_cmd(
                                            &mut ws,
                                            &mut next_id,
                                            Some(session_id),
                                            "Target.setAutoAttach",
                                            auto_attach_params(),
                                        ).await;
                                        if !worker_script.is_empty() {
                                            let _ = feed_flat_cmd(
                                                &mut ws,
                                                &mut next_id,
                                                Some(session_id),
                                                "Runtime.evaluate",
                                                json!({
                                                    "expression": &worker_script,
                                                    "silent": true
                                                }),
                                            ).await;
                                        }
                                        if waiting {
                                            let _ = feed_flat_cmd(
                                                &mut ws,
                                                &mut next_id,
                                                Some(session_id),
                                                "Runtime.runIfWaitingForDebugger",
                                                json!({}),
                                            ).await;
                                        }
                                        let _ = ws.flush().await;
                                    } else if waiting {
                                        let _ = send_flat_cmd(
                                            &mut ws,
                                            &mut next_id,
                                            Some(session_id),
                                            "Runtime.runIfWaitingForDebugger",
                                            json!({}),
                                        ).await;
                                    }
                                }
                            } else if let Some(cmd_id) = val.get("id").and_then(|v| v.as_u64()) {
                                if Some(cmd_id) == last_nav_cmd_id || (cmd_id >= auto_attach_cmd_id && navigated_initial && last_nav_cmd_id.is_none()) {
                                    if let Some(tx) = ready_tx.take() {
                                        let _ = tx.send(Ok(()));
                                    }
                                }
                            }
                        }
                        Some(Ok(Message::Close(_))) | None => {
                            debug!("browser CDP guard ws closed");
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(Err(VeilError::Launcher("CDP browser socket closed during init".to_string())));
                            }
                            break;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(err)) => {
                            warn!("browser CDP guard recv error: {err}");
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(Err(VeilError::Launcher(err.to_string())));
                            }
                            break;
                        }
                    }
                }
            }
        }
    });

    match tokio::time::timeout(Duration::from_secs(8), ready_rx).await {
        Ok(Ok(Ok(()))) => Ok(CdpGuardHandle {
            shutdown_tx: Some(shutdown_tx),
        }),
        Ok(Ok(Err(e))) => Err(e),
        _ => Ok(CdpGuardHandle {
            shutdown_tx: Some(shutdown_tx),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use veil_core::{FingerprintGenerator, GeoLocation};

    #[test]
    fn auto_attach_does_not_pause_targets_on_start() {
        let params = auto_attach_params();
        assert_eq!(params["autoAttach"], json!(true));
        assert_eq!(params["waitForDebuggerOnStart"], json!(false));
        assert_eq!(params["flatten"], json!(true));
    }

    #[test]
    fn precomputes_cdp_emulation_payloads() {
        let mut fp = FingerprintGenerator::generate(777, OsType::Windows, 136);
        fp.geolocation = Some(GeoLocation {
            latitude: 37.7749,
            longitude: -122.4194,
            accuracy: 5.0,
        });
        let cfg = PreparedCdpConfig::from_fingerprint(&fp);
        assert_eq!(cfg.ua_override_params["userAgent"], json!(fp.user_agent));
        assert_eq!(cfg.timezone_params, Some(json!({ "timezoneId": fp.timezone })));
        assert_eq!(
            cfg.locale_params,
            fp.languages.first().map(|l| json!({ "locale": l }))
        );
        assert_eq!(
            cfg.geo_params,
            Some(json!({
                "latitude": 37.7749,
                "longitude": -122.4194,
                "accuracy": 10.0,
            }))
        );
        assert_eq!(
            cfg.hc_params,
            json!({ "hardwareConcurrency": fp.hardware_concurrency })
        );
    }
}
