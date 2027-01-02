use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use reqwest::Client;
use uuid::Uuid;

use crate::error::{PulseError, PulseResult};
use crate::http;
use crate::models::AuthConfig;

/// How long we wait for the browser to hit the local OAuth callback endpoint.
const CALLBACK_TIMEOUT_SECS: u64 = 180;
/// Treat cached tokens as expired slightly before their real expiry to avoid racing the server.
const REFRESH_MARGIN_MS: i64 = 30_000;

fn jwt_substitute(raw: &str, vars: &HashMap<String, String>, unresolved: &mut Vec<String>) -> String {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());
    RE.replace_all(raw, |caps: &regex::Captures| {
        let name = caps[1].trim();
        match vars.get(name) {
            Some(v) => v.clone(),
            None => {
                if !unresolved.iter().any(|u| u == name) {
                    unresolved.push(name.to_string());
                }
                caps[0].to_string()
            }
        }
    })
    .into_owned()
}

/// JWT 自动签发（HS256 / HS384 / HS512）：注入 iat / exp 与自定义 JSON 声明，返回紧凑 token。
pub fn build_jwt(auth: &AuthConfig, vars: &HashMap<String, String>, unresolved: &mut Vec<String>) -> PulseResult<String> {
    use hmac::{Hmac, Mac};
    use sha2::{Sha256, Sha384, Sha512};

    let alg = match auth.jwt_algorithm.trim().to_ascii_uppercase().as_str() {
        "" | "HS256" => "HS256",
        "HS384" => "HS384",
        "HS512" => "HS512",
        other => return Err(PulseError::BadInput(format!("不支持的 JWT 算法：{other}（仅支持 HS256 / HS384 / HS512）"))),
    };
    let secret = jwt_substitute(&auth.jwt_secret, vars, unresolved);
    if secret.trim().is_empty() {
        return Err(PulseError::BadInput("JWT 签名密钥不能为空".into()));
    }
    let now = chrono::Utc::now().timestamp();
    let mut claims: serde_json::Map<String, serde_json::Value> = if auth.jwt_claims.trim().is_empty() {
        serde_json::Map::new()
    } else {
        let text = jwt_substitute(&auth.jwt_claims, vars, unresolved);
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(obj)) => obj,
            _ => return Err(PulseError::BadInput("JWT 自定义声明必须是 JSON 对象，如 {\"sub\":\"u1\"}".into())),
        }
    };
    claims.entry("iat").or_insert(serde_json::json!(now));
    if auth.jwt_exp_seconds > 0 {
        claims.entry("exp").or_insert(serde_json::json!(now + auth.jwt_exp_seconds));
    }
    let header = serde_json::json!({"alg": alg, "typ": "JWT"});
    let enc = |v: &serde_json::Value| -> PulseResult<String> {
        let text = serde_json::to_string(v).map_err(|e| PulseError::Other(e.to_string()))?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text.as_bytes()))
    };
    let signing_input = format!("{}.{}", enc(&header)?, enc(&serde_json::Value::Object(claims))?);
    let sign = |bytes: Vec<u8>| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let sig = match alg {
        "HS256" => {
            let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes())
                .map_err(|_| PulseError::BadInput("JWT 签名密钥无效".into()))?;
            mac.update(signing_input.as_bytes());
            sign(mac.finalize().into_bytes().to_vec())
        }
        "HS384" => {
            let mut mac = <Hmac<Sha384> as Mac>::new_from_slice(secret.as_bytes())
                .map_err(|_| PulseError::BadInput("JWT 签名密钥无效".into()))?;
            mac.update(signing_input.as_bytes());
            sign(mac.finalize().into_bytes().to_vec())
        }
        _ => {
            let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(secret.as_bytes())
                .map_err(|_| PulseError::BadInput("JWT 签名密钥无效".into()))?;
            mac.update(signing_input.as_bytes());
            sign(mac.finalize().into_bytes().to_vec())
        }
    };
    Ok(format!("{signing_input}.{sig}"))
}

#[derive(Debug, Clone)]
pub struct CachedToken {
    pub access_token: String,
    /// Unix milliseconds; None means the token does not expire.
    pub expires_at: Option<i64>,
    pub refresh_token: Option<String>,
}

/// In-memory OAuth 2.0 access token cache keyed by environment + grant + endpoint + client + scope.
#[derive(Debug, Default)]
pub struct OAuthTokenCache {
    map: HashMap<String, CachedToken>,
}

impl OAuthTokenCache {
    pub fn new() -> Self {
        Self { map: HashMap::new() }
    }

    /// Clear cached tokens. None clears everything; Some(env) only clears entries of that environment.
    /// Returns the number of removed entries.
    pub fn clear(&mut self, env_id: Option<&str>) -> usize {
        match env_id {
            None => {
                let removed = self.map.len();
                self.map.clear();
                removed
            }
            Some(env) => {
                let prefix = format!("{env}|");
                let before = self.map.len();
                self.map.retain(|k, _| !k.starts_with(&prefix));
                before - self.map.len()
            }
        }
    }

    fn key(env_id: Option<&str>, grant: &str, token_url: &str, client_id: &str, scope: &str) -> String {
        format!("{}|{}|{}|{}|{}", env_id.unwrap_or(""), grant, token_url, client_id, scope)
    }
}

pub struct OAuthOutcome {
    pub access_token: String,
    pub unresolved: Vec<String>,
}

struct TokenResponse {
    access_token: String,
    expires_at: Option<i64>,
    refresh_token: Option<String>,
}

/// Obtain an OAuth 2.0 access token for `auth`, using `cache` for reuse across requests.
/// Never holds the cache lock across an await point.
pub async fn oauth2_access_token(
    client: &Client,
    cache: &Mutex<OAuthTokenCache>,
    auth: &AuthConfig,
    vars: &HashMap<String, String>,
    env_id: Option<&str>,
) -> PulseResult<OAuthOutcome> {
    let mut unresolved: Vec<String> = Vec::new();
    let token_url = http::substitute(auth.token_url.trim(), vars, &mut unresolved);
    let auth_url = http::substitute(auth.auth_url.trim(), vars, &mut unresolved);
    let client_id = http::substitute(auth.client_id.trim(), vars, &mut unresolved);
    let client_secret = http::substitute(auth.client_secret.trim(), vars, &mut unresolved);
    let scope = http::substitute(auth.scope.trim(), vars, &mut unresolved);
    let config_refresh = http::substitute(auth.refresh_token.trim(), vars, &mut unresolved);

    if token_url.is_empty() {
        return Err(PulseError::BadInput("OAuth2 令牌地址 tokenUrl 不能为空".into()));
    }
    url::Url::parse(&token_url).map_err(|e| PulseError::BadInput(format!("OAuth2 令牌地址 tokenUrl 无效：{e}")))?;

    let grant = match auth.grant_type.trim() {
        "" => "client_credentials",
        g => g,
    };
    let key = OAuthTokenCache::key(env_id, grant, &token_url, &client_id, &scope);

    let now = chrono::Utc::now().timestamp_millis();
    let cached: Option<CachedToken> = {
        let guard = cache.lock().map_err(|_| PulseError::Other("OAuth 令牌缓存锁异常".into()))?;
        guard.map.get(&key).cloned()
    };
    if let Some(tok) = &cached {
        let valid = tok.expires_at.map(|e| e > now + REFRESH_MARGIN_MS).unwrap_or(true);
        if valid {
            return Ok(OAuthOutcome { access_token: tok.access_token.clone(), unresolved: Vec::new() });
        }
    }

    let prev_refresh = cached.as_ref().and_then(|t| t.refresh_token.clone()).filter(|s| !s.is_empty());
    let refresh_candidate = prev_refresh.clone().or_else(|| {
        if grant == "refresh_token" && !config_refresh.is_empty() {
            Some(config_refresh.clone())
        } else {
            None
        }
    });

    let token = match grant {
        "client_credentials" => {
            let form = client_credentials_form(&client_id, &client_secret, &scope);
            request_token(client, &token_url, &form).await?
        }
        "refresh_token" => {
            let rt = refresh_candidate
                .ok_or_else(|| PulseError::BadInput("OAuth2 缺少 refresh_token，无法刷新令牌".into()))?;
            let form = refresh_form(&rt, &client_id, &client_secret, &scope);
            request_token(client, &token_url, &form).await?
        }
        "authorization_code" => {
            let mut refreshed: Option<TokenResponse> = None;
            if let Some(rt) = refresh_candidate {
                let form = refresh_form(&rt, &client_id, &client_secret, &scope);
                if let Ok(t) = request_token(client, &token_url, &form).await {
                    refreshed = Some(t);
                }
            }
            match refreshed {
                Some(t) => t,
                None => {
                    authorization_code_flow(client, &auth_url, &token_url, &client_id, &client_secret, &scope, auth.pkce)
                        .await?
                }
            }
        }
        other => return Err(PulseError::BadInput(format!("不支持的 OAuth2 授权类型：{other}"))),
    };

    let final_refresh = token.refresh_token.clone().or(prev_refresh);
    {
        let mut guard = cache.lock().map_err(|_| PulseError::Other("OAuth 令牌缓存锁异常".into()))?;
        guard.map.insert(
            key,
            CachedToken {
                access_token: token.access_token.clone(),
                expires_at: token.expires_at,
                refresh_token: final_refresh,
            },
        );
    }
    Ok(OAuthOutcome { access_token: token.access_token, unresolved })
}

fn client_credentials_form(client_id: &str, client_secret: &str, scope: &str) -> Vec<(String, String)> {
    let mut form = vec![
        ("grant_type".to_string(), "client_credentials".to_string()),
        ("client_id".to_string(), client_id.to_string()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret".to_string(), client_secret.to_string()));
    }
    if !scope.is_empty() {
        form.push(("scope".to_string(), scope.to_string()));
    }
    form
}

fn refresh_form(refresh_token: &str, client_id: &str, client_secret: &str, scope: &str) -> Vec<(String, String)> {
    let mut form = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        ("refresh_token".to_string(), refresh_token.to_string()),
        ("client_id".to_string(), client_id.to_string()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret".to_string(), client_secret.to_string()));
    }
    if !scope.is_empty() {
        form.push(("scope".to_string(), scope.to_string()));
    }
    form
}

async fn request_token(client: &Client, token_url: &str, form: &[(String, String)]) -> PulseResult<TokenResponse> {
    let encoded = {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in form {
            serializer.append_pair(key, value);
        }
        serializer.finish()
    };
    let resp = client
        .post(token_url)
        .timeout(Duration::from_secs(15))
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(encoded)
        .send()
        .await
        .map_err(|e| PulseError::Other(format!("OAuth2 令牌请求失败：{e}")))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    let err_detail = || -> Option<String> {
        json.get("error_description")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| json.get("error").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))
            .map(|s| s.to_string())
    };
    if !status.is_success() {
        let snippet: String = text.trim().chars().take(200).collect();
        let msg = match err_detail() {
            Some(d) => format!("OAuth2 获取令牌失败（HTTP {}）：{}", status.as_u16(), d),
            None => format!("OAuth2 获取令牌失败（HTTP {}）：{}", status.as_u16(), snippet),
        };
        return Err(PulseError::Other(msg));
    }
    let access_token = match json.get("access_token").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        Some(t) => t.to_string(),
        None => {
            return Err(PulseError::Other(match err_detail() {
                Some(d) => format!("OAuth2 令牌响应缺少 access_token：{d}"),
                None => "OAuth2 令牌响应缺少 access_token".into(),
            }));
        }
    };
    let now = chrono::Utc::now().timestamp_millis();
    let expires_at = json
        .get("expires_in")
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok())))
        .map(|secs| now + secs.max(0) * 1000);
    let refresh_token = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Ok(TokenResponse { access_token, expires_at, refresh_token })
}

// ===================== PKCE / authorization code flow =====================

/// Random 43-character base64url (no padding) PKCE code_verifier.
pub(crate) fn pkce_verifier() -> String {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    bytes[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// S256 code_challenge = base64url_nopad(sha256(verifier)).
pub(crate) fn pkce_challenge(verifier: &str) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub(crate) fn build_authorize_url(
    auth_url: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
    code_challenge: Option<&str>,
) -> PulseResult<String> {
    let mut url = url::Url::parse(auth_url)
        .map_err(|e| PulseError::BadInput(format!("OAuth2 授权地址 authUrl 无效：{e}")))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", client_id);
        pairs.append_pair("redirect_uri", redirect_uri);
        if !scope.is_empty() {
            pairs.append_pair("scope", scope);
        }
        pairs.append_pair("state", state);
        if let Some(challenge) = code_challenge {
            pairs.append_pair("code_challenge", challenge);
            pairs.append_pair("code_challenge_method", "S256");
        }
    }
    Ok(url.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CallbackOutcome {
    /// Authorization code received for /callback.
    Code(String),
    /// Provider returned an error / error_description for /callback.
    Error(String),
    /// Request was not for /callback; it should get a 404 and the wait continues.
    Ignore,
}

/// Parse a raw HTTP request received on the local callback listener.
pub(crate) fn parse_callback(raw_request: &str, expected_state: &str) -> Result<CallbackOutcome, String> {
    let request_line = raw_request.lines().next().unwrap_or("").trim();
    let mut parts = request_line.split_whitespace();
    let _method = parts.next().ok_or_else(|| "OAuth2 回调请求格式无效".to_string())?;
    let target = parts.next().ok_or_else(|| "OAuth2 回调请求格式无效".to_string())?;

    let (path, query): (String, String) = if target.starts_with("http://") || target.starts_with("https://") {
        match url::Url::parse(target) {
            Ok(u) => (u.path().to_string(), u.query().unwrap_or("").to_string()),
            Err(_) => (target.to_string(), String::new()),
        }
    } else {
        match target.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (target.to_string(), String::new()),
        }
    };
    if path != "/callback" {
        return Ok(CallbackOutcome::Ignore);
    }
    let params: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let get = |name: &str| params.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());

    if let Some(err) = get("error").filter(|s| !s.is_empty()) {
        let msg = match get("error_description").filter(|s| !s.is_empty()) {
            Some(desc) => format!("{err}：{desc}"),
            None => err,
        };
        return Ok(CallbackOutcome::Error(msg));
    }
    let state = get("state").unwrap_or_default();
    if state != expected_state {
        return Err("OAuth2 回调 state 不匹配".to_string());
    }
    match get("code").filter(|s| !s.is_empty()) {
        Some(code) => Ok(CallbackOutcome::Code(code)),
        None => Err("OAuth2 回调缺少授权码 code".to_string()),
    }
}

fn open_browser(url: &str) {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn read_http_head(stream: &mut TcpStream) -> String {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32_768 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn write_http_response(stream: &mut TcpStream, status: u16, reason: &str, html: &str) {
    let body = html.as_bytes();
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn html_escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn wait_for_callback(listener: TcpListener, expected_state: &str, timeout: Duration) -> PulseResult<String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| PulseError::Other(format!("OAuth2 回调监听设置失败：{e}")))?;
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() >= deadline {
            return Err(PulseError::BadInput(format!("等待 OAuth 回调超时（{CALLBACK_TIMEOUT_SECS} 秒）")));
        }
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let raw = read_http_head(&mut stream);
                if raw.trim().is_empty() {
                    continue;
                }
                match parse_callback(&raw, expected_state) {
                    Ok(CallbackOutcome::Code(code)) => {
                        let html = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Pulse 授权完成</title></head><body><h3>Pulse 授权完成</h3><p>可关闭此页面返回 Pulse。</p></body></html>";
                        write_http_response(&mut stream, 200, "OK", html);
                        return Ok(code);
                    }
                    Ok(CallbackOutcome::Error(msg)) => {
                        let html = format!(
                            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Pulse 授权失败</title></head><body><h3>Pulse 授权失败</h3><p>{}</p></body></html>",
                            html_escape(&msg)
                        );
                        write_http_response(&mut stream, 200, "OK", &html);
                        return Err(PulseError::BadInput(format!("OAuth2 授权失败：{msg}")));
                    }
                    Ok(CallbackOutcome::Ignore) => {
                        write_http_response(&mut stream, 404, "Not Found", "<h3>404</h3>");
                        continue;
                    }
                    Err(msg) => {
                        write_http_response(&mut stream, 400, "Bad Request", "<h3>400</h3>");
                        return Err(PulseError::BadInput(msg));
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                return Err(PulseError::Other(format!("OAuth2 回调监听失败：{e}")));
            }
        }
    }
}

async fn authorization_code_flow(
    client: &Client,
    auth_url: &str,
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    scope: &str,
    pkce: bool,
) -> PulseResult<TokenResponse> {
    if auth_url.trim().is_empty() {
        return Err(PulseError::BadInput("OAuth2 授权地址 authUrl 不能为空".into()));
    }
    let verifier = if pkce { Some(pkce_verifier()) } else { None };
    let challenge = verifier.as_deref().map(pkce_challenge);
    let state = Uuid::new_v4().simple().to_string();

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| PulseError::Other(format!("无法绑定本地 OAuth 回调端口：{e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| PulseError::Other(format!("无法获取本地 OAuth 回调端口：{e}")))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let authorize_url = build_authorize_url(auth_url, client_id, &redirect_uri, scope, &state, challenge.as_deref())?;
    open_browser(&authorize_url);

    let expected_state = state.clone();
    let code = tokio::task::spawn_blocking(move || {
        wait_for_callback(listener, &expected_state, Duration::from_secs(CALLBACK_TIMEOUT_SECS))
    })
    .await
    .map_err(|e| PulseError::Other(format!("OAuth2 回调等待任务异常：{e}")))??;

    let mut form: Vec<(String, String)> = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code),
        ("redirect_uri".to_string(), redirect_uri),
        ("client_id".to_string(), client_id.to_string()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret".to_string(), client_secret.to_string()));
    }
    if let Some(v) = verifier {
        form.push(("code_verifier".to_string(), v));
    }
    request_token(client, token_url, &form).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Arc;

    struct MockServer {
        base: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    fn read_http_request(stream: &mut TcpStream) -> String {
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut header_end: Option<usize> = None;
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let end = match header_end {
            Some(e) => e,
            None => return String::from_utf8_lossy(&buf).into_owned(),
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let content_length = head
            .lines()
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                if k.trim().eq_ignore_ascii_case("content-length") {
                    v.trim().parse::<usize>().ok()
                } else {
                    None
                }
            })
            .unwrap_or(0);
        while buf.len() < end + content_length {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn spawn_mock(responses: Vec<(u16, String)>) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let queue: Arc<Mutex<VecDeque<(u16, String)>>> = Arc::new(Mutex::new(VecDeque::from(responses)));
        let rq = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                let req = read_http_request(&mut stream);
                rq.lock().unwrap().push(req);
                let (status, body) = queue.lock().unwrap().pop_front().unwrap_or((500, "{}".to_string()));
                let reason = match status {
                    200 => "OK",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        MockServer { base: format!("http://{addr}"), requests }
    }

    fn request_body(req: &str) -> String {
        req.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default()
    }

    fn oauth_auth(token_url: String, grant_type: &str) -> AuthConfig {
        AuthConfig {
            kind: "oauth2".into(),
            grant_type: grant_type.into(),
            token_url,
            client_id: "cid".into(),
            client_secret: "sec".into(),
            scope: "read write".into(),
            ..Default::default()
        }
    }

    #[test]
    #[test]
    fn jwt_hs256_has_valid_structure_and_signature() {
        let auth = AuthConfig {
            kind: "jwt".into(),
            jwt_algorithm: "HS256".into(),
            jwt_secret: "my-secret".into(),
            jwt_claims: r#"{"sub":"u-1","role":"{{role}}"}"#.into(),
            jwt_exp_seconds: 600,
            ..Default::default()
        };
        let mut vars = HashMap::new();
        vars.insert("role".to_string(), "admin".to_string());
        let mut unresolved = Vec::new();
        let token = build_jwt(&auth, &vars, &mut unresolved).unwrap();
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let decode = |p: &str| -> serde_json::Value {
            serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p).unwrap()).unwrap()
        };
        assert_eq!(decode(parts[0])["alg"], "HS256");
        let payload = decode(parts[1]);
        assert_eq!(payload["sub"], "u-1");
        assert_eq!(payload["role"], "admin");
        assert!(payload["exp"].as_i64().unwrap() > payload["iat"].as_i64().unwrap());
        use hmac::Mac as _;
        let mut mac = <hmac::Hmac<sha2::Sha256> as hmac::Mac>::new_from_slice(b"my-secret").unwrap();
        mac.update(format!("{}.{}", parts[0], parts[1]).as_bytes());
        let expected = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        assert_eq!(parts[2], expected);

        let mut bad = auth.clone();
        bad.jwt_secret = String::new();
        assert!(build_jwt(&bad, &vars, &mut unresolved).is_err());
        let mut bad2 = auth.clone();
        bad2.jwt_claims = "not json".into();
        assert!(build_jwt(&bad2, &vars, &mut unresolved).is_err());
    }

    fn pkce_verifier_and_challenge_shape() {
        let verifier = pkce_verifier();
        assert_eq!(verifier.len(), 43);
        assert!(verifier.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        let challenge = pkce_challenge(&verifier);
        assert_eq!(challenge.len(), 43);
        assert!(challenge.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(verifier, challenge);
        // RFC 7636 附录 B 测试向量
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn authorize_url_contains_required_params() {
        let url = build_authorize_url(
            "https://auth.example.com/authorize?prompt=consent",
            "cid",
            "http://127.0.0.1:8080/callback",
            "read write",
            "st4te",
            Some("chal"),
        )
        .unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("auth.example.com"));
        let pairs: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("response_type").map(String::as_str), Some("code"));
        assert_eq!(pairs.get("client_id").map(String::as_str), Some("cid"));
        assert_eq!(pairs.get("redirect_uri").map(String::as_str), Some("http://127.0.0.1:8080/callback"));
        assert_eq!(pairs.get("scope").map(String::as_str), Some("read write"));
        assert_eq!(pairs.get("state").map(String::as_str), Some("st4te"));
        assert_eq!(pairs.get("code_challenge").map(String::as_str), Some("chal"));
        assert_eq!(pairs.get("code_challenge_method").map(String::as_str), Some("S256"));
        assert_eq!(pairs.get("prompt").map(String::as_str), Some("consent"));

        // 非 PKCE 不带 code_challenge；空 scope 不传
        let url2 =
            build_authorize_url("https://auth.example.com/authorize", "cid", "http://127.0.0.1:1/callback", "", "s2", None)
                .unwrap();
        let pairs2: HashMap<String, String> = url::Url::parse(&url2).unwrap().query_pairs().into_owned().collect();
        assert!(!pairs2.contains_key("code_challenge"));
        assert!(!pairs2.contains_key("code_challenge_method"));
        assert!(!pairs2.contains_key("scope"));
        assert!(build_authorize_url("", "cid", "http://127.0.0.1:1/callback", "", "s", None).is_err());
    }

    #[test]
    fn parse_callback_extracts_code_and_rejects_bad_state_or_error() {
        let raw = "GET /callback?code=abc123&state=xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(parse_callback(raw, "xyz"), Ok(CallbackOutcome::Code("abc123".into())));

        // URL 编码的 code
        let raw_enc = "GET /callback?code=a%2Fb%2Bc&state=xyz HTTP/1.1\r\n\r\n";
        assert_eq!(parse_callback(raw_enc, "xyz"), Ok(CallbackOutcome::Code("a/b+c".into())));

        // state 不匹配
        let err = parse_callback(raw, "other").unwrap_err();
        assert!(err.contains("state"), "{err}");

        // state 缺失
        let raw_no_state = "GET /callback?code=abc HTTP/1.1\r\n\r\n";
        assert!(parse_callback(raw_no_state, "xyz").is_err());

        // error 参数（含 error_description，URL 编码）
        let raw_err = "GET /callback?error=access_denied&error_description=User%20denied%20access&state=xyz HTTP/1.1\r\n\r\n";
        match parse_callback(raw_err, "xyz") {
            Ok(CallbackOutcome::Error(msg)) => {
                assert!(msg.contains("access_denied"), "{msg}");
                assert!(msg.contains("User denied access"), "{msg}");
            }
            other => panic!("unexpected callback outcome: {other:?}"),
        }

        // 非 /callback 路径 → Ignore（回 404 继续等待）
        assert_eq!(parse_callback("GET /favicon.ico HTTP/1.1\r\n\r\n", "xyz"), Ok(CallbackOutcome::Ignore));

        // 不完整请求行 → 错误
        assert!(parse_callback("", "xyz").is_err());
    }

    #[tokio::test]
    async fn client_credentials_is_cached_and_sends_form_fields() {
        let mock = spawn_mock(vec![(
            200,
            r#"{"access_token":"tok-1","token_type":"Bearer","expires_in":3600,"refresh_token":"ref-1"}"#.to_string(),
        )]);
        let client = http::create_client().unwrap();
        let cache = Mutex::new(OAuthTokenCache::new());
        let token_url = format!("{}/token", mock.base);
        let auth = oauth_auth(token_url.clone(), "client_credentials");

        let first = oauth2_access_token(&client, &cache, &auth, &HashMap::new(), Some("env-1")).await.unwrap();
        assert_eq!(first.access_token, "tok-1");
        assert!(first.unresolved.is_empty());
        {
            let requests = mock.requests.lock().unwrap();
            assert_eq!(requests.len(), 1);
            let req = &requests[0];
            assert!(req.starts_with("POST /token "), "{req}");
            let lower = req.to_ascii_lowercase();
            assert!(lower.contains("content-type: application/x-www-form-urlencoded"), "{req}");
            let body = request_body(req);
            assert!(body.contains("grant_type=client_credentials"), "{body}");
            assert!(body.contains("client_id=cid"), "{body}");
            assert!(body.contains("client_secret=sec"), "{body}");
            assert!(body.contains("scope=read+write"), "{body}");
        }

        // 第二次命中内存缓存：不产生新请求
        let second = oauth2_access_token(&client, &cache, &auth, &HashMap::new(), Some("env-1")).await.unwrap();
        assert_eq!(second.access_token, "tok-1");
        assert_eq!(mock.requests.lock().unwrap().len(), 1);

        // 缓存 key 按环境隔离，并保留 refresh_token
        let key_env1 = OAuthTokenCache::key(Some("env-1"), "client_credentials", &token_url, "cid", "read write");
        let key_env2 = OAuthTokenCache::key(Some("env-2"), "client_credentials", &token_url, "cid", "read write");
        assert_ne!(key_env1, key_env2);
        let guard = cache.lock().unwrap();
        assert!(guard.map.contains_key(&key_env1));
        assert!(!guard.map.contains_key(&key_env2));
        assert_eq!(guard.map.get(&key_env1).and_then(|t| t.refresh_token.as_deref()), Some("ref-1"));
    }

    #[tokio::test]
    async fn expired_cache_refreshes_with_refresh_token_and_preserves_it() {
        let mock = spawn_mock(vec![(200, r#"{"access_token":"tok-2","token_type":"Bearer","expires_in":3600}"#.to_string())]);
        let client = http::create_client().unwrap();
        let cache = Mutex::new(OAuthTokenCache::new());
        let token_url = format!("{}/token", mock.base);
        let auth = oauth_auth(token_url.clone(), "authorization_code");
        let key = OAuthTokenCache::key(Some("e1"), "authorization_code", &token_url, "cid", "read write");
        {
            let mut guard = cache.lock().unwrap();
            guard.map.insert(
                key.clone(),
                CachedToken {
                    access_token: "old".into(),
                    expires_at: Some(chrono::Utc::now().timestamp_millis() - 10_000),
                    refresh_token: Some("ref-1".into()),
                },
            );
        }

        let before = chrono::Utc::now().timestamp_millis();
        let outcome = oauth2_access_token(&client, &cache, &auth, &HashMap::new(), Some("e1")).await.unwrap();
        assert_eq!(outcome.access_token, "tok-2");
        {
            let requests = mock.requests.lock().unwrap();
            assert_eq!(requests.len(), 1);
            let body = request_body(&requests[0]);
            assert!(body.contains("grant_type=refresh_token"), "{body}");
            assert!(body.contains("refresh_token=ref-1"), "{body}");
            assert!(body.contains("client_id=cid"), "{body}");
            assert!(body.contains("client_secret=sec"), "{body}");
        }
        let guard = cache.lock().unwrap();
        let cached = guard.map.get(&key).unwrap();
        assert_eq!(cached.access_token, "tok-2");
        // 响应未返回新 refresh_token 时保留旧的
        assert_eq!(cached.refresh_token.as_deref(), Some("ref-1"));
        let expires_at = cached.expires_at.expect("expires_at");
        assert!(expires_at > before + 30_000);
    }

    #[tokio::test]
    async fn token_endpoint_error_includes_description() {
        let mock = spawn_mock(vec![(400, r#"{"error":"invalid_client","error_description":"bad client"}"#.to_string())]);
        let client = http::create_client().unwrap();
        let cache = Mutex::new(OAuthTokenCache::new());
        let auth = oauth_auth(format!("{}/token", mock.base), "client_credentials");
        let err = oauth2_access_token(&client, &cache, &auth, &HashMap::new(), None).await.err().unwrap();
        let msg = err.to_string();
        assert!(msg.contains("bad client"), "{msg}");
        assert!(msg.contains("400"), "{msg}");
        assert_eq!(mock.requests.lock().unwrap().len(), 1);
        // 失败不写缓存
        assert!(cache.lock().unwrap().map.is_empty());
    }

    #[test]
    fn cache_clear_scopes_by_environment() {
        let mut cache = OAuthTokenCache::new();
        let token = |name: &str| CachedToken { access_token: name.into(), expires_at: None, refresh_token: None };
        cache.map.insert(OAuthTokenCache::key(Some("e1"), "client_credentials", "u", "c", "s"), token("a"));
        cache.map.insert(OAuthTokenCache::key(Some("e1"), "authorization_code", "u", "c", "s"), token("b"));
        cache.map.insert(OAuthTokenCache::key(Some("e2"), "client_credentials", "u", "c", "s"), token("c"));
        cache.map.insert(OAuthTokenCache::key(None, "client_credentials", "u", "c", "s"), token("d"));
        assert_eq!(cache.clear(Some("e1")), 2);
        assert_eq!(cache.map.len(), 2);
        assert_eq!(cache.clear(Some("missing")), 0);
        assert_eq!(cache.clear(None), 2);
        assert!(cache.map.is_empty());
    }
}
