//! 连接预探测：测量 DNS 解析、TCP 建连与（https 时）TLS 握手的耗时。
//!
//! 预探测只建立连接、不发送任何 HTTP 请求；结果用于响应区的「耗时拆解」。
//! 数值反映的是一次全新连接的成本，可能与实际请求（连接池复用、代理、HTTP/2 复用）略有差异。

use std::time::{Duration, Instant};

use crate::models::TimingBreakdown;

const STEP_TIMEOUT: Duration = Duration::from_secs(5);

/// 对 http / https URL 做一次连接预探测；其他协议或解析失败时返回 None。
pub async fn preflight(url: &str) -> Option<TimingBreakdown> {
    let parsed = url::Url::parse(url).ok()?;
    let scheme = parsed.scheme().to_string();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_string();
    let port = parsed.port_or_known_default()?;

    let t0 = Instant::now();
    let lookup = tokio::time::timeout(STEP_TIMEOUT, tokio::net::lookup_host((host.as_str(), port))).await;
    let addrs: Vec<std::net::SocketAddr> = match lookup {
        Ok(Ok(iter)) => iter.collect(),
        _ => {
            return Some(TimingBreakdown {
                dns_ms: None,
                tcp_ms: None,
                tls_ms: None,
            })
        }
    };
    let dns_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if addrs.is_empty() {
        return Some(TimingBreakdown {
            dns_ms: Some(dns_ms),
            tcp_ms: None,
            tls_ms: None,
        });
    }

    let mut tcp_ms = None;
    let mut tls_ms = None;
    for addr in addrs.into_iter().take(3) {
        let t1 = Instant::now();
        let connected = tokio::time::timeout(STEP_TIMEOUT, tokio::net::TcpStream::connect(addr)).await;
        let stream = match connected {
            Ok(Ok(s)) => s,
            _ => continue,
        };
        tcp_ms = Some(t1.elapsed().as_secs_f64() * 1000.0);

        if scheme == "https" {
            let connector = match native_tls::TlsConnector::new() {
                Ok(c) => tokio_native_tls::TlsConnector::from(c),
                Err(_) => break,
            };
            let t2 = Instant::now();
            let handshake = tokio::time::timeout(STEP_TIMEOUT, connector.connect(host.as_str(), stream)).await;
            if let Ok(Ok(_)) = handshake {
                tls_ms = Some(t2.elapsed().as_secs_f64() * 1000.0);
            }
        }
        break;
    }

    Some(TimingBreakdown {
        dns_ms: Some(dns_ms),
        tcp_ms,
        tls_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn non_http_urls_are_skipped() {
        assert!(preflight("ws://example.com/socket").await.is_none());
        assert!(preflight("not a url").await.is_none());
    }

    #[tokio::test]
    async fn local_http_server_reports_dns_and_tcp() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                if listener.accept().await.is_err() {
                    break;
                }
            }
        });
        let t = preflight(&format!("http://127.0.0.1:{port}/x")).await.unwrap();
        assert!(t.dns_ms.is_some());
        assert!(t.tcp_ms.is_some());
        assert!(t.tls_ms.is_none());
    }
}
