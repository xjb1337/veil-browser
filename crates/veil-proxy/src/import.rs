use serde_json::Value;
use veil_core::{DetectedProxy, ProxyConfig, ProxyProtocol, Result, VeilError};

use crate::detect::dedup_detected_proxies;

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_protocol_str(s: &str) -> Option<ProxyProtocol> {
    match s.trim().to_ascii_lowercase().as_str() {
        "http" => Some(ProxyProtocol::Http),
        "https" => Some(ProxyProtocol::Https),
        "socks5" | "socks5h" | "socks" | "mixed" => Some(ProxyProtocol::Socks5),
        _ => None,
    }
}

/// Parse a proxy URL such as `socks5://user:pass@1.2.3.4:1080` or `http://127.0.0.1:7890`.
pub fn parse_proxy_url(raw: &str) -> Option<ProxyConfig> {
    let trimmed = raw.trim();
    let (scheme_raw, rest) = trimmed.split_once("://")?;
    let protocol = match scheme_raw.to_ascii_lowercase().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        "socks5" | "socks5h" | "socks" => ProxyProtocol::Socks5,
        _ => return None,
    };

    let authority = rest.split('/').next().unwrap_or(rest).trim();
    let (auth_part, host_port) = match authority.rsplit_once('@') {
        Some((a, hp)) => (Some(a), hp),
        None => (None, authority),
    };

    let (host, port_str) = host_port.rsplit_once(':')?;
    let host = host.trim().trim_matches(|c| c == '[' || c == ']');
    let port: u16 = port_str.trim().parse().ok()?;
    if host.is_empty() || port == 0 {
        return None;
    }

    let (username, password) = if let Some(auth) = auth_part {
        if let Some((u, p)) = auth.split_once(':') {
            (
                Some(percent_decode(u)).filter(|s| !s.is_empty()),
                Some(percent_decode(p)).filter(|s| !s.is_empty()),
            )
        } else {
            (Some(percent_decode(auth)).filter(|s| !s.is_empty()), None)
        }
    } else {
        (None, None)
    };

    Some(ProxyConfig {
        protocol,
        host: host.to_string(),
        port,
        username,
        password,
        sync_geo: false,
    })
}

fn parse_single_line_proxy(line: &str) -> Option<ProxyConfig> {
    let trimmed = line.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return None;
    }

    if trimmed.contains("://") {
        return parse_proxy_url(trimmed);
    }

    // `user:pass@host:port`
    if let Some((auth, host_port)) = trimmed.rsplit_once('@') {
        let (host, port_str) = host_port.rsplit_once(':')?;
        let port: u16 = port_str.trim().parse().ok()?;
        let (u, p) = match auth.split_once(':') {
            Some((u, p)) => (
                Some(u.to_string()).filter(|s| !s.is_empty()),
                Some(p.to_string()).filter(|s| !s.is_empty()),
            ),
            None => (Some(auth.to_string()).filter(|s| !s.is_empty()), None),
        };
        if host.trim().is_empty() || port == 0 {
            return None;
        }
        return Some(ProxyConfig {
            protocol: ProxyProtocol::Http,
            host: host.trim().to_string(),
            port,
            username: u,
            password: p,
            sync_geo: false,
        });
    }

    // CSV: `protocol,host,port,user,pass` or `host,port,user,pass`
    if trimmed.contains(',') {
        let cols: Vec<&str> = trimmed.split(',').map(|c| c.trim()).collect();
        if cols.len() >= 3 {
            if let Some(proto) = parse_protocol_str(cols[0]) {
                let host = cols[1];
                let port: u16 = cols[2].parse().ok()?;
                if !host.is_empty() && port > 0 {
                    return Some(ProxyConfig {
                        protocol: proto,
                        host: host.to_string(),
                        port,
                        username: cols.get(3).map(|s| s.to_string()).filter(|s| !s.is_empty()),
                        password: cols.get(4).map(|s| s.to_string()).filter(|s| !s.is_empty()),
                        sync_geo: false,
                    });
                }
            }
        }
        if cols.len() >= 2 {
            if let Ok(port) = cols[1].parse::<u16>() {
                let host = cols[0];
                if !host.is_empty() && port > 0 {
                    return Some(ProxyConfig {
                        protocol: ProxyProtocol::Http,
                        host: host.to_string(),
                        port,
                        username: cols.get(2).map(|s| s.to_string()).filter(|s| !s.is_empty()),
                        password: cols.get(3).map(|s| s.to_string()).filter(|s| !s.is_empty()),
                        sync_geo: false,
                    });
                }
            }
        }
        return None;
    }

    // Colon-separated: `host:port` or `host:port:user:pass`
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.len() {
        2 => {
            let port: u16 = parts[1].trim().parse().ok()?;
            let host = parts[0].trim();
            if host.is_empty() || port == 0 {
                return None;
            }
            Some(ProxyConfig {
                protocol: ProxyProtocol::Http,
                host: host.to_string(),
                port,
                username: None,
                password: None,
                sync_geo: false,
            })
        }
        4 => {
            let port: u16 = parts[1].trim().parse().ok()?;
            let host = parts[0].trim();
            if host.is_empty() || port == 0 {
                return None;
            }
            Some(ProxyConfig {
                protocol: ProxyProtocol::Http,
                host: host.to_string(),
                port,
                username: Some(parts[2].trim().to_string()).filter(|s| !s.is_empty()),
                password: Some(parts[3].trim().to_string()).filter(|s| !s.is_empty()),
                sync_geo: false,
            })
        }
        _ => None,
    }
}

fn parse_json_object_proxy(obj: &serde_json::Map<String, Value>, default_source: &str) -> Option<DetectedProxy> {
    if obj.contains_key("protocol") || obj.contains_key("server") || obj.contains_key("host") {
        let proto_raw = obj
            .get("protocol")
            .or_else(|| obj.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("http");
        let protocol = parse_protocol_str(proto_raw)?;

        let host = obj
            .get("host")
            .or_else(|| obj.get("server"))
            .or_else(|| obj.get("listen"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let port = obj
            .get("port")
            .or_else(|| obj.get("server_port"))
            .or_else(|| obj.get("listen_port"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u16;
        if host.is_empty() || port == 0 {
            return None;
        }

        let username = obj
            .get("username")
            .or_else(|| obj.get("user"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let password = obj
            .get("password")
            .or_else(|| obj.get("pass"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());

        let cfg = ProxyConfig {
            protocol,
            host: host.to_string(),
            port,
            username,
            password,
            sync_geo: false,
        };
        let label = obj
            .get("name")
            .or_else(|| obj.get("tag"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|n| format!("{n} ({})", cfg.display_endpoint()))
            .unwrap_or_else(|| cfg.display_endpoint());

        return Some(DetectedProxy {
            label,
            source: default_source.to_string(),
            proxy: cfg,
        });
    }
    None
}

fn parse_json_config(content: &str) -> Vec<DetectedProxy> {
    let Ok(val) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    match val {
        Value::Object(ref map) => {
            if let Some(single) = parse_json_object_proxy(map, "import_json") {
                out.push(single);
            }
            // Sing-box `inbounds` (local mixed/http/socks listen ports)
            if let Some(inbounds) = map.get("inbounds").and_then(|v| v.as_array()) {
                for item in inbounds {
                    if let Some(obj) = item.as_object() {
                        let t = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        let protocol = match t {
                            "http" => Some(ProxyProtocol::Http),
                            "socks" | "mixed" => Some(ProxyProtocol::Socks5),
                            _ => None,
                        };
                        let port = obj
                            .get("listen_port")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u16;
                        if let (Some(protocol), true) = (protocol, port > 0) {
                            let listen = obj
                                .get("listen")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty() && *s != "0.0.0.0" && *s != "::")
                                .unwrap_or("127.0.0.1");
                            let cfg = ProxyConfig {
                                protocol,
                                host: listen.to_string(),
                                port,
                                username: None,
                                password: None,
                                sync_geo: false,
                            };
                            let tag = obj.get("tag").and_then(|v| v.as_str()).unwrap_or("sing-box inbound");
                            out.push(DetectedProxy {
                                label: format!("{tag} ({})", cfg.display_endpoint()),
                                source: "import_singbox".to_string(),
                                proxy: cfg,
                            });
                        }
                    }
                }
            }
            // Sing-box `outbounds` (http/socks) or generic `proxies` array
            for key in ["outbounds", "proxies"] {
                if let Some(arr) = map.get(key).and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(obj) = item.as_object() {
                            if let Some(p) = parse_json_object_proxy(obj, "import_json") {
                                out.push(p);
                            }
                        }
                    }
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                if let Some(obj) = item.as_object() {
                    if let Some(p) = parse_json_object_proxy(obj, "import_json") {
                        out.push(p);
                    }
                } else if let Some(s) = item.as_str() {
                    if let Some(cfg) = parse_single_line_proxy(s) {
                        out.push(DetectedProxy {
                            label: cfg.display_endpoint(),
                            source: "import_json".to_string(),
                            proxy: cfg,
                        });
                    }
                }
            }
        }
        _ => {}
    }

    out
}

fn strip_yaml_quotes(v: &str) -> String {
    v.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

fn parse_clash_inline_map(raw: &str) -> Option<DetectedProxy> {
    let inner = raw.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut name = String::new();
    let mut kind = String::new();
    let mut server = String::new();
    let mut port: u16 = 0;
    let mut username = None;
    let mut password = None;

    for pair in inner.split(',') {
        let Some((k, v)) = pair.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = strip_yaml_quotes(v);
        match key {
            "name" => name = val,
            "type" => kind = val.to_ascii_lowercase(),
            "server" => server = val,
            "port" => port = val.parse().unwrap_or(0),
            "username" => username = Some(val).filter(|s| !s.is_empty()),
            "password" => password = Some(val).filter(|s| !s.is_empty()),
            _ => {}
        }
    }

    let protocol = match kind.as_str() {
        "http" => ProxyProtocol::Http,
        "socks5" => ProxyProtocol::Socks5,
        _ => return None,
    };
    if server.is_empty() || port == 0 {
        return None;
    }

    let cfg = ProxyConfig {
        protocol,
        host: server,
        port,
        username,
        password,
        sync_geo: false,
    };
    let label = if name.is_empty() {
        cfg.display_endpoint()
    } else {
        format!("{name} ({})", cfg.display_endpoint())
    };
    Some(DetectedProxy {
        label,
        source: "import_clash_yaml".to_string(),
        proxy: cfg,
    })
}

fn parse_clash_yaml(content: &str) -> Vec<DetectedProxy> {
    let mut out = Vec::new();
    let mut in_proxies = false;
    let mut cur_name = String::new();
    let mut cur_type = String::new();
    let mut cur_server = String::new();
    let mut cur_port: u16 = 0;
    let mut cur_user: Option<String> = None;
    let mut cur_pass: Option<String> = None;

    let flush_current = |out: &mut Vec<DetectedProxy>,
                         name: &mut String,
                         kind: &mut String,
                         server: &mut String,
                         port: &mut u16,
                         user: &mut Option<String>,
                         pass: &mut Option<String>| {
        let protocol = match kind.as_str() {
            "http" => Some(ProxyProtocol::Http),
            "socks5" => Some(ProxyProtocol::Socks5),
            _ => None,
        };
        if let (Some(protocol), false, true) = (protocol, server.is_empty(), *port > 0) {
            let cfg = ProxyConfig {
                protocol,
                host: server.clone(),
                port: *port,
                username: user.clone(),
                password: pass.clone(),
                sync_geo: false,
            };
            let label = if name.is_empty() {
                cfg.display_endpoint()
            } else {
                format!("{name} ({})", cfg.display_endpoint())
            };
            out.push(DetectedProxy {
                label,
                source: "import_clash_yaml".to_string(),
                proxy: cfg,
            });
        }
        name.clear();
        kind.clear();
        server.clear();
        *port = 0;
        *user = None;
        *pass = None;
    };

    for raw_line in content.lines() {
        let line_no_comment = raw_line.split('#').next().unwrap_or("");
        let trimmed = line_no_comment.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Top-level local port entries in Clash configs
        if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') && !raw_line.starts_with('-') {
            flush_current(
                &mut out,
                &mut cur_name,
                &mut cur_type,
                &mut cur_server,
                &mut cur_port,
                &mut cur_user,
                &mut cur_pass,
            );
            in_proxies = trimmed.starts_with("proxies:");

            for (key, proto, label_prefix) in [
                ("mixed-port:", ProxyProtocol::Http, "Clash mixed-port"),
                ("port:", ProxyProtocol::Http, "Clash HTTP port"),
                ("socks-port:", ProxyProtocol::Socks5, "Clash SOCKS port"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(key) {
                    if let Ok(p) = strip_yaml_quotes(rest).parse::<u16>() {
                        if p > 0 {
                            let cfg = ProxyConfig {
                                protocol: proto,
                                host: "127.0.0.1".to_string(),
                                port: p,
                                username: None,
                                password: None,
                                sync_geo: false,
                            };
                            out.push(DetectedProxy {
                                label: format!("{label_prefix} ({})", cfg.display_endpoint()),
                                source: "import_clash_yaml".to_string(),
                                proxy: cfg,
                            });
                        }
                    }
                }
            }
            continue;
        }

        if !in_proxies {
            continue;
        }

        if let Some(after_dash) = trimmed.strip_prefix('-') {
            flush_current(
                &mut out,
                &mut cur_name,
                &mut cur_type,
                &mut cur_server,
                &mut cur_port,
                &mut cur_user,
                &mut cur_pass,
            );
            let item = after_dash.trim();
            if item.starts_with('{') && item.ends_with('}') {
                if let Some(p) = parse_clash_inline_map(item) {
                    out.push(p);
                }
                continue;
            }
            if let Some((k, v)) = item.split_once(':') {
                apply_clash_kv(
                    k.trim(),
                    v,
                    &mut cur_name,
                    &mut cur_type,
                    &mut cur_server,
                    &mut cur_port,
                    &mut cur_user,
                    &mut cur_pass,
                );
            }
        } else if let Some((k, v)) = trimmed.split_once(':') {
            apply_clash_kv(
                k.trim(),
                v,
                &mut cur_name,
                &mut cur_type,
                &mut cur_server,
                &mut cur_port,
                &mut cur_user,
                &mut cur_pass,
            );
        }
    }

    flush_current(
        &mut out,
        &mut cur_name,
        &mut cur_type,
        &mut cur_server,
        &mut cur_port,
        &mut cur_user,
        &mut cur_pass,
    );

    out
}

fn apply_clash_kv(
    key: &str,
    val_raw: &str,
    name: &mut String,
    kind: &mut String,
    server: &mut String,
    port: &mut u16,
    user: &mut Option<String>,
    pass: &mut Option<String>,
) {
    let val = strip_yaml_quotes(val_raw);
    match key {
        "name" => *name = val,
        "type" => *kind = val.to_ascii_lowercase(),
        "server" => *server = val,
        "port" => *port = val.parse().unwrap_or(0),
        "username" => *user = Some(val).filter(|s| !s.is_empty()),
        "password" => *pass = Some(val).filter(|s| !s.is_empty()),
        _ => {}
    }
}

/// Parse proxy configuration text from TXT, CSV, JSON, Sing-box, or Clash YAML.
pub fn parse_proxy_config_text(
    content: &str,
    filename_hint: Option<&str>,
) -> Result<Vec<DetectedProxy>> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(VeilError::Validation("导入内容为空".to_string()));
    }

    let mut out = Vec::new();
    let lower_name = filename_hint.unwrap_or("").to_ascii_lowercase();

    // 1. JSON (or Sing-box JSON)
    if trimmed.starts_with('{') || trimmed.starts_with('[') || lower_name.ends_with(".json") {
        out.extend(parse_json_config(trimmed));
    }

    // 2. Clash YAML
    if out.is_empty()
        && (lower_name.ends_with(".yaml")
            || lower_name.ends_with(".yml")
            || trimmed.contains("mixed-port:")
            || trimmed.contains("proxies:"))
    {
        out.extend(parse_clash_yaml(trimmed));
    }

    // 3. Line-based TXT / CSV / URL list
    if out.is_empty() {
        for line in trimmed.lines() {
            if let Some(cfg) = parse_single_line_proxy(line) {
                out.push(DetectedProxy {
                    label: cfg.display_endpoint(),
                    source: "import_text".to_string(),
                    proxy: cfg,
                });
            }
        }
    }

    let deduped = dedup_detected_proxies(out);
    if deduped.is_empty() {
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("vmess://")
            || lower.contains("vless://")
            || lower.contains("trojan://")
            || lower.contains("ss://")
        {
            return Err(VeilError::Validation(
                "检测到 SS/VMess/VLESS/Trojan 节点链接；当前网关支持 HTTP/HTTPS/SOCKS5，请先在本机代理客户端运行后使用「检测本机代理」".to_string(),
            ));
        }
        return Err(VeilError::Validation(
            "未识别到有效的 HTTP/HTTPS/SOCKS5 代理配置".to_string(),
        ));
    }

    Ok(deduped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_txt_csv_and_urls() {
        let input = r#"
        # comment line
        socks5://alice:p%40ss@198.51.100.2:1080
        203.0.113.5:8080:bob:secret
        user2:pw2@192.0.2.10:3128
        protocol,host,port,username,password
        https,proxy.example.com,8443,carol,pw3
        "#;
        let parsed = parse_proxy_config_text(input, Some("proxies.txt")).unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].proxy.protocol, ProxyProtocol::Socks5);
        assert_eq!(parsed[0].proxy.password.as_deref(), Some("p@ss"));
        assert_eq!(parsed[1].proxy.username.as_deref(), Some("bob"));
        assert_eq!(parsed[2].proxy.port, 3128);
        assert_eq!(parsed[3].proxy.protocol, ProxyProtocol::Https);
    }

    #[test]
    fn parses_json_and_singbox() {
        let json = r#"{
          "inbounds": [
            { "type": "mixed", "tag": "mixed-in", "listen": "127.0.0.1", "listen_port": 2080 }
          ],
          "outbounds": [
            { "type": "socks", "tag": "us-socks", "server": "198.51.100.9", "server_port": 1080, "username": "u", "password": "p" }
          ]
        }"#;
        let parsed = parse_proxy_config_text(json, Some("config.json")).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].proxy.port, 2080);
        assert_eq!(parsed[1].proxy.host, "198.51.100.9");
        assert_eq!(parsed[1].proxy.username.as_deref(), Some("u"));
    }

    #[test]
    fn parses_clash_yaml_ports_and_http_socks_nodes() {
        let yaml = r#"
mixed-port: 7897
socks-port: 7891
proxies:
  - { name: "US-HTTP", type: http, server: 198.51.100.20, port: 8080, username: u1, password: p1 }
  - name: "JP-SOCKS"
    type: socks5
    server: 198.51.100.21
    port: 1080
  - { name: "Unsupported-SS", type: ss, server: 1.1.1.1, port: 8388 }
"#;
        let parsed = parse_proxy_config_text(yaml, Some("clash.yaml")).unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0].proxy.port, 7897);
        assert_eq!(parsed[1].proxy.port, 7891);
        assert_eq!(parsed[2].proxy.host, "198.51.100.20");
        assert_eq!(parsed[3].proxy.protocol, ProxyProtocol::Socks5);
        assert_eq!(parsed[3].proxy.host, "198.51.100.21");
    }
}
