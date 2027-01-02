//! P1-2 实时调试：SSE（Server-Sent Events）与 WebSocket 连接管理。
//! 连接在后端 tokio 任务中维持，通过 Tauri 事件 `pulse://sse-event` / `pulse://ws-event` 向前端推送消息。
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use crate::error::{PulseError, PulseResult};
use crate::models::KV;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeRequest {
    pub connection_id: String,
    /// "sse" | "ws"
    pub protocol: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<KV>,
    pub body: String,
    pub project_id: Option<String>,
    pub env_id: Option<String>,
}

impl Default for RealtimeRequest {
    fn default() -> Self {
        Self {
            connection_id: String::new(),
            protocol: "sse".into(),
            method: "GET".into(),
            url: String::new(),
            headers: Vec::new(),
            body: String::new(),
            project_id: None,
            env_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealtimeEvent {
    pub connection_id: String,
    /// open | message | error | closed
    pub kind: String,
    pub event: String,
    pub data: String,
    pub binary: bool,
    pub status: Option<u16>,
    pub message: String,
    pub ts: i64,
}

impl RealtimeEvent {
    fn new(connection_id: &str, kind: &str) -> Self {
        Self {
            connection_id: connection_id.to_string(),
            kind: kind.to_string(),
            event: String::new(),
            data: String::new(),
            binary: false,
            status: None,
            message: String::new(),
            ts: chrono::Utc::now().timestamp_millis(),
        }
    }
}

struct RealtimeHandle {
    cancel: CancellationToken,
    tx: Option<mpsc::UnboundedSender<String>>,
}

static CONNECTIONS: LazyLock<Mutex<HashMap<String, RealtimeHandle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock_conns() -> std::sync::MutexGuard<'static, HashMap<String, RealtimeHandle>> {
    CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner())
}

fn stop_inner(connection_id: &str) {
    if let Some(handle) = lock_conns().remove(connection_id) {
        handle.cancel.cancel();
        // tx 随 handle 一起丢弃：WS 循环收到 None 后发送 Close 帧并退出
    }
}

/// 解析单个 SSE 事件块（已去除块分隔符）：返回 (event 名称, data 文本)。
pub fn parse_sse_block(block: &str) -> Option<(String, String)> {
    let mut event = "message".to_string();
    let mut data_lines: Vec<String> = Vec::new();
    for raw in block.lines() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() || line.starts_with(':') {
            continue;
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => event = value.to_string(),
            "data" => data_lines.push(value.to_string()),
            _ => {}
        }
    }
    if data_lines.is_empty() {
        None
    } else {
        Some((event, data_lines.join("\n")))
    }
}

/// 从缓冲区中取出一个完整 SSE 事件块（以空行分隔；兼容 \n\n 与 \r\n\r\n）。
fn take_sse_block(buf: &mut String) -> Option<String> {
    let bytes = buf.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            let block = buf[..i].to_string();
            buf.drain(..i + 2);
            return Some(block);
        }
        if bytes[i] == b'\r' && i + 3 < bytes.len() && &bytes[i..i + 4] == b"\r\n\r\n" {
            let block = buf[..i].to_string();
            buf.drain(..i + 4);
            return Some(block);
        }
        i += 1;
    }
    None
}

/// SSE 主循环：发送请求并持续读取事件流。`req` 由调用方按真实配置构建好。
pub async fn run_sse_request<F>(
    req: reqwest::RequestBuilder,
    cancel: CancellationToken,
    connection_id: String,
    emit: F,
) where
    F: Fn(RealtimeEvent) + Send + Sync + 'static,
{
    let resp = tokio::select! {
        _ = cancel.cancelled() => {
            let mut ev = RealtimeEvent::new(&connection_id, "closed");
            ev.message = "已主动断开".into();
            emit(ev);
            return;
        }
        r = req.send() => r,
    };
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            let mut ev = RealtimeEvent::new(&connection_id, "error");
            ev.message = format!("连接失败：{e}");
            emit(ev);
            return;
        }
    };
    let status = resp.status().as_u16();
    {
        let mut ev = RealtimeEvent::new(&connection_id, "open");
        ev.status = Some(status);
        ev.message = format!("已连接（HTTP {status}）");
        emit(ev);
    }
    if !resp.status().is_success() {
        let mut ev = RealtimeEvent::new(&connection_id, "closed");
        ev.status = Some(status);
        ev.message = format!("服务端返回 HTTP {status}");
        emit(ev);
        return;
    }
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let mut ev = RealtimeEvent::new(&connection_id, "closed");
                ev.message = "已主动断开".into();
                emit(ev);
                break;
            }
            chunk = stream.next() => {
                match chunk {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        while let Some(block) = take_sse_block(&mut buf) {
                            if let Some((event, data)) = parse_sse_block(&block) {
                                let mut ev = RealtimeEvent::new(&connection_id, "message");
                                ev.event = event;
                                ev.data = data;
                                emit(ev);
                            }
                        }
                    }
                    Some(Err(e)) => {
                        let mut ev = RealtimeEvent::new(&connection_id, "error");
                        ev.message = format!("读取流失败：{e}");
                        emit(ev);
                        break;
                    }
                    None => {
                        // 流结束时处理剩余缓冲区（最后一条事件可能没有结尾空行）
                        if let Some((event, data)) = parse_sse_block(&buf) {
                            let mut ev = RealtimeEvent::new(&connection_id, "message");
                            ev.event = event;
                            ev.data = data;
                            emit(ev);
                        }
                        let mut ev = RealtimeEvent::new(&connection_id, "closed");
                        ev.message = "服务端关闭连接".into();
                        emit(ev);
                        break;
                    }
                }
            }
        }
    }
}

/// WebSocket 主循环：握手 → 接收消息 → 发送队列消息 → 关闭。
pub async fn run_ws<F>(
    url: String,
    headers: Vec<(String, String)>,
    mut rx: mpsc::UnboundedReceiver<String>,
    cancel: CancellationToken,
    connection_id: String,
    emit: F,
) where
    F: Fn(RealtimeEvent) + Send + Sync + 'static,
{
    let mut request = match url.as_str().into_client_request() {
        Ok(r) => r,
        Err(e) => {
            let mut ev = RealtimeEvent::new(&connection_id, "error");
            ev.message = format!("WebSocket 地址无效：{e}");
            emit(ev);
            return;
        }
    };
    for (k, v) in &headers {
        if let (Ok(name), Ok(val)) = (
            k.parse::<tokio_tungstenite::tungstenite::http::HeaderName>(),
            v.parse::<tokio_tungstenite::tungstenite::http::HeaderValue>(),
        ) {
            request.headers_mut().insert(name, val);
        }
    }
    let connected = tokio::time::timeout(Duration::from_secs(12), tokio_tungstenite::connect_async(request)).await;
    let (ws_stream, resp) = match connected {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => {
            let mut ev = RealtimeEvent::new(&connection_id, "error");
            ev.message = format!("WebSocket 连接失败：{e}");
            emit(ev);
            return;
        }
        Err(_) => {
            let mut ev = RealtimeEvent::new(&connection_id, "error");
            ev.message = "WebSocket 连接超时（12 秒）".into();
            emit(ev);
            return;
        }
    };
    {
        let mut ev = RealtimeEvent::new(&connection_id, "open");
        ev.status = Some(resp.status().as_u16());
        ev.message = "WebSocket 已连接".into();
        emit(ev);
    }
    let (mut sink, mut stream) = ws_stream.split();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = sink.send(Message::Close(None)).await;
                let mut ev = RealtimeEvent::new(&connection_id, "closed");
                ev.message = "已主动断开".into();
                emit(ev);
                break;
            }
            out = rx.recv() => {
                match out {
                    Some(text) => {
                        if let Err(e) = sink.send(Message::Text(text.into())).await {
                            let mut ev = RealtimeEvent::new(&connection_id, "error");
                            ev.message = format!("发送失败：{e}");
                            emit(ev);
                            break;
                        }
                    }
                    None => {
                        let _ = sink.send(Message::Close(None)).await;
                        let mut ev = RealtimeEvent::new(&connection_id, "closed");
                        ev.message = "连接已关闭".into();
                        emit(ev);
                        break;
                    }
                }
            }
            incoming = stream.next() => {
                match incoming {
                    Some(Ok(msg)) => match msg {
                        Message::Text(text) => {
                            let mut ev = RealtimeEvent::new(&connection_id, "message");
                            ev.data = text.to_string();
                            emit(ev);
                        }
                        Message::Binary(bytes) => {
                            use base64::Engine as _;
                            let mut ev = RealtimeEvent::new(&connection_id, "message");
                            ev.binary = true;
                            ev.data = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            emit(ev);
                        }
                        Message::Ping(payload) => {
                            let _ = sink.send(Message::Pong(payload)).await;
                        }
                        Message::Pong(_) => {}
                        Message::Close(frame) => {
                            let mut ev = RealtimeEvent::new(&connection_id, "closed");
                            ev.message = match frame {
                                Some(f) => format!("服务端关闭连接（{} {}）", f.code, f.reason),
                                None => "服务端关闭连接".into(),
                            };
                            emit(ev);
                            break;
                        }
                        Message::Frame(_) => {}
                    },
                    Some(Err(e)) => {
                        let mut ev = RealtimeEvent::new(&connection_id, "error");
                        ev.message = format!("接收失败：{e}");
                        emit(ev);
                        break;
                    }
                    None => {
                        let mut ev = RealtimeEvent::new(&connection_id, "closed");
                        ev.message = "连接已关闭".into();
                        emit(ev);
                        break;
                    }
                }
            }
        }
    }
}

// ===================== Tauri 命令 =====================

#[tauri::command]
pub async fn start_realtime(app: AppHandle, state: State<'_, AppState>, request: RealtimeRequest) -> PulseResult<String> {
    let protocol = request.protocol.trim().to_ascii_lowercase();
    if protocol != "sse" && protocol != "ws" {
        return Err(PulseError::BadInput("不支持的实时协议（仅支持 sse / ws）".into()));
    }
    let conn_id = request.connection_id.trim().to_string();
    if conn_id.is_empty() {
        return Err(PulseError::BadInput("连接 ID 不能为空".into()));
    }
    let mut url = request.url.trim().to_string();
    if url.is_empty() {
        return Err(PulseError::BadInput("URL 不能为空".into()));
    }
    if !url.contains("://") {
        url = format!("{}://{url}", if protocol == "ws" { "ws" } else { "http" });
    }
    // 变量替换（环境 / 全局 / 内置动态变量）
    let mut vars: HashMap<String, String> = HashMap::new();
    if let Some(pid) = request.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(conn) = state.db.lock() {
            vars = crate::vars::resolve_for_request(&conn, Some(pid), request.env_id.as_deref().filter(|s| !s.is_empty()), None, &[])
                .unwrap_or_default();
        }
    }
    let mut unresolved: Vec<String> = Vec::new();
    let url = crate::http::substitute(&url, &vars, &mut unresolved);
    let mut headers: Vec<(String, String)> = Vec::new();
    for kv in &request.headers {
        if !kv.enabled || kv.key.trim().is_empty() {
            continue;
        }
        let key = crate::http::substitute(kv.key.trim(), &vars, &mut unresolved);
        let val = crate::http::substitute(&kv.value, &vars, &mut unresolved);
        headers.push((key, val));
    }
    let body = crate::http::substitute(&request.body, &vars, &mut unresolved);

    stop_inner(&conn_id);
    let cancel = CancellationToken::new();
    if protocol == "sse" {
        let (client, ssl_verify) = {
            let conn = state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))?;
            let ext = crate::netclient::load_ext_settings(&conn).unwrap_or_default();
            let settings = crate::db::get_settings(&conn).unwrap_or_default();
            let client = state.client_for_settings(&ext, true, settings.ssl_verify)?;
            (client, settings.ssl_verify)
        };
        let _ = ssl_verify;
        let method = reqwest::Method::from_bytes(request.method.trim().to_ascii_uppercase().as_bytes())
            .unwrap_or(reqwest::Method::GET);
        let mut builder = client.request(method, &url);
        for (k, v) in &headers {
            builder = builder.header(k, v);
        }
        if !body.trim().is_empty() {
            builder = builder.body(body);
        }
        lock_conns().insert(conn_id.clone(), RealtimeHandle { cancel: cancel.clone(), tx: None });
        let cid = conn_id.clone();
        tokio::spawn(async move {
            let app2 = app.clone();
            let cid2 = cid.clone();
            run_sse_request(builder, cancel, cid, move |ev| {
                let _ = app2.emit("pulse://sse-event", &ev);
            })
            .await;
            lock_conns().remove(&cid2);
        });
    } else {
        let (tx, rx) = mpsc::unbounded_channel::<String>();
        lock_conns().insert(conn_id.clone(), RealtimeHandle { cancel: cancel.clone(), tx: Some(tx) });
        let cid = conn_id.clone();
        tokio::spawn(async move {
            let app2 = app.clone();
            let cid2 = cid.clone();
            run_ws(url, headers, rx, cancel, cid, move |ev| {
                let _ = app2.emit("pulse://ws-event", &ev);
            })
            .await;
            lock_conns().remove(&cid2);
        });
    }
    Ok(conn_id)
}

#[tauri::command]
pub fn stop_realtime(connection_id: String) -> PulseResult<()> {
    stop_inner(connection_id.trim());
    Ok(())
}

#[tauri::command]
pub fn send_realtime_message(connection_id: String, text: String) -> PulseResult<()> {
    let guard = lock_conns();
    let Some(handle) = guard.get(connection_id.trim()) else {
        return Err(PulseError::BadInput("当前没有已建立的连接".into()));
    };
    match &handle.tx {
        Some(tx) => tx.send(text).map_err(|_| PulseError::Other("连接已断开，发送失败".into())),
        None => Err(PulseError::BadInput("SSE 连接为只读，不能发送消息".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn sse_block_parsing_handles_event_data_comments_and_crlf() {
        let (event, data) = parse_sse_block("event: order\ndata: {\"id\":1}\n: keep-alive").unwrap();
        assert_eq!(event, "order");
        assert_eq!(data, "{\"id\":1}");
        let (event, data) = parse_sse_block("data: line1\ndata: line2\n").unwrap();
        assert_eq!(event, "message");
        assert_eq!(data, "line1\nline2");
        assert!(parse_sse_block(": comment only\n\n").is_none());

        let mut buf = String::from("data: a\r\n\r\ndata: b\n\ndata: partial");
        assert_eq!(take_sse_block(&mut buf).unwrap(), "data: a");
        assert_eq!(take_sse_block(&mut buf).unwrap(), "data: b");
        assert!(take_sse_block(&mut buf).is_none());
        assert_eq!(buf, "data: partial");
    }

    #[tokio::test]
    async fn sse_stream_delivers_events_and_closes() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            sock.write_all(b"event: tick\ndata: 1\n\ndata: hello\n\n").await.unwrap();
            sock.flush().await.unwrap();
        });
        let (tx, mut rx) = mpsc::unbounded_channel::<RealtimeEvent>();
        let cancel = CancellationToken::new();
        let client = reqwest::Client::new();
        let req = client.get(format!("http://{addr}/events"));
        let conn = tokio::spawn(run_sse_request(req, cancel, "c1".into(), move |ev| {
            let _ = tx.send(ev);
        }));
        let mut kinds: Vec<String> = Vec::new();
        let mut messages: Vec<(String, String)> = Vec::new();
        for _ in 0..12 {
            match tokio::time::timeout(Duration::from_secs(3), rx.recv()).await {
                Ok(Some(ev)) => {
                    kinds.push(ev.kind.clone());
                    if ev.kind == "message" {
                        messages.push((ev.event.clone(), ev.data.clone()));
                    }
                    if ev.kind == "closed" {
                        break;
                    }
                }
                _ => break,
            }
        }
        let _ = conn.await;
        assert_eq!(kinds.first().map(String::as_str), Some("open"));
        assert!(messages.iter().any(|(e, d)| e == "tick" && d == "1"), "{messages:?}");
        assert!(messages.iter().any(|(e, d)| e == "message" && d == "hello"), "{messages:?}");
        assert!(kinds.iter().any(|k| k == "closed"), "{kinds:?}");
    }

    #[tokio::test]
    async fn websocket_echo_and_close() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            while let Some(Ok(msg)) = ws.next().await {
                match msg {
                    Message::Text(t) => {
                        let reply = format!("echo:{t}");
                        ws.send(Message::Text(reply.into())).await.unwrap();
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        });
        let (tx, rx) = mpsc::unbounded_channel::<String>();
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<RealtimeEvent>();
        let cancel = CancellationToken::new();
        let handle = tokio::spawn(run_ws(
            format!("ws://{addr}/ws"),
            Vec::new(),
            rx,
            cancel.clone(),
            "ws1".into(),
            move |ev| {
                let _ = ev_tx.send(ev);
            },
        ));
        // 等待连接打开
        let mut opened = false;
        for _ in 0..20 {
            if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await {
                if ev.kind == "open" {
                    opened = true;
                    break;
                }
            }
        }
        assert!(opened, "WebSocket 应成功连接");
        tx.send("hello".into()).unwrap();
        let mut got = String::new();
        for _ in 0..20 {
            if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await {
                if ev.kind == "message" {
                    got = ev.data;
                    break;
                }
            }
        }
        assert_eq!(got, "echo:hello");
        cancel.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(3), handle).await;
    }
}
