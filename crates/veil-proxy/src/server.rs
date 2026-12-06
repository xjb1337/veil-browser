use std::net::SocketAddr;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tracing::{debug, warn};
use veil_core::{ProxyConfig, ProxyProtocol, Result, VeilError};

use crate::upstream::{basic_auth_header, connect_upstream};

pub struct LocalProxyHandle {
    pub addr: SocketAddr,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl LocalProxyHandle {
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for LocalProxyHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct LocalProxyServer;

impl LocalProxyServer {
    /// Spawn a local fail-closed HTTP proxy bound to `127.0.0.1:0` forwarding through `proxy_config`.
    pub async fn spawn(proxy_config: ProxyConfig) -> Result<LocalProxyHandle> {
        if proxy_config.protocol == ProxyProtocol::Direct {
            return Err(VeilError::Proxy(
                "cannot spawn local proxy bridge for direct connection".to_string(),
            ));
        }
        if proxy_config.host.trim().is_empty() || proxy_config.port == 0 {
            return Err(VeilError::Validation(
                "proxy host and port must be non-empty".to_string(),
            ));
        }

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        debug!("local proxy bridge on {} shutting down", addr);
                        break;
                    }
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((client, _peer)) => {
                                let cfg = proxy_config.clone();
                                tokio::spawn(async move {
                                    if let Err(err) = handle_client(client, cfg).await {
                                        warn!("local proxy client error: {err}");
                                    }
                                });
                            }
                            Err(err) => {
                                warn!("local proxy accept error: {err}");
                                break;
                            }
                        }
                    }
                }
            }
        });

        Ok(LocalProxyHandle {
            addr,
            shutdown_tx: Some(shutdown_tx),
        })
    }
}

async fn read_http_head(stream: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Err(VeilError::Proxy("client closed before sending HTTP head".to_string()));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_double_crlf(&buf) {
            let head = buf[..pos + 4].to_vec();
            let rest = buf[pos + 4..].to_vec();
            return Ok((head, rest));
        }
        if buf.len() > 64 * 1024 {
            return Err(VeilError::Proxy("incoming HTTP request header too large".to_string()));
        }
    }
}

fn find_double_crlf(data: &[u8]) -> Option<usize> {
    data.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn send_bad_gateway(client: &mut TcpStream, msg: &str) {
    let body = format!("502 Bad Gateway: {msg}\n");
    let resp = format!(
        "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = client.write_all(resp.as_bytes()).await;
    let _ = client.shutdown().await;
}

async fn handle_client(mut client: TcpStream, proxy: ProxyConfig) -> Result<()> {
    let _ = client.set_nodelay(true);
    let (head_bytes, trailing) = match read_http_head(&mut client).await {
        Ok(res) => res,
        Err(_) => return Ok(()),
    };

    let head_str = String::from_utf8_lossy(&head_bytes);
    let mut lines = head_str.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("HTTP/1.1");

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = match parse_host_port(target, 443) {
            Some(hp) => hp,
            None => {
                send_bad_gateway(&mut client, "invalid CONNECT authority").await;
                return Ok(());
            }
        };

        let mut upstream = match connect_upstream(&proxy, &host, port).await {
            Ok(s) => s,
            Err(err) => {
                // Fail-Closed: never fall back to direct connections.
                send_bad_gateway(&mut client, &err.to_string()).await;
                return Err(err);
            }
        };

        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;

        if !trailing.is_empty() {
            upstream.write_all(&trailing).await?;
        }

        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        return Ok(());
    }

    // Plain HTTP request handling (e.g. `GET http://example.com/path HTTP/1.1`)
    let Some((host, port, path)) = parse_http_url_target(target, &head_str) else {
        send_bad_gateway(&mut client, "unsupported HTTP target").await;
        return Ok(());
    };

    match proxy.protocol {
        ProxyProtocol::Http | ProxyProtocol::Https => {
            let upstream_addr = format!("{}:{}", proxy.host.trim(), proxy.port);
            let mut upstream = match TcpStream::connect(&upstream_addr).await {
                Ok(s) => s,
                Err(err) => {
                    send_bad_gateway(&mut client, &err.to_string()).await;
                    return Err(VeilError::Proxy(err.to_string()));
                }
            };

            let mut rebuilt = format!("{method} {target} {version}\r\n");
            let mut has_auth = false;
            for line in head_str.split("\r\n").skip(1) {
                if line.is_empty() {
                    continue;
                }
                let lower = line.to_ascii_lowercase();
                if lower.starts_with("proxy-connection:") {
                    continue;
                }
                if lower.starts_with("proxy-authorization:") {
                    has_auth = true;
                }
                rebuilt.push_str(line);
                rebuilt.push_str("\r\n");
            }
            if !has_auth {
                if let Some(auth) = basic_auth_header(&proxy) {
                    rebuilt.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
                }
            }
            rebuilt.push_str("\r\n");

            if let Err(err) = upstream.write_all(rebuilt.as_bytes()).await {
                send_bad_gateway(&mut client, &err.to_string()).await;
                return Err(VeilError::Proxy(err.to_string()));
            }
            if !trailing.is_empty() {
                upstream.write_all(&trailing).await?;
            }
            let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        }
        ProxyProtocol::Socks5 => {
            let mut upstream = match connect_upstream(&proxy, &host, port).await {
                Ok(s) => s,
                Err(err) => {
                    send_bad_gateway(&mut client, &err.to_string()).await;
                    return Err(err);
                }
            };

            let mut rebuilt = format!("{method} {path} {version}\r\n");
            for line in head_str.split("\r\n").skip(1) {
                if line.is_empty() {
                    continue;
                }
                let lower = line.to_ascii_lowercase();
                if lower.starts_with("proxy-connection:") || lower.starts_with("proxy-authorization:") {
                    continue;
                }
                rebuilt.push_str(line);
                rebuilt.push_str("\r\n");
            }
            rebuilt.push_str("\r\n");

            upstream.write_all(rebuilt.as_bytes()).await?;
            if !trailing.is_empty() {
                upstream.write_all(&trailing).await?;
            }
            let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
        }
        ProxyProtocol::Direct => {
            send_bad_gateway(&mut client, "direct mode invalid").await;
        }
    }

    Ok(())
}

fn parse_host_port(input: &str, default_port: u16) -> Option<(String, u16)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].to_string();
        let after = &rest[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse::<u16>().ok()?
        } else {
            default_port
        };
        return Some((host, port));
    }

    if let Some((h, p)) = trimmed.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            return Some((h.to_string(), port));
        }
    }

    Some((trimmed.to_string(), default_port))
}

fn parse_http_url_target(target: &str, headers: &str) -> Option<(String, u16, String)> {
    if let Some(rest) = target.strip_prefix("http://") {
        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, port) = parse_host_port(authority, 80)?;
        return Some((host, port, path.to_string()));
    }

    // Fallback to Host header for origin-form requests.
    for line in headers.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("host") {
                let (host, port) = parse_host_port(v.trim(), 80)?;
                let path = if target.starts_with('/') { target } else { "/" };
                return Some((host, port, path.to_string()));
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn spawn_echo_server() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = sock.read(&mut buf).await {
                        if n == 0 {
                            break;
                        }
                        if sock.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        addr
    }

    async fn spawn_mock_http_proxy(expected_auth: &str) -> SocketAddr {
        let expected_auth = expected_auth.to_string();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let expected = expected_auth.clone();
                tokio::spawn(async move {
                    let (head, _) = read_http_head(&mut client).await.unwrap();
                    let head_str = String::from_utf8_lossy(&head);
                    let first = head_str.lines().next().unwrap_or("");
                    let target = first.split_whitespace().nth(1).unwrap();
                    let auth_ok = head_str
                        .lines()
                        .any(|l| l.to_ascii_lowercase().starts_with("proxy-authorization:") && l.contains(&expected));
                    if !auth_ok {
                        let _ = client.write_all(b"HTTP/1.1 407 Proxy Auth Required\r\n\r\n").await;
                        return;
                    }
                    let mut target_stream = TcpStream::connect(target).await.unwrap();
                    client
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await
                        .unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut target_stream).await;
                });
            }
        });
        addr
    }

    async fn spawn_mock_socks5_proxy(expected_user: &str, expected_pass: &str, target_override: SocketAddr) -> (SocketAddr, tokio::sync::oneshot::Receiver<String>) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = std::sync::Arc::new(tokio::sync::Mutex::new(Some(tx)));
        let u = expected_user.to_string();
        let p = expected_pass.to_string();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let u = u.clone();
                let p = p.clone();
                let tx = tx.clone();
                tokio::spawn(async move {
                    let mut greet = [0u8; 4];
                    let n = client.read(&mut greet).await.unwrap();
                    assert_eq!(greet[0], 0x05);
                    assert!(greet[..n].contains(&0x02));
                    client.write_all(&[0x05, 0x02]).await.unwrap();

                    let mut auth_head = [0u8; 2];
                    client.read_exact(&mut auth_head).await.unwrap();
                    let ulen = auth_head[1] as usize;
                    let mut ubuf = vec![0u8; ulen];
                    client.read_exact(&mut ubuf).await.unwrap();
                    let mut plen = [0u8; 1];
                    client.read_exact(&mut plen).await.unwrap();
                    let mut pbuf = vec![0u8; plen[0] as usize];
                    client.read_exact(&mut pbuf).await.unwrap();
                    assert_eq!(String::from_utf8_lossy(&ubuf), u);
                    assert_eq!(String::from_utf8_lossy(&pbuf), p);
                    client.write_all(&[0x01, 0x00]).await.unwrap();

                    let mut req_head = [0u8; 4];
                    client.read_exact(&mut req_head).await.unwrap();
                    assert_eq!(req_head[3], 0x03); // Must receive ATYP=0x03 remote domain!
                    let mut dlen = [0u8; 1];
                    client.read_exact(&mut dlen).await.unwrap();
                    let mut domain = vec![0u8; dlen[0] as usize];
                    client.read_exact(&mut domain).await.unwrap();
                    let mut port_bytes = [0u8; 2];
                    client.read_exact(&mut port_bytes).await.unwrap();
                    let domain_str = String::from_utf8_lossy(&domain).to_string();
                    if let Some(sender) = tx.lock().await.take() {
                        let _ = sender.send(domain_str);
                    }

                    let mut upstream = TcpStream::connect(target_override).await.unwrap();
                    client
                        .write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                        .await
                        .unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                });
            }
        });
        (addr, rx)
    }

    #[tokio::test]
    async fn http_upstream_connect_tunnel_works() {
        let echo_addr = spawn_echo_server().await;
        let expected_b64 = base64::engine::general_purpose::STANDARD.encode("user1:pass1");
        let upstream_addr = spawn_mock_http_proxy(&expected_b64).await;

        let mut handle = LocalProxyServer::spawn(ProxyConfig {
            protocol: ProxyProtocol::Http,
            host: upstream_addr.ip().to_string(),
            port: upstream_addr.port(),
            username: Some("user1".to_string()),
            password: Some("pass1".to_string()),
            sync_geo: true,
        })
        .await
        .unwrap();

        let mut client = TcpStream::connect(handle.addr).await.unwrap();
        let connect_req = format!("CONNECT {echo_addr} HTTP/1.1\r\nHost: {echo_addr}\r\n\r\n");
        client.write_all(connect_req.as_bytes()).await.unwrap();

        let (head, _) = read_http_head(&mut client).await.unwrap();
        assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"));

        client.write_all(b"hello-veil-http").await.unwrap();
        let mut resp = [0u8; 15];
        client.read_exact(&mut resp).await.unwrap();
        assert_eq!(&resp, b"hello-veil-http");

        handle.stop();
    }

    #[tokio::test]
    async fn socks5_upstream_preserves_remote_dns_domain() {
        let echo_addr = spawn_echo_server().await;
        let (socks_addr, domain_rx) =
            spawn_mock_socks5_proxy("alice", "s3cr3t", echo_addr).await;

        let mut handle = LocalProxyServer::spawn(ProxyConfig {
            protocol: ProxyProtocol::Socks5,
            host: socks_addr.ip().to_string(),
            port: socks_addr.port(),
            username: Some("alice".to_string()),
            password: Some("s3cr3t".to_string()),
            sync_geo: true,
        })
        .await
        .unwrap();

        let mut client = TcpStream::connect(handle.addr).await.unwrap();
        client
            .write_all(b"CONNECT remote.example.internal:443 HTTP/1.1\r\nHost: remote.example.internal:443\r\n\r\n")
            .await
            .unwrap();

        let (head, _) = read_http_head(&mut client).await.unwrap();
        assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 200"));

        let received_domain = domain_rx.await.unwrap();
        assert_eq!(received_domain, "remote.example.internal");

        client.write_all(b"ping-socks5").await.unwrap();
        let mut buf = [0u8; 11];
        client.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"ping-socks5");

        handle.stop();
    }

    #[tokio::test]
    async fn fail_closed_returns_502_when_upstream_unreachable() {
        // Bind then drop to obtain a guaranteed unused local port.
        let dead_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_port = dead_listener.local_addr().unwrap().port();
        drop(dead_listener);

        let echo_addr = spawn_echo_server().await;
        let mut handle = LocalProxyServer::spawn(ProxyConfig {
            protocol: ProxyProtocol::Socks5,
            host: "127.0.0.1".to_string(),
            port: dead_port,
            username: None,
            password: None,
            sync_geo: false,
        })
        .await
        .unwrap();

        let mut client = TcpStream::connect(handle.addr).await.unwrap();
        let req = format!("CONNECT {echo_addr} HTTP/1.1\r\nHost: {echo_addr}\r\n\r\n");
        client.write_all(req.as_bytes()).await.unwrap();

        let (head, _) = read_http_head(&mut client).await.unwrap();
        assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 502"));

        handle.stop();
    }
}
