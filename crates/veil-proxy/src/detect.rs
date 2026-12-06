use std::collections::HashSet;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio::time::timeout;
use veil_core::{DetectedProxy, ProxyConfig, ProxyProtocol};

use crate::import::parse_proxy_url;

const COMMON_PROXY_PORTS: &[(u16, ProxyProtocol, &str)] = &[
    (7897, ProxyProtocol::Http, "Clash Verge / Mihomo"),
    (7890, ProxyProtocol::Http, "Clash Mixed"),
    (7891, ProxyProtocol::Socks5, "Clash SOCKS5"),
    (10808, ProxyProtocol::Socks5, "v2rayN SOCKS5"),
    (10809, ProxyProtocol::Http, "v2rayN HTTP"),
    (1080, ProxyProtocol::Socks5, "Local SOCKS5"),
    (1087, ProxyProtocol::Http, "Local HTTP"),
    (2080, ProxyProtocol::Socks5, "Sing-box / NekoBox"),
    (2081, ProxyProtocol::Http, "Sing-box / NekoBox HTTP"),
    (10800, ProxyProtocol::Socks5, "Shadowrocket / SOCKS5"),
    (10801, ProxyProtocol::Http, "Shadowrocket / HTTP"),
];

fn make_detected(label: impl Into<String>, source: impl Into<String>, proxy: ProxyConfig) -> DetectedProxy {
    DetectedProxy {
        label: label.into(),
        source: source.into(),
        proxy,
    }
}

/// Parse Windows `ProxyServer` registry strings such as:
/// - `127.0.0.1:7890`
/// - `http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891`
/// - `http://127.0.0.1:7890`
pub fn parse_windows_proxy_server(raw: &str) -> Vec<DetectedProxy> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    for segment in trimmed.split(';') {
        let seg = segment.trim();
        if seg.is_empty() {
            continue;
        }

        if let Some((scheme_raw, addr_raw)) = seg.split_once('=') {
            let scheme = scheme_raw.trim().to_ascii_lowercase();
            let protocol = match scheme.as_str() {
                "http" => ProxyProtocol::Http,
                "https" => ProxyProtocol::Https,
                "socks" | "socks5" | "socks4" => ProxyProtocol::Socks5,
                _ => continue,
            };
            if let Some(cfg) = parse_host_port_with_protocol(addr_raw.trim(), protocol) {
                out.push(make_detected(
                    format!("系统代理 ({})", cfg.display_endpoint()),
                    "system_proxy",
                    cfg,
                ));
            }
        } else if let Some(cfg) = parse_proxy_url(seg)
            .or_else(|| parse_host_port_with_protocol(seg, ProxyProtocol::Http))
        {
            out.push(make_detected(
                format!("系统代理 ({})", cfg.display_endpoint()),
                "system_proxy",
                cfg,
            ));
        }
    }

    out
}

fn parse_host_port_with_protocol(input: &str, protocol: ProxyProtocol) -> Option<ProxyConfig> {
    let cleaned = input
        .trim()
        .strip_prefix("http://")
        .or_else(|| input.trim().strip_prefix("https://"))
        .or_else(|| input.trim().strip_prefix("socks5://"))
        .or_else(|| input.trim().strip_prefix("socks://"))
        .unwrap_or(input.trim());

    let (host, port_str) = cleaned.rsplit_once(':')?;
    let port: u16 = port_str.trim().parse().ok()?;
    let host = host.trim().trim_matches(|c| c == '[' || c == ']');
    if host.is_empty() || port == 0 {
        return None;
    }

    Some(ProxyConfig {
        protocol,
        host: host.to_string(),
        port,
        username: None,
        password: None,
        sync_geo: false,
    })
}

/// Detect proxies configured via standard environment variables.
pub fn detect_env_proxies() -> Vec<DetectedProxy> {
    let vars = [
        ("ALL_PROXY", "env:ALL_PROXY"),
        ("all_proxy", "env:all_proxy"),
        ("HTTPS_PROXY", "env:HTTPS_PROXY"),
        ("https_proxy", "env:https_proxy"),
        ("HTTP_PROXY", "env:HTTP_PROXY"),
        ("http_proxy", "env:http_proxy"),
    ];

    let mut out = Vec::new();
    for (key, source) in vars {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(cfg) = parse_proxy_url(trimmed)
                .or_else(|| parse_host_port_with_protocol(trimmed, ProxyProtocol::Http))
            {
                out.push(make_detected(
                    format!("环境变量 {key} ({})", cfg.display_endpoint()),
                    source,
                    cfg,
                ));
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
async fn detect_windows_system_proxies() -> Vec<DetectedProxy> {
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let output = tokio::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await;

    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut enabled = false;
    let mut proxy_server = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("ProxyEnable") {
            if let Some(val) = trimmed.split_whitespace().last() {
                enabled = val == "0x1" || val == "1";
            }
        } else if trimmed.starts_with("ProxyServer") {
            if let Some(idx) = trimmed.find("REG_SZ") {
                proxy_server = trimmed[idx + "REG_SZ".len()..].trim().to_string();
            }
        }
    }

    if !enabled || proxy_server.is_empty() {
        return Vec::new();
    }

    parse_windows_proxy_server(&proxy_server)
}

#[cfg(not(target_os = "windows"))]
async fn detect_windows_system_proxies() -> Vec<DetectedProxy> {
    Vec::new()
}

async fn scan_common_local_ports() -> Vec<DetectedProxy> {
    let mut tasks = Vec::with_capacity(COMMON_PROXY_PORTS.len());
    for &(port, protocol, hint) in COMMON_PROXY_PORTS {
        tasks.push(tokio::spawn(async move {
            let addr = format!("127.0.0.1:{port}");
            let ok = timeout(Duration::from_millis(150), TcpStream::connect(&addr))
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false);
            if ok {
                Some(make_detected(
                    format!("{hint} (127.0.0.1:{port})"),
                    "local_port_scan",
                    ProxyConfig {
                        protocol,
                        host: "127.0.0.1".to_string(),
                        port,
                        username: None,
                        password: None,
                        sync_geo: false,
                    },
                ))
            } else {
                None
            }
        }));
    }

    let mut found = Vec::new();
    for handle in tasks {
        if let Ok(Some(item)) = handle.await {
            found.push(item);
        }
    }
    found
}

/// Detect local system proxy, env proxy variables, and active proxy client ports, deduplicated.
pub async fn detect_local_proxies() -> Vec<DetectedProxy> {
    let (sys_proxies, port_proxies) =
        tokio::join!(detect_windows_system_proxies(), scan_common_local_ports());
    let env_proxies = detect_env_proxies();

    let mut combined = Vec::new();
    combined.extend(sys_proxies);
    combined.extend(env_proxies);
    combined.extend(port_proxies);

    dedup_detected_proxies(combined)
}

pub fn dedup_detected_proxies(items: Vec<DetectedProxy>) -> Vec<DetectedProxy> {
    let mut seen: HashSet<(u8, String, u16)> = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let proto_key = match item.proxy.protocol {
            ProxyProtocol::Direct => 0,
            ProxyProtocol::Http => 1,
            ProxyProtocol::Https => 2,
            ProxyProtocol::Socks5 => 3,
        };
        let key = (proto_key, item.proxy.host.to_ascii_lowercase(), item.proxy.port);
        if seen.insert(key) {
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_single_and_per_scheme_proxy_server() {
        let single = parse_windows_proxy_server("127.0.0.1:7897");
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].proxy.protocol, ProxyProtocol::Http);
        assert_eq!(single[0].proxy.host, "127.0.0.1");
        assert_eq!(single[0].proxy.port, 7897);

        let multi = parse_windows_proxy_server(
            "http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891",
        );
        assert_eq!(multi.len(), 3);
        assert_eq!(multi[0].proxy.protocol, ProxyProtocol::Http);
        assert_eq!(multi[1].proxy.protocol, ProxyProtocol::Https);
        assert_eq!(multi[2].proxy.protocol, ProxyProtocol::Socks5);
        assert_eq!(multi[2].proxy.port, 7891);
    }
}
