use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;
use veil_core::{GeoProbeResult, ProxyConfig, ProxyProtocol, Result, VeilError};

const PROBE_CACHE_TTL: Duration = Duration::from_secs(15);
static PROBE_CACHE: OnceLock<Mutex<HashMap<String, (Instant, GeoProbeResult)>>> = OnceLock::new();

fn probe_cache_key(cfg: &ProxyConfig) -> String {
    format!(
        "{:?}:{}:{}:{}",
        cfg.protocol,
        cfg.host.trim().to_ascii_lowercase(),
        cfg.port,
        cfg.username.as_deref().unwrap_or("")
    )
}

fn cache_get(key: &str) -> Option<GeoProbeResult> {
    let map = PROBE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let guard = map.lock().ok()?;
    let (ts, res) = guard.get(key)?;
    if ts.elapsed() < PROBE_CACHE_TTL {
        Some(res.clone())
    } else {
        None
    }
}

fn cache_put(key: String, res: &GeoProbeResult) {
    let map = PROBE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        if guard.len() > 64 {
            guard.retain(|_, (ts, _)| ts.elapsed() < PROBE_CACHE_TTL);
        }
        guard.insert(key, (Instant::now(), res.clone()));
    }
}

#[derive(Debug, Deserialize)]
struct IpWhoIsResp {
    success: Option<bool>,
    ip: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    region: Option<String>,
    city: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    timezone: Option<IpWhoIsTimezone>,
}

#[derive(Debug, Deserialize)]
struct IpWhoIsTimezone {
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IpApiResp {
    status: Option<String>,
    query: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    region_name: Option<String>,
    city: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    timezone: Option<String>,
}

pub fn languages_for_country(country_code: &str) -> Vec<String> {
    match country_code.to_ascii_uppercase().as_str() {
        "US" => vec!["en-US".to_string(), "en".to_string()],
        "GB" | "UK" => vec!["en-GB".to_string(), "en".to_string()],
        "CA" => vec!["en-CA".to_string(), "en-US".to_string(), "en".to_string()],
        "AU" => vec!["en-AU".to_string(), "en".to_string()],
        "SG" => vec!["en-SG".to_string(), "en".to_string(), "zh-CN".to_string()],
        "JP" => vec!["ja-JP".to_string(), "ja".to_string(), "en-US".to_string()],
        "KR" => vec!["ko-KR".to_string(), "ko".to_string(), "en-US".to_string()],
        "DE" => vec!["de-DE".to_string(), "de".to_string(), "en-US".to_string()],
        "FR" => vec!["fr-FR".to_string(), "fr".to_string(), "en-US".to_string()],
        "ES" => vec!["es-ES".to_string(), "es".to_string(), "en-US".to_string()],
        "BR" => vec!["pt-BR".to_string(), "pt".to_string(), "en-US".to_string()],
        "HK" => vec!["zh-HK".to_string(), "zh-TW".to_string(), "en-US".to_string()],
        "TW" => vec!["zh-TW".to_string(), "zh".to_string(), "en-US".to_string()],
        "CN" => vec!["zh-CN".to_string(), "zh".to_string(), "en-US".to_string()],
        _ => vec!["en-US".to_string(), "en".to_string()],
    }
}

fn build_reqwest_proxy(cfg: &ProxyConfig) -> Result<Option<reqwest::Proxy>> {
    if cfg.protocol == ProxyProtocol::Direct {
        return Ok(None);
    }
    if cfg.host.trim().is_empty() || cfg.port == 0 {
        return Err(VeilError::Validation(
            "proxy host and port must be provided".to_string(),
        ));
    }

    let scheme = match cfg.protocol {
        ProxyProtocol::Http => "http",
        ProxyProtocol::Https => "https",
        ProxyProtocol::Socks5 => "socks5h",
        ProxyProtocol::Direct => unreachable!(),
    };

    let url = format!("{scheme}://{}:{}", cfg.host.trim(), cfg.port);
    let mut proxy = reqwest::Proxy::all(&url)
        .map_err(|e| VeilError::Proxy(format!("invalid proxy url: {e}")))?;

    if let Some(user) = cfg.username.as_deref().filter(|s| !s.is_empty()) {
        let pass = cfg.password.as_deref().unwrap_or("");
        proxy = proxy.basic_auth(user, pass);
    }

    Ok(Some(proxy))
}

async fn probe_ipwhois(client: &reqwest::Client, start: Instant) -> Result<GeoProbeResult> {
    let resp = client
        .get("https://ipwho.is/")
        .send()
        .await
        .map_err(|e| VeilError::Proxy(format!("ipwho.is failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(VeilError::Proxy(format!("ipwho.is HTTP {}", resp.status())));
    }
    let data = resp
        .json::<IpWhoIsResp>()
        .await
        .map_err(|e| VeilError::Proxy(format!("invalid ipwho.is JSON: {e}")))?;
    if !data.success.unwrap_or(false) {
        return Err(VeilError::Proxy("ipwho.is returned success=false".to_string()));
    }
    let cc = data.country_code.unwrap_or_else(|| "US".to_string());
    let langs = languages_for_country(&cc);
    Ok(GeoProbeResult {
        ip: data.ip.unwrap_or_default(),
        country: data.country.unwrap_or_default(),
        country_code: cc,
        region: data.region.unwrap_or_default(),
        city: data.city.unwrap_or_default(),
        timezone: data
            .timezone
            .and_then(|t| t.id)
            .unwrap_or_else(|| "America/New_York".to_string()),
        latitude: data.latitude.unwrap_or(0.0),
        longitude: data.longitude.unwrap_or(0.0),
        language: langs.first().cloned().unwrap_or_else(|| "en-US".to_string()),
        languages: langs,
        latency_ms: start.elapsed().as_millis() as u64,
    })
}

async fn probe_ipapi(client: &reqwest::Client, start: Instant) -> Result<GeoProbeResult> {
    let resp = client
        .get("http://ip-api.com/json/?fields=status,country,countryCode,regionName,city,lat,lon,timezone,query")
        .send()
        .await
        .map_err(|e| VeilError::Proxy(format!("proxy probe failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(VeilError::Proxy(format!(
            "proxy probe HTTP status {}",
            resp.status()
        )));
    }

    let data = resp
        .json::<IpApiResp>()
        .await
        .map_err(|e| VeilError::Proxy(format!("invalid probe JSON response: {e}")))?;

    if data.status.as_deref() != Some("success") {
        return Err(VeilError::Proxy("ip-api returned non-success status".to_string()));
    }

    let cc = data.country_code.unwrap_or_else(|| "US".to_string());
    let langs = languages_for_country(&cc);

    Ok(GeoProbeResult {
        ip: data.query.unwrap_or_default(),
        country: data.country.unwrap_or_default(),
        country_code: cc,
        region: data.region_name.unwrap_or_default(),
        city: data.city.unwrap_or_default(),
        timezone: data.timezone.unwrap_or_else(|| "America/New_York".to_string()),
        latitude: data.lat.unwrap_or(0.0),
        longitude: data.lon.unwrap_or(0.0),
        language: langs.first().cloned().unwrap_or_else(|| "en-US".to_string()),
        languages: langs,
        latency_ms: start.elapsed().as_millis() as u64,
    })
}

/// Probe exit IP, latency, timezone, geolocation, and recommended language headers through `proxy_config`.
pub async fn probe_proxy(proxy_config: &ProxyConfig) -> Result<GeoProbeResult> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(6));
    if let Some(proxy) = build_reqwest_proxy(proxy_config)? {
        builder = builder.proxy(proxy);
    } else {
        builder = builder.no_proxy();
    }

    let client = builder
        .build()
        .map_err(|e| VeilError::Proxy(format!("failed to build probe http client: {e}")))?;

    let start = Instant::now();
    let f_who = probe_ipwhois(&client, start);
    let f_api = probe_ipapi(&client, start);
    tokio::pin!(f_who);
    tokio::pin!(f_api);

    let result = tokio::select! {
        res = &mut f_who => match res {
            Ok(ok) => Ok(ok),
            Err(_) => f_api.await,
        },
        res = &mut f_api => match res {
            Ok(ok) => Ok(ok),
            Err(_) => f_who.await,
        },
    }?;

    cache_put(probe_cache_key(proxy_config), &result);
    Ok(result)
}

/// Probe exit geo with a 15-second in-memory cache (used when launching multiple profiles on the same proxy).
pub async fn probe_proxy_cached(proxy_config: &ProxyConfig) -> Result<GeoProbeResult> {
    let key = probe_cache_key(proxy_config);
    if let Some(hit) = cache_get(&key) {
        return Ok(hit);
    }
    probe_proxy(proxy_config).await
}
