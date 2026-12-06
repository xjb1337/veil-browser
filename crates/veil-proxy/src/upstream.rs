use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use veil_core::{ProxyConfig, ProxyProtocol, Result, VeilError};

const IO_TIMEOUT: Duration = Duration::from_secs(15);

pub fn basic_auth_header(proxy: &ProxyConfig) -> Option<String> {
    let user = proxy.username.as_deref().unwrap_or("");
    let pass = proxy.password.as_deref().unwrap_or("");
    if user.is_empty() && pass.is_empty() {
        return None;
    }
    let token = BASE64.encode(format!("{user}:{pass}"));
    Some(format!("Basic {token}"))
}

/// Connect to the target `host:port` strictly through the configured upstream proxy (Fail-Closed).
pub async fn connect_upstream(
    proxy: &ProxyConfig,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream> {
    if proxy.protocol == ProxyProtocol::Direct {
        return Err(VeilError::Proxy(
            "direct protocol does not use upstream proxy tunnel".to_string(),
        ));
    }
    if proxy.host.trim().is_empty() || proxy.port == 0 {
        return Err(VeilError::Proxy(
            "upstream proxy host or port is not configured".to_string(),
        ));
    }

    let addr = format!("{}:{}", proxy.host.trim(), proxy.port);
    let stream = timeout(IO_TIMEOUT, TcpStream::connect(&addr))
        .await
        .map_err(|_| VeilError::Proxy(format!("timed out connecting to upstream {addr}")))?
        .map_err(|e| VeilError::Proxy(format!("failed to connect upstream {addr}: {e}")))?;

    let _ = stream.set_nodelay(true);

    match proxy.protocol {
        ProxyProtocol::Http | ProxyProtocol::Https => {
            connect_via_http_proxy(stream, proxy, target_host, target_port).await
        }
        ProxyProtocol::Socks5 => {
            connect_via_socks5(stream, proxy, target_host, target_port).await
        }
        ProxyProtocol::Direct => unreachable!(),
    }
}

async fn connect_via_http_proxy(
    mut stream: TcpStream,
    proxy: &ProxyConfig,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream> {
    let authority = format_authority(target_host, target_port);
    let mut req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
    if let Some(auth) = basic_auth_header(proxy) {
        req.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
    }
    req.push_str("Proxy-Connection: Keep-Alive\r\n\r\n");

    timeout(IO_TIMEOUT, stream.write_all(req.as_bytes()))
        .await
        .map_err(|_| VeilError::Proxy("timed out writing HTTP CONNECT to upstream".to_string()))??;

    // Read headers byte-by-byte up to `\r\n\r\n` so we never over-read tunnel payload bytes.
    let mut header_buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    loop {
        let n = timeout(IO_TIMEOUT, stream.read(&mut byte))
            .await
            .map_err(|_| {
                VeilError::Proxy("timed out reading HTTP CONNECT response".to_string())
            })??;
        if n == 0 {
            return Err(VeilError::Proxy(
                "upstream closed connection during HTTP CONNECT".to_string(),
            ));
        }
        header_buf.push(byte[0]);
        if header_buf.ends_with(b"\r\n\r\n") {
            break;
        }
        if header_buf.len() > 16 * 1024 {
            return Err(VeilError::Proxy(
                "upstream HTTP CONNECT response headers too large".to_string(),
            ));
        }
    }

    let header_str = String::from_utf8_lossy(&header_buf);
    let status_line = header_str.lines().next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);

    if !(200..300).contains(&status_code) {
        return Err(VeilError::Proxy(format!(
            "upstream HTTP CONNECT rejected: {status_line}"
        )));
    }

    Ok(stream)
}

async fn connect_via_socks5(
    mut stream: TcpStream,
    proxy: &ProxyConfig,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream> {
    let has_auth = proxy
        .username
        .as_deref()
        .map(|s| !s.is_empty())
        .unwrap_or(false)
        || proxy
            .password
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);

    // 1. Greeting
    let greeting: &[u8] = if has_auth {
        &[0x05, 0x02, 0x00, 0x02]
    } else {
        &[0x05, 0x01, 0x00]
    };
    timeout(IO_TIMEOUT, stream.write_all(greeting))
        .await
        .map_err(|_| VeilError::Proxy("socks5 greeting write timeout".to_string()))??;

    let mut method_resp = [0u8; 2];
    timeout(IO_TIMEOUT, stream.read_exact(&mut method_resp))
        .await
        .map_err(|_| VeilError::Proxy("socks5 greeting read timeout".to_string()))??;

    if method_resp[0] != 0x05 {
        return Err(VeilError::Proxy("invalid socks5 version from upstream".to_string()));
    }

    // 2. Optional RFC 1929 Username/Password authentication
    match method_resp[1] {
        0x00 => {}
        0x02 => {
            if !has_auth {
                return Err(VeilError::Proxy(
                    "socks5 upstream required auth but no credentials configured".to_string(),
                ));
            }
            let user = proxy.username.as_deref().unwrap_or("").as_bytes();
            let pass = proxy.password.as_deref().unwrap_or("").as_bytes();
            if user.len() > 255 || pass.len() > 255 {
                return Err(VeilError::Proxy(
                    "socks5 username or password exceeds 255 bytes".to_string(),
                ));
            }
            let mut auth_pkt = Vec::with_capacity(3 + user.len() + pass.len());
            auth_pkt.push(0x01);
            auth_pkt.push(user.len() as u8);
            auth_pkt.extend_from_slice(user);
            auth_pkt.push(pass.len() as u8);
            auth_pkt.extend_from_slice(pass);

            timeout(IO_TIMEOUT, stream.write_all(&auth_pkt))
                .await
                .map_err(|_| VeilError::Proxy("socks5 auth write timeout".to_string()))??;

            let mut auth_resp = [0u8; 2];
            timeout(IO_TIMEOUT, stream.read_exact(&mut auth_resp))
                .await
                .map_err(|_| VeilError::Proxy("socks5 auth read timeout".to_string()))??;

            if auth_resp[1] != 0x00 {
                return Err(VeilError::Proxy("socks5 authentication rejected".to_string()));
            }
        }
        other => {
            return Err(VeilError::Proxy(format!(
                "socks5 upstream rejected auth methods (code {other:#x})"
            )));
        }
    }

    // 3. CONNECT request using ATYP=0x03 (domain name) so DNS resolution happens remotely.
    let host_bytes = target_host.as_bytes();
    if host_bytes.is_empty() || host_bytes.len() > 255 {
        return Err(VeilError::Proxy("invalid target host length for socks5".to_string()));
    }

    let mut req = Vec::with_capacity(7 + host_bytes.len());
    req.push(0x05); // VER
    req.push(0x01); // CMD = CONNECT
    req.push(0x00); // RSV
    req.push(0x03); // ATYP = DOMAINNAME (Remote DNS)
    req.push(host_bytes.len() as u8);
    req.extend_from_slice(host_bytes);
    req.extend_from_slice(&target_port.to_be_bytes());

    timeout(IO_TIMEOUT, stream.write_all(&req))
        .await
        .map_err(|_| VeilError::Proxy("socks5 connect write timeout".to_string()))??;

    let mut head = [0u8; 4];
    timeout(IO_TIMEOUT, stream.read_exact(&mut head))
        .await
        .map_err(|_| VeilError::Proxy("socks5 connect reply timeout".to_string()))??;

    if head[0] != 0x05 || head[1] != 0x00 {
        return Err(VeilError::Proxy(format!(
            "socks5 connect failed with reply code {:#x}",
            head[1]
        )));
    }

    // Consume bound address tail according to ATYP.
    match head[3] {
        0x01 => {
            let mut rest = [0u8; 4 + 2];
            timeout(IO_TIMEOUT, stream.read_exact(&mut rest))
                .await
                .map_err(|_| VeilError::Proxy("socks5 ipv4 tail timeout".to_string()))??;
        }
        0x03 => {
            let mut len = [0u8; 1];
            timeout(IO_TIMEOUT, stream.read_exact(&mut len))
                .await
                .map_err(|_| VeilError::Proxy("socks5 domain len timeout".to_string()))??;
            let mut rest = vec![0u8; len[0] as usize + 2];
            timeout(IO_TIMEOUT, stream.read_exact(&mut rest))
                .await
                .map_err(|_| VeilError::Proxy("socks5 domain tail timeout".to_string()))??;
        }
        0x04 => {
            let mut rest = [0u8; 16 + 2];
            timeout(IO_TIMEOUT, stream.read_exact(&mut rest))
                .await
                .map_err(|_| VeilError::Proxy("socks5 ipv6 tail timeout".to_string()))??;
        }
        atyp => {
            return Err(VeilError::Proxy(format!(
                "unexpected socks5 reply ATYP {atyp:#x}"
            )));
        }
    }

    Ok(stream)
}

pub fn format_authority(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}
