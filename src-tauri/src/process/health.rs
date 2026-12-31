//! 健康检查：手写最小 HTTP/1.1 GET 客户端，避免为一个回环请求引入重型依赖。

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const HEALTH_REQUEST_TIMEOUT: Duration = Duration::from_secs(1);
pub const HEALTH_PATH: &str = "/health";
pub const MODELS_PATH: &str = "/v1/models";

pub fn health_payload_ready(status: u16, body: &str) -> bool {
    if status != 200 {
        return false;
    }
    let trimmed = body.trim();
    if trimmed.eq_ignore_ascii_case("ok") {
        return true;
    }
    serde_json::from_str::<serde_json::Value>(trimmed)
        .ok()
        .and_then(|value| {
            value
                .get("status")
                .and_then(|status| status.as_str())
                .map(|status| status.eq_ignore_ascii_case("ok"))
        })
        .unwrap_or(false)
}

pub fn models_payload_ready(status: u16, body: &str) -> bool {
    if status != 200 {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(body.trim())
        .ok()
        .and_then(|value| {
            value
                .get("data")
                .and_then(|data| data.as_array())
                .map(|items| !items.is_empty())
        })
        .unwrap_or(false)
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "HTTP 响应不完整".to_string())?;
    let status_line = head
        .lines()
        .next()
        .ok_or_else(|| "HTTP 响应缺少状态行".to_string())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| "HTTP 响应状态行格式异常".to_string())?
        .parse::<u16>()
        .map_err(|_| "HTTP 响应状态码无效".to_string())?;

    let content_length = head.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("content-length") {
            value.trim().parse::<usize>().ok()
        } else {
            None
        }
    });
    let body = match content_length {
        Some(length) => body.get(..length).unwrap_or(body).to_string(),
        None => body.to_string(),
    };
    Ok((status, body))
}

fn response_complete(raw: &[u8]) -> bool {
    let Some(header_end) = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
    else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let content_length = head.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("content-length") {
            value.trim().parse::<usize>().ok()
        } else {
            None
        }
    });
    match content_length {
        Some(length) => raw.len() >= header_end + length,
        None => false,
    }
}

/// 发起一次 GET 请求，返回状态码与响应体；超时、连接失败与畸形响应均返回错误字符串。
pub async fn http_get(
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(u16, String), String> {
    let request = async {
        let mut stream = TcpStream::connect((host, port))
            .await
            .map_err(|e| format!("连接 {host}:{port} 失败：{e}"))?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .await
            .map_err(|e| format!("发送请求失败：{e}"))?;
        stream
            .flush()
            .await
            .map_err(|e| format!("发送请求失败：{e}"))?;

        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let read = stream
                .read(&mut chunk)
                .await
                .map_err(|e| format!("读取响应失败：{e}"))?;
            if read == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..read]);
            if buf.len() > 1024 * 1024 {
                return Err("HTTP 响应过大".to_string());
            }
            if response_complete(&buf) {
                break;
            }
        }
        parse_http_response(&buf)
    };

    tokio::time::timeout(timeout, request)
        .await
        .map_err(|_| "HTTP 请求超时".to_string())?
}

pub trait HealthProbe: Send + Sync {
    fn check<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
}

/// 生产实现：先查 `/health`，失败再回退 `/v1/models`。
pub struct HttpHealthProbe;

impl HealthProbe for HttpHealthProbe {
    fn check<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            if let Ok((status, body)) =
                http_get(host, port, HEALTH_PATH, HEALTH_REQUEST_TIMEOUT).await
            {
                if health_payload_ready(status, &body) {
                    return true;
                }
            }
            match http_get(host, port, MODELS_PATH, HEALTH_REQUEST_TIMEOUT).await {
                Ok((status, body)) => models_payload_ready(status, &body),
                Err(_) => false,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

    fn response(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// 起一个回环假服务：按路径返回预设响应，并记录收到的请求路径。
    async fn spawn_fake_server(
        routes: Vec<(&'static str, String)>,
    ) -> (u16, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let handle = tokio::spawn(async move {
            for _ in 0..routes.len() {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                seen_clone.lock().unwrap().push(path.clone());
                let body = routes
                    .iter()
                    .find(|(route, _)| *route == path)
                    .map(|(_, body)| body.clone())
                    .unwrap_or_else(|| response("404 Not Found", "{}"));
                let _ = socket.write_all(body.as_bytes()).await;
            }
        });
        (port, seen, handle)
    }

    #[test]
    fn readiness_payload_checks_are_strict_about_model_loaded() {
        assert!(health_payload_ready(200, r#"{"status":"ok"}"#));
        assert!(!health_payload_ready(503, r#"{"status":"ok"}"#));
        assert!(!health_payload_ready(200, r#"{"status":"loading model"}"#));
        assert!(!health_payload_ready(200, "not json"));

        assert!(models_payload_ready(200, r#"{"data":[{"id":"demo"}]}"#));
        assert!(!models_payload_ready(200, r#"{"data":[]}"#));
        assert!(!models_payload_ready(500, r#"{"data":[{"id":"demo"}]}"#));
        assert!(!models_payload_ready(200, "{}"));
    }

    #[tokio::test]
    async fn http_get_reads_status_and_body_from_content_length() {
        let (port, _seen, handle) =
            spawn_fake_server(vec![("/health", response("200 OK", r#"{"status":"ok"}"#))]).await;
        let (status, body) = http_get("127.0.0.1", port, "/health", Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, r#"{"status":"ok"}"#);
        handle.await.unwrap();
    }

    #[tokio::test]
    async fn health_probe_falls_back_to_v1_models_when_health_not_ready() {
        let (port, seen, handle) = spawn_fake_server(vec![
            (
                "/health",
                response("503 Service Unavailable", r#"{"error":"Loading model"}"#),
            ),
            ("/v1/models", response("200 OK", r#"{"data":[{"id":"demo"}]}"#)),
        ])
        .await;

        let ready = HttpHealthProbe.check("127.0.0.1", port).await;
        assert!(ready, "health 未就绪时应回退 /v1/models 并判定就绪");
        handle.await.unwrap();
        assert_eq!(*seen.lock().unwrap(), vec!["/health", "/v1/models"]);
    }

    #[tokio::test]
    async fn health_probe_returns_false_when_both_endpoints_fail() {
        let (port, _seen, handle) = spawn_fake_server(vec![
            ("/health", response("503 Service Unavailable", r#"{"status":"loading"}"#)),
            ("/v1/models", response("200 OK", r#"{"data":[]}"#)),
        ])
        .await;

        assert!(!HttpHealthProbe.check("127.0.0.1", port).await);
        handle.await.unwrap();
    }

    #[tokio::test]
    async fn http_get_times_out_on_silent_server() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let accept = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            // 故意不响应，让客户端超时。
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let err = http_get("127.0.0.1", port, "/health", Duration::from_millis(50))
            .await
            .unwrap_err();
        assert!(err.contains("超时"), "实际错误：{err}");
        accept.abort();
    }
}
