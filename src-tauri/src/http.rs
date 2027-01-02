use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use base64::Engine as _;
use regex::Regex;
use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Method, Version};
use uuid::Uuid;

use crate::cookies::guess_content_type;
use crate::error::{PulseError, PulseResult};
use crate::models::{AppSettings, KV, RequestPayload};

static VAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());

#[allow(dead_code)]
pub fn create_client() -> PulseResult<Client> {
    create_client_with(true, true)
}

/// Build an HTTP client with explicit redirect / TLS-verification behaviour.
#[allow(dead_code)]
pub fn create_client_with(follow_redirects: bool, ssl_verify: bool) -> PulseResult<Client> {
    // Cookies live in the per-project store and are sent explicitly via the Cookie header;
    // reqwest's built-in jar is intentionally NOT used (it would mix projects and duplicate headers).
    let redirect = if follow_redirects {
        reqwest::redirect::Policy::limited(10)
    } else {
        reqwest::redirect::Policy::none()
    };
    let mut builder = Client::builder()
        .user_agent(format!("Pulse/{} (local API client)", env!("CARGO_PKG_VERSION")))
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(redirect);
    if !ssl_verify {
        builder = builder.danger_accept_invalid_certs(true);
    }
    Ok(builder.build()?)
}

fn builtin_var(name: &str) -> Option<String> {
    crate::vars::builtin_var(name)
}

/// Resolve `{{variable}}` placeholders using environment variables and a few built-in dynamic values.
pub fn substitute(input: &str, vars: &HashMap<String, String>, unresolved: &mut Vec<String>) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    VAR_RE
        .replace_all(input, |caps: &regex::Captures<'_>| -> String {
            let raw = &caps[0];
            let name = caps[1].trim();
            if let Some(v) = vars.get(name) {
                return v.clone();
            }
            if let Some(v) = builtin_var(name) {
                return v;
            }
            if !name.starts_with('$') && !unresolved.iter().any(|u| u == name) {
                unresolved.push(name.to_string());
            }
            raw.to_string()
        })
        .into_owned()
}

pub struct DigestCreds {
    pub username: String,
    pub password: String,
}

pub struct BuiltRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Option<Duration>,
    pub unresolved: Vec<String>,
    pub digest: Option<DigestCreds>,
}

fn header_present(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
}

fn push_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) -> PulseResult<()> {
    HeaderName::from_bytes(name.as_bytes())
        .map_err(|_| PulseError::BadInput(format!("请求头名称无效：{name}")))?;
    HeaderValue::from_str(value)
        .map_err(|_| PulseError::BadInput(format!("请求头 {name} 的值包含非法字符")))?;
    headers.push((name.to_string(), value.to_string()));
    Ok(())
}

/// 请求/历史快照中捕获的请求体文本上限（64 KB）；超出部分截断并标记。
pub const REQUEST_BODY_CAPTURE_LIMIT: usize = 64 * 1024;

/// 实际发送请求体的捕获结果：文本（截断后）、是否截断、原始字节数与是否二进制。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CapturedBody {
    pub text: String,
    pub truncated: bool,
    pub size: usize,
    pub binary: bool,
}

/// 捕获请求体用于「实际请求」页签与历史快照：文本按字符边界截断到 64 KB，二进制（非 UTF-8 或含 NUL）只记大小。
pub fn capture_request_body(body: Option<&[u8]>) -> CapturedBody {
    let Some(bytes) = body else { return CapturedBody::default() };
    let size = bytes.len();
    if size == 0 {
        return CapturedBody::default();
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return CapturedBody { binary: true, size, ..Default::default() };
    };
    if bytes.iter().take(4096).any(|b| *b == 0) {
        return CapturedBody { binary: true, size, ..Default::default() };
    }
    if size <= REQUEST_BODY_CAPTURE_LIMIT {
        return CapturedBody { text: text.to_string(), size, ..Default::default() };
    }
    let mut end = REQUEST_BODY_CAPTURE_LIMIT;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    CapturedBody { text: text[..end].to_string(), truncated: true, size, binary: false }
}

/// 敏感请求头判定：认证、Cookie、Token、密码、签名等（历史快照中脱敏，避免明文长期落库）。
pub fn is_sensitive_header(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    const KEYS: &[&str] = &[
        "authorization",
        "cookie",
        "token",
        "secret",
        "password",
        "passwd",
        "api-key",
        "apikey",
        "access-key",
        "signature",
        "x-sign",
    ];
    KEYS.iter().any(|k| lower == *k || lower.contains(k))
}

/// 把敏感请求头的值脱敏：保留 Bearer/Basic/Digest 方案前缀，其余统一为 `***`。
pub fn mask_header_value(name: &str, value: &str) -> String {
    if !is_sensitive_header(name) {
        return value.to_string();
    }
    let trimmed = value.trim();
    if let Some((scheme, _)) = trimmed.split_once(' ') {
        if ["bearer", "basic", "digest"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
            return format!("{scheme} ***");
        }
    }
    "***".to_string()
}

/// 实际发送的请求头 → 历史快照（敏感头脱敏）。
pub fn masked_headers(headers: &[(String, String)]) -> Vec<KV> {
    headers.iter().map(|(k, v)| KV::pair(k, &mask_header_value(k, v))).collect()
}

/// Append cookies from the project cookie store to a built request's Cookie header.
/// An existing (manual) Cookie header is extended with "; header"; an empty value is replaced.
pub fn append_cookie_header(built: &mut BuiltRequest, header: Option<&str>) {
    let Some(header) = header.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    if let Some((_, value)) = built.headers.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case("cookie")) {
        if value.trim().is_empty() {
            *value = header.to_string();
        } else {
            value.push_str("; ");
            value.push_str(header);
        }
    } else {
        built.headers.push(("Cookie".into(), header.to_string()));
    }
}

/// Effective request options after merging per-request overrides with global app settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedRequestOptions {
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub ssl_verify: bool,
}

/// Merge a request's per-request overrides with the global app settings.
pub fn resolve_request_options(settings: &AppSettings, payload: &RequestPayload) -> ResolvedRequestOptions {
    let timeout = payload
        .timeout_ms
        .map(|v| v as i64)
        .unwrap_or(settings.request_timeout_ms)
        .clamp(0, 600_000) as u64;
    ResolvedRequestOptions {
        timeout_ms: timeout,
        follow_redirects: payload.follow_redirects.unwrap_or(settings.follow_redirects),
        ssl_verify: payload.ssl_verify.unwrap_or(settings.ssl_verify),
    }
}

/// Quote one shell argument with bash single quotes (' -> '\'').
fn shell_single_quote(input: &str) -> String {
    format!("'{}'", input.replace('\'', "'\\''"))
}

/// Render an equivalent, executable bash cURL command for a built request.
pub fn curl_from(
    built: &BuiltRequest,
    payload: &RequestPayload,
    vars: &HashMap<String, String>,
    follow_redirects: bool,
    ssl_verify: bool,
) -> PulseResult<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("curl -X {}", shell_single_quote(built.method.as_str())));
    if follow_redirects {
        lines.push("-L".into());
    }
    if !ssl_verify {
        lines.push("-k".into());
    }
    if let Some(d) = built.timeout {
        let secs = (d.as_secs_f64().ceil() as u64).max(1);
        lines.push(format!("--max-time {secs}"));
    }
    if payload.auth.kind == "digest" {
        if let Some(creds) = &built.digest {
            let pair = format!("{}:{}", creds.username, creds.password);
            lines.push(format!("--digest -u {}", shell_single_quote(&pair)));
        }
    }
    for (name, value) in &built.headers {
        if payload.body_type == "formData" && name.eq_ignore_ascii_case("content-type") {
            continue;
        }
        let header = format!("{name}: {value}");
        lines.push(format!("-H {}", shell_single_quote(&header)));
    }
    let mut ignored_unresolved: Vec<String> = Vec::new();
    match payload.body_type.as_str() {
        "json" | "text" | "raw" | "urlencoded" | "graphql" => {
            if let Some(body) = &built.body {
                if !body.is_empty() {
                    let text = String::from_utf8_lossy(body);
                    lines.push(format!("--data-raw {}", shell_single_quote(&text)));
                }
            }
        }
        "binary" => {
            let path_text = substitute(payload.body_file.trim(), vars, &mut ignored_unresolved);
            let path_text = path_text.trim();
            if !path_text.is_empty() {
                lines.push(format!("--data-binary {}", shell_single_quote(&format!("@{path_text}"))));
            }
        }
        "formData" => {
            for field in &payload.body_fields {
                if !field.enabled {
                    continue;
                }
                let key = substitute(field.key.trim(), vars, &mut ignored_unresolved);
                let key = key.trim();
                if key.is_empty() {
                    continue;
                }
                if field.kind == "file" {
                    for raw_path in &field.files {
                        let path_text = substitute(raw_path.trim(), vars, &mut ignored_unresolved);
                        let path_text = path_text.trim();
                        if path_text.is_empty() {
                            continue;
                        }
                        lines.push(format!("-F {}", shell_single_quote(&format!("{key}=@{path_text}"))));
                    }
                } else {
                    let value = substitute(&field.value, vars, &mut ignored_unresolved);
                    lines.push(format!("-F {}", shell_single_quote(&format!("{key}={value}"))));
                }
            }
        }
        _ => {}
    }
    lines.push(shell_single_quote(&built.url));
    Ok(lines.join(" \\\n  "))
}

/// Resolve the raw body language from body_type (legacy json/text) and body_raw_lang.
/// Empty raw language defaults to json; unknown values fall back to plain.
fn resolve_raw_lang(body_type: &str, body_raw_lang: &str) -> &'static str {
    match body_type {
        "json" => return "json",
        "text" => return "plain",
        _ => {}
    }
    match body_raw_lang.trim().to_ascii_lowercase().as_str() {
        "" | "json" => "json",
        "xml" => "xml",
        "html" => "html",
        "javascript" | "js" => "javascript",
        "plain" | "text" => "plain",
        _ => "plain",
    }
}

/// 移除 JSONC 中的注释（`//` 单行与 `/* */` 块注释），保留字符串字面量与换行。
/// 供「设置 → 请求 → 支持带注释的 JSON」开启时在格式化与发送前清理。
pub fn strip_json_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            continue;
        }
        if c == '/' {
            match chars.peek().copied() {
                Some('/') => {
                    chars.next();
                    // 行注释：保留换行符，避免把多行 JSON 压成一行
                    for cc in chars.by_ref() {
                        if cc == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                    continue;
                }
                Some('*') => {
                    chars.next();
                    let mut prev = '\0';
                    for cc in chars.by_ref() {
                        if cc == '\n' {
                            out.push('\n');
                        }
                        if prev == '*' && cc == '/' {
                            break;
                        }
                        prev = cc;
                    }
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

/// 设置开启「兼容带注释的 JSON」时，发送前自动移除 JSON Raw 请求体中的注释（非 JSON 请求体保持原样）。
pub fn apply_json_comment_compat(payload: &mut RequestPayload, enabled: bool) {
    if !enabled || !matches!(payload.body_type.as_str(), "json" | "raw" | "text") {
        return;
    }
    if resolve_raw_lang(&payload.body_type, &payload.body_raw_lang) == "json" {
        payload.body = strip_json_comments(&payload.body);
    }
}

fn raw_content_type(lang: &str) -> &'static str {
    match lang {
        "json" => "application/json",
        "xml" => "application/xml",
        "html" => "text/html; charset=utf-8",
        "javascript" => "application/javascript; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    }
}

/// Escape a value placed inside a multipart Content-Disposition quoted string.
fn sanitize_disposition_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\r' | '\n' => {}
            _ => out.push(c),
        }
    }
    out
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

const DEFAULT_HMAC_TEMPLATE: &str = "{{method}}\n{{path}}\n{{timestamp}}";

/// Compute raw HMAC bytes for `algorithm` ("sha256" | "sha1" | "sha512" | "md5").
pub fn hmac_sign(algorithm: &str, secret: &[u8], message: &[u8]) -> PulseResult<Vec<u8>> {
    use hmac::Mac as _;
    let alg = algorithm.trim().to_ascii_lowercase();
    match alg.as_str() {
        "" | "sha256" => {
            let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret)
                .map_err(|_| PulseError::BadInput("HMAC 密钥无效".into()))?;
            mac.update(message);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        "sha1" => {
            let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(secret)
                .map_err(|_| PulseError::BadInput("HMAC 密钥无效".into()))?;
            mac.update(message);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        "sha512" => {
            let mut mac = hmac::Hmac::<sha2::Sha512>::new_from_slice(secret)
                .map_err(|_| PulseError::BadInput("HMAC 密钥无效".into()))?;
            mac.update(message);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        "md5" => {
            let mut mac = hmac::Hmac::<md5::Md5>::new_from_slice(secret)
                .map_err(|_| PulseError::BadInput("HMAC 密钥无效".into()))?;
            mac.update(message);
            Ok(mac.finalize().into_bytes().to_vec())
        }
        other => Err(PulseError::BadInput(format!("不支持的 HMAC 算法：{other}"))),
    }
}

/// 解析请求 URL：替换 {{变量}}；当存在内部变量 __pulseChannelBase（IP+端口组合通道模式）时，所有相对路径与写死的 http(s) 完整 URL 都统一换到该通道 origin；否则以单个 / 开头的相对路径自动拼接前置变量 baseUrl（去尾斜杠）；
/// 非 / 开头的完整地址（http:// / https:// 等）原样保留，未含 :// 的裸域名补 http://。
pub fn resolve_url_with_vars(raw_url: &str, vars: &HashMap<String, String>) -> PulseResult<(String, Vec<String>)> {
    let mut unresolved: Vec<String> = Vec::new();
    let mut url = substitute(raw_url.trim(), vars, &mut unresolved);
    if url.is_empty() {
        return Err(PulseError::BadInput("请求 URL 不能为空".into()));
    }
    let channel_base = vars.get("__pulseChannelBase").map(String::as_str).unwrap_or("").trim().trim_end_matches('/').to_string();
    if !channel_base.is_empty() {
        if url.starts_with('/') && !url.starts_with("//") {
            url = format!("{channel_base}{url}");
        } else if let Ok(mut u) = url::Url::parse(&url) {
            if u.scheme() == "http" || u.scheme() == "https" {
                if let Ok(base_u) = url::Url::parse(&channel_base) {
                    let _ = u.set_scheme(base_u.scheme());
                    let _ = u.set_host(base_u.host_str());
                    let _ = u.set_port(base_u.port());
                    url = u.to_string();
                }
            } else if !url.contains("://") {
                url = format!("{channel_base}{}", if url.starts_with('/') { url.clone() } else { format!("/{url}") });
            }
        } else {
            url = format!("{channel_base}/{}", url.trim_start_matches('/'));
        }
        return Ok((url, unresolved));
    }
    if url.starts_with('/') && !url.starts_with("//") {
        let raw_base = vars.get("baseUrl").map(String::as_str).unwrap_or("").trim().to_string();
        let base = substitute(&raw_base, vars, &mut unresolved).trim().trim_end_matches('/').to_string();
        if base.is_empty() || base.contains("{{") {
            return Err(PulseError::BadInput(
                "请求 URL 是相对路径（以 / 开头），但当前未解析到前置变量 baseUrl；请在当前环境中配置 baseUrl，或使用完整的 http(s):// 地址".into(),
            ));
        }
        url = format!("{base}{url}");
    } else if !url.contains("://") {
        url = format!("http://{url}");
    }
    Ok((url, unresolved))
}

pub fn build_request(payload: &RequestPayload, vars: &HashMap<String, String>) -> PulseResult<BuiltRequest> {
    let mut unresolved: Vec<String> = Vec::new();
    let mut url_vars = vars.clone();
    if !payload.base_url_override.trim().is_empty() {
        crate::vars::apply_explicit_base_url_override(&payload.base_url_override, &mut url_vars);
    }
    let vars = &url_vars;

    let method = Method::from_bytes(payload.method.trim().to_uppercase().as_bytes())
        .map_err(|_| PulseError::BadInput(format!("不支持的请求方法：{}", payload.method)))?;

    let (mut url, url_unresolved) = resolve_url_with_vars(payload.url.trim(), vars)?;
    unresolved.extend(url_unresolved);
    let mut parsed_url = url::Url::parse(&url).map_err(|e| PulseError::BadInput(format!("URL 无效：{e}")))?;

    let mut headers: Vec<(String, String)> = Vec::new();
    for kv in &payload.headers {
        if !kv.enabled {
            continue;
        }
        let key = substitute(kv.key.trim(), vars, &mut unresolved);
        if key.is_empty() {
            continue;
        }
        let value = substitute(&kv.value, vars, &mut unresolved);
        HeaderName::from_bytes(key.as_bytes())
            .map_err(|_| PulseError::BadInput(format!("请求头名称无效：{key}")))?;
        HeaderValue::from_str(&value)
            .map_err(|_| PulseError::BadInput(format!("请求头 {key} 的值包含非法字符")))?;
        headers.push((key, value));
    }

    let mut digest: Option<DigestCreds> = None;

    match payload.auth.kind.as_str() {
        "bearer" | "oauth2" => {
            if !header_present(&headers, "authorization") {
                let token = substitute(payload.auth.token.trim(), vars, &mut unresolved);
                if !token.is_empty() {
                    headers.push(("Authorization".into(), format!("Bearer {token}")));
                }
            }
        }
        "jwt" => {
            if !header_present(&headers, "authorization") {
                let token = crate::auth::build_jwt(&payload.auth, vars, &mut unresolved)?;
                headers.push(("Authorization".into(), format!("Bearer {token}")));
            }
        }
        "basic" => {
            if !header_present(&headers, "authorization") {
                let user = substitute(&payload.auth.username, vars, &mut unresolved);
                let pass = substitute(&payload.auth.password, vars, &mut unresolved);
                let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
                headers.push(("Authorization".into(), format!("Basic {encoded}")));
            }
        }
        "apiKey" => {
            let key = substitute(payload.auth.api_key.trim(), vars, &mut unresolved);
            if !key.is_empty() {
                let value = substitute(&payload.auth.api_key_value, vars, &mut unresolved);
                if payload.auth.api_key_in.eq_ignore_ascii_case("query") {
                    if !parsed_url.query_pairs().any(|(k, _)| k == key) {
                        parsed_url.query_pairs_mut().append_pair(&key, &value);
                        url = parsed_url.to_string();
                    }
                } else if !header_present(&headers, &key) {
                    // 手动设置的同名请求头优先
                    push_header(&mut headers, &key, &value)?;
                }
            }
        }
        "digest" => {
            // 手动设置 Authorization 时优先；否则待收到 401 质询后再计算
            if !header_present(&headers, "authorization") {
                let username = substitute(&payload.auth.username, vars, &mut unresolved);
                let password = substitute(&payload.auth.password, vars, &mut unresolved);
                digest = Some(DigestCreds { username, password });
            }
        }
        _ => {}
    }

    let mut body: Option<Vec<u8>> = None;
    // Text fed to HMAC's {{body}} context: raw/urlencoded/graphql text; empty for binary/formData.
    let mut body_ctx = String::new();
    match payload.body_type.as_str() {
        "json" | "text" | "raw" => {
            let lang = resolve_raw_lang(&payload.body_type, &payload.body_raw_lang);
            let text = substitute(&payload.body, vars, &mut unresolved);
            if !text.is_empty() {
                if !header_present(&headers, "content-type") {
                    headers.push(("Content-Type".into(), raw_content_type(lang).into()));
                }
                body_ctx = text.clone();
                body = Some(text.into_bytes());
            }
        }
        "urlencoded" => {
            let mut serializer = url::form_urlencoded::Serializer::new(String::new());
            let mut any = false;
            for field in &payload.body_fields {
                if !field.enabled {
                    continue;
                }
                let key = substitute(field.key.trim(), vars, &mut unresolved);
                let key = key.trim();
                if key.is_empty() {
                    continue;
                }
                let value = substitute(&field.value, vars, &mut unresolved);
                serializer.append_pair(key, &value);
                any = true;
            }
            if any {
                let encoded = serializer.finish();
                body_ctx = encoded.clone();
                body = Some(encoded.into_bytes());
                if !header_present(&headers, "content-type") {
                    headers.push(("Content-Type".into(), "application/x-www-form-urlencoded".into()));
                }
            }
        }
        "formData" => {
            let boundary = format!("----PulseBoundary{}", Uuid::new_v4().simple());
            let mut buf: Vec<u8> = Vec::new();
            let mut any = false;
            for field in &payload.body_fields {
                if !field.enabled {
                    continue;
                }
                let key = substitute(field.key.trim(), vars, &mut unresolved);
                let key = key.trim();
                if key.is_empty() {
                    continue;
                }
                if field.kind == "file" {
                    for raw_path in &field.files {
                        let path_text = substitute(raw_path.trim(), vars, &mut unresolved);
                        let path_text = path_text.trim();
                        if path_text.is_empty() {
                            continue;
                        }
                        let bytes = std::fs::read(path_text)
                            .map_err(|e| PulseError::BadInput(format!("读取文件失败：{path_text}（{e}）")))?;
                        let filename = std::path::Path::new(path_text)
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "file".into());
                        let part_head = format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                            sanitize_disposition_value(key),
                            sanitize_disposition_value(&filename),
                            guess_content_type(&filename),
                        );
                        buf.extend_from_slice(part_head.as_bytes());
                        buf.extend_from_slice(&bytes);
                        buf.extend_from_slice(b"\r\n");
                        any = true;
                    }
                } else {
                    let value = substitute(&field.value, vars, &mut unresolved);
                    let part_head = format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n",
                        sanitize_disposition_value(key),
                    );
                    buf.extend_from_slice(part_head.as_bytes());
                    buf.extend_from_slice(value.as_bytes());
                    buf.extend_from_slice(b"\r\n");
                    any = true;
                }
            }
            if any {
                buf.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
                body = Some(buf);
                // The boundary must match the body, so any user-defined Content-Type is replaced.
                headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
                headers.push(("Content-Type".into(), format!("multipart/form-data; boundary={boundary}")));
            }
        }
        "binary" => {
            let path_text = substitute(payload.body_file.trim(), vars, &mut unresolved);
            let path_text = path_text.trim();
            if path_text.is_empty() {
                return Err(PulseError::BadInput("二进制 Body 未选择文件".into()));
            }
            let bytes = std::fs::read(path_text)
                .map_err(|e| PulseError::BadInput(format!("读取文件失败：{path_text}（{e}）")))?;
            body = Some(bytes);
            if !header_present(&headers, "content-type") {
                headers.push(("Content-Type".into(), guess_content_type(path_text).into()));
            }
        }
        "graphql" => {
            let query = substitute(&payload.body, vars, &mut unresolved);
            let vars_text = substitute(&payload.graphql_variables, vars, &mut unresolved);
            let mut obj = serde_json::Map::new();
            obj.insert("query".into(), serde_json::Value::String(query));
            if !vars_text.trim().is_empty() {
                let parsed: serde_json::Value = serde_json::from_str(vars_text.trim())
                    .map_err(|e| PulseError::BadInput(format!("GraphQL 变量不是合法 JSON：{e}")))?;
                if !parsed.is_null() {
                    obj.insert("variables".into(), parsed);
                }
            }
            let json_text = serde_json::to_string(&serde_json::Value::Object(obj))
                .map_err(|e| PulseError::Other(e.to_string()))?;
            body_ctx = json_text.clone();
            body = Some(json_text.into_bytes());
            if !header_present(&headers, "content-type") {
                headers.push(("Content-Type".into(), "application/json".into()));
            }
        }
        _ => {}
    }

    // HMAC 依赖最终 URL 与已替换变量的 body，所以放在 body 组装之后
    if payload.auth.kind == "hmac" {
        let secret = substitute(&payload.auth.hmac_secret, vars, &mut unresolved);
        if secret.trim().is_empty() {
            return Err(PulseError::BadInput("HMAC 密钥不能为空".into()));
        }
        let now = chrono::Utc::now();
        let path = match parsed_url.path() {
            "" => "/".to_string(),
            p => p.to_string(),
        };
        let host = match parsed_url.host_str() {
            Some(h) => match parsed_url.port() {
                Some(p) => format!("{h}:{p}"),
                None => h.to_string(),
            },
            None => String::new(),
        };
        let mut ctx = vars.clone();
        ctx.insert("method".into(), method.as_str().to_string());
        ctx.insert("url".into(), url.clone());
        ctx.insert("path".into(), path);
        ctx.insert("query".into(), parsed_url.query().unwrap_or("").to_string());
        ctx.insert("host".into(), host);
        ctx.insert("body".into(), body_ctx);
        ctx.insert("timestamp".into(), now.timestamp().to_string());
        ctx.insert("timestampMs".into(), now.timestamp_millis().to_string());
        ctx.insert("date".into(), now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));

        let raw_template = payload.auth.hmac_template.trim();
        let template = if raw_template.is_empty() {
            DEFAULT_HMAC_TEMPLATE
        } else {
            payload.auth.hmac_template.as_str()
        };
        let message = substitute(template, &ctx, &mut unresolved);

        let algorithm = payload.auth.hmac_algorithm.trim().to_ascii_lowercase();
        let signature_bytes = hmac_sign(&algorithm, secret.as_bytes(), message.as_bytes())?;
        let signature = if payload.auth.hmac_encoding.trim().eq_ignore_ascii_case("base64") {
            base64::engine::general_purpose::STANDARD.encode(&signature_bytes)
        } else {
            hex_lower(&signature_bytes)
        };

        let header_name = substitute(payload.auth.hmac_header.trim(), vars, &mut unresolved);
        if !header_name.is_empty() && !header_present(&headers, &header_name) {
            let alg_label = match algorithm.as_str() {
                "sha1" => "HMAC-SHA1",
                "sha512" => "HMAC-SHA512",
                "md5" => "HMAC-MD5",
                _ => "HMAC-SHA256",
            };
            let header_value = substitute(&payload.auth.hmac_header_value, vars, &mut unresolved)
                .replace("{signature}", &signature)
                .replace("{timestamp}", &now.timestamp().to_string())
                .replace("{algorithm}", alg_label);
            push_header(&mut headers, &header_name, &header_value)?;
        }
    }

    let timeout = match payload.timeout_ms {
        Some(0) => None,
        Some(ms) => Some(Duration::from_millis(ms.clamp(100, 600_000))),
        None => Some(Duration::from_secs(30)),
    };
    Ok(BuiltRequest { method, url, headers, body, timeout, unresolved, digest })
}

pub struct RawResponse {
    pub status: u16,
    pub status_text: String,
    pub version: String,
    pub headers: Vec<KV>,
    pub content_type: String,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub bytes: Vec<u8>,
    pub final_url: String,
}

fn version_label(v: Version) -> &'static str {
    match v {
        Version::HTTP_09 => "HTTP/0.9",
        Version::HTTP_10 => "HTTP/1.0",
        Version::HTTP_11 => "HTTP/1.1",
        Version::HTTP_2 => "HTTP/2",
        Version::HTTP_3 => "HTTP/3",
        _ => "HTTP",
    }
}

async fn send_once(client: &Client, built: &BuiltRequest, authorization: Option<&str>) -> PulseResult<RawResponse> {
    let mut req = client.request(built.method.clone(), &built.url);
    if let Some(d) = built.timeout {
        req = req.timeout(d);
    }
    for (k, v) in &built.headers {
        if authorization.is_some() && k.eq_ignore_ascii_case("authorization") {
            continue;
        }
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(auth) = authorization {
        req = req.header("Authorization", auth);
    }
    if let Some(body) = &built.body {
        req = req.body(body.clone());
    }

    let start = Instant::now();
    let resp = req.send().await?;
    let ttfb_ms = start.elapsed().as_secs_f64() * 1000.0;

    let status = resp.status();
    let version = version_label(resp.version()).to_string();
    let final_url = resp.url().to_string();
    let mut headers = Vec::new();
    let mut content_type = String::new();
    for (name, value) in resp.headers() {
        let v = String::from_utf8_lossy(value.as_bytes()).into_owned();
        if name.as_str().eq_ignore_ascii_case("content-type") {
            content_type = v.clone();
        }
        headers.push(KV { key: name.as_str().to_string(), value: v, description: String::new(), enabled: true, secret: false });
    }

    let bytes = resp.bytes().await?.to_vec();
    let total_ms = start.elapsed().as_secs_f64() * 1000.0;

    Ok(RawResponse {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or_default().to_string(),
        version,
        headers,
        content_type,
        ttfb_ms,
        total_ms,
        bytes,
        final_url,
    })
}

/// Send the request. For digest auth a single retry is made when the first response is 401 with a
/// `WWW-Authenticate: Digest ...` challenge.
pub async fn execute(client: &Client, built: &BuiltRequest) -> PulseResult<RawResponse> {
    let first = send_once(client, built, None).await?;
    if first.status == 401 {
        if let Some(creds) = &built.digest {
            let challenge = first.headers.iter().find_map(|h| {
                let is_digest = h.value.get(..7).map(|p| p.eq_ignore_ascii_case("digest ")).unwrap_or(false);
                if h.key.eq_ignore_ascii_case("www-authenticate") && is_digest {
                    Some(h.value.as_str())
                } else {
                    None
                }
            });
            if let Some(challenge) = challenge {
                let digest_uri = digest_uri_from_url(&built.url);
                if let Ok(authz) = digest_authorization(challenge, &creds.username, &creds.password, built.method.as_str(), &digest_uri) {
                    return send_once(client, built, Some(&authz)).await;
                }
            }
        }
    }
    Ok(first)
}

fn digest_uri_from_url(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(u) => {
            let mut path = u.path().to_string();
            if path.is_empty() {
                path.push('/');
            }
            if let Some(q) = u.query() {
                path.push('?');
                path.push_str(q);
            }
            path
        }
        Err(_) => "/".to_string(),
    }
}

fn digest_hex(use_sha256: bool, input: &str) -> String {
    use sha2::Digest as _;
    if use_sha256 {
        hex_lower(&sha2::Sha256::digest(input.as_bytes()))
    } else {
        hex_lower(&md5::Md5::digest(input.as_bytes()))
    }
}

fn escape_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Parse a `WWW-Authenticate: Digest ...` challenge into lowercase keys (quoted and token values).
fn parse_digest_challenge(header: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut s = header.trim();
    if s.get(..7).map(|p| p.eq_ignore_ascii_case("digest ")).unwrap_or(false) {
        s = &s[7..];
    }
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        while i < n && (chars[i] == ',' || chars[i].is_whitespace()) {
            i += 1;
        }
        if i >= n {
            break;
        }
        let key_start = i;
        while i < n && chars[i] != '=' && chars[i] != ',' {
            i += 1;
        }
        let key: String = chars[key_start..i].iter().collect::<String>().trim().to_ascii_lowercase();
        if i >= n || chars[i] == ',' {
            continue;
        }
        i += 1; // skip '='
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        let value: String;
        if i < n && chars[i] == '"' {
            i += 1;
            let mut v = String::new();
            while i < n {
                let c = chars[i];
                if c == '\\' && i + 1 < n {
                    v.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if c == '"' {
                    i += 1;
                    break;
                }
                v.push(c);
                i += 1;
            }
            value = v;
        } else {
            let val_start = i;
            while i < n && chars[i] != ',' {
                i += 1;
            }
            value = chars[val_start..i].iter().collect::<String>().trim().to_string();
        }
        if !key.is_empty() {
            out.insert(key, value);
        }
    }
    out
}

/// Compute the full `Authorization: Digest ...` header value with explicit `cnonce` / `nc` (testable).
pub(crate) fn digest_authorization_with(
    challenge: &str,
    username: &str,
    password: &str,
    method: &str,
    uri: &str,
    cnonce: &str,
    nc: &str,
) -> Result<String, String> {
    let params = parse_digest_challenge(challenge);
    let realm = params.get("realm").cloned().ok_or_else(|| "Digest 质询缺少 realm".to_string())?;
    let nonce = params.get("nonce").cloned().ok_or_else(|| "Digest 质询缺少 nonce".to_string())?;
    let raw_alg = params
        .get("algorithm")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("MD5");
    let (use_sha256, is_sess, algorithm) = match raw_alg.to_ascii_lowercase().as_str() {
        "md5" => (false, false, "MD5"),
        "md5-sess" => (false, true, "MD5-sess"),
        "sha-256" => (true, false, "SHA-256"),
        "sha-256-sess" => (true, true, "SHA-256-sess"),
        other => return Err(format!("不支持的 Digest 算法：{other}")),
    };
    let use_qop = match params.get("qop").map(|q| q.trim()).filter(|q| !q.is_empty()) {
        Some(qop) => {
            if !qop.split(',').any(|item| item.trim().eq_ignore_ascii_case("auth")) {
                return Err(format!("Digest 质询不支持 qop=auth（qop={qop}）"));
            }
            true
        }
        None => false,
    };
    let h = |input: &str| digest_hex(use_sha256, input);
    let mut ha1 = h(&format!("{username}:{realm}:{password}"));
    if is_sess {
        ha1 = h(&format!("{ha1}:{nonce}:{cnonce}"));
    }
    let ha2 = h(&format!("{}:{uri}", method.trim().to_ascii_uppercase()));
    let response = if use_qop {
        h(&format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}"))
    } else {
        h(&format!("{ha1}:{nonce}:{ha2}"))
    };
    let mut out = format!(
        r#"Digest username="{}", realm="{}", nonce="{}", uri="{}", response="{}", algorithm={}"#,
        escape_quoted(username),
        escape_quoted(&realm),
        escape_quoted(&nonce),
        escape_quoted(uri),
        response,
        algorithm
    );
    if use_qop {
        out.push_str(&format!(r#", qop=auth, nc={nc}, cnonce="{}""#, escape_quoted(cnonce)));
    }
    if let Some(opaque) = params.get("opaque") {
        out.push_str(&format!(r#", opaque="{}""#, escape_quoted(opaque)));
    }
    Ok(out)
}

/// Compute the `Authorization` header value for a digest challenge with a fresh random cnonce.
pub(crate) fn digest_authorization(
    challenge: &str,
    username: &str,
    password: &str,
    method: &str,
    uri: &str,
) -> Result<String, String> {
    let cnonce = Uuid::new_v4().simple().to_string();
    digest_authorization_with(challenge, username, password, method, uri, &cnonce, "00000001")
}

pub fn classify_text(content_type: &str, bytes: &[u8]) -> bool {
    let ct = content_type.to_ascii_lowercase();
    if ct.is_empty() {
        let probe = &bytes[..bytes.len().min(65_536)];
        return std::str::from_utf8(probe).is_ok();
    }
    if ct.starts_with("text/")
        || ct.contains("json")
        || ct.contains("xml")
        || ct.contains("javascript")
        || ct.contains("ecmascript")
        || ct.contains("x-www-form-urlencoded")
        || ct.contains("graphql")
        || ct.contains("yaml")
    {
        return true;
    }
    let probe = &bytes[..bytes.len().min(65_536)];
    std::str::from_utf8(probe).is_ok() && !ct.starts_with("image/") && !ct.starts_with("audio/") && !ct.starts_with("video/") && !ct.contains("octet-stream") && !ct.contains("pdf") && !ct.contains("zip")
}

pub fn preview_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn hex_dump(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4);
    for (i, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", i * 16));
        for b in chunk {
            out.push_str(&format!("{b:02x} "));
        }
        for _ in chunk.len()..16 {
            out.push_str("   ");
        }
        out.push(' ');
        for b in chunk {
            let c = if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' };
            out.push(c);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex as StdMutex};

    use crate::models::{AuthConfig, BodyField, KV, RequestPayload};

    fn spawn_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = r#"{"ok":true,"echo":"hello"}"#;
                let status = if req.starts_with("POST") { "201 Created" } else { "200 OK" };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nX-Test: pulse\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    fn sample_payload(url: String) -> RequestPayload {
        RequestPayload {
            base_url_override: String::new(),
            request_id: String::new(),
            project_id: None,
            interface_id: None,
            name: "test".into(),
            method: "POST".into(),
            url,
            headers: vec![KV::pair("X-Custom", "{{uid}}")],
            auth: AuthConfig { kind: "bearer".into(), token: "{{uid}}".into(), ..Default::default() },
            body_type: "json".into(),
            body: r#"{"id": {{uid}}}"#.into(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            env_id: None,
            timeout_ms: Some(5000),
            follow_redirects: None,
            ssl_verify: None,
            save_history: None,
            temp_vars: vec![],
        }
    }

    #[tokio::test]
    async fn sends_request_with_env_substitution_and_headers() {
        let base = spawn_server();
        let mut vars = HashMap::new();
        vars.insert("baseUrl".to_string(), base.clone());
        vars.insert("uid".to_string(), "42".to_string());

        let payload = sample_payload("{{baseUrl}}/ping?x=1".into());
        let built = build_request(&payload, &vars).unwrap();
        assert!(built.unresolved.is_empty());
        assert_eq!(built.url, format!("{base}/ping?x=1"));
        assert!(built.headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer 42"));
        assert!(built.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v == "application/json"));
        assert_eq!(built.body.as_deref(), Some(&b"{\"id\": 42}"[..]));

        let client = create_client().unwrap();
        let raw = execute(&client, &built).await.unwrap();
        assert_eq!(raw.status, 201);
        assert_eq!(raw.status_text, "Created");
        assert_eq!(raw.content_type, "application/json");
        assert!(raw.headers.iter().any(|h| h.key.eq_ignore_ascii_case("x-test") && h.value == "pulse"));
        assert!(String::from_utf8_lossy(&raw.bytes).contains("\"ok\":true"));
        assert!(raw.total_ms + 0.001 >= raw.ttfb_ms);
    }

    #[test]
    fn substitute_reports_unresolved_and_expands_builtins() {
        let vars = HashMap::new();
        let mut unresolved = Vec::new();
        let out = substitute("{{missing}} {{ $uuid }} {{$timestamp}} {{missing}}", &vars, &mut unresolved);
        assert!(out.contains("{{missing}}"));
        assert_eq!(unresolved, vec!["missing".to_string()]);
        assert!(!out.contains("$uuid"));
        assert!(!out.contains("$timestamp"));
    }

    #[test]
    fn capture_request_body_handles_text_truncate_and_binary() {
        assert_eq!(capture_request_body(None), CapturedBody::default());
        assert_eq!(capture_request_body(Some(b"")), CapturedBody::default());
        let short = capture_request_body(Some(br#"{"id":"u-1"}"#));
        assert_eq!(short.text, r#"{"id":"u-1"}"#);
        assert!(!short.truncated);
        assert!(!short.binary);
        assert_eq!(short.size, 12);

        // 超过 64 KB：按字符边界截断（多字节 UTF-8 不产生乱码），并保留原始大小
        let big = "汉".repeat(REQUEST_BODY_CAPTURE_LIMIT / 3 + 1); // 每个字 3 字节，约 64 KB + 2 字节
        let captured = capture_request_body(Some(big.as_bytes()));
        assert!(captured.truncated);
        assert!(!captured.binary);
        assert_eq!(captured.size, big.len());
        assert!(captured.text.len() <= REQUEST_BODY_CAPTURE_LIMIT);
        assert!(captured.text.len() >= REQUEST_BODY_CAPTURE_LIMIT - 3);
        assert!(std::str::from_utf8(captured.text.as_bytes()).is_ok());

        // 非 UTF-8 字节或含 NUL 视为二进制：不回传内容，只记大小
        let bin = capture_request_body(Some(&[0xff, 0xfe, 0x00, 0x01]));
        assert!(bin.binary);
        assert_eq!(bin.text, "");
        assert_eq!(bin.size, 4);
        let nul = capture_request_body(Some(b"abc\0def"));
        assert!(nul.binary);
        assert_eq!(nul.text, "");
    }

    #[test]
    fn sensitive_headers_are_masked_in_snapshots() {
        for name in ["Authorization", "Proxy-Authorization", "Cookie", "X-Auth-Token", "X-API-Key", "x-signature", "X-Client-Secret", "Password", "ACCESS-TOKEN"] {
            assert!(is_sensitive_header(name), "{name} should be masked");
        }
        for name in ["Content-Type", "Accept", "X-Request-Id", "User-Agent", "X-Tenant-Id"] {
            assert!(!is_sensitive_header(name), "{name} should stay plain");
        }
        assert_eq!(mask_header_value("Authorization", "Bearer abc.def.ghi"), "Bearer ***");
        assert_eq!(mask_header_value("authorization", "basic dXNlcjpwYXNz"), "basic ***");
        assert_eq!(mask_header_value("Cookie", "sid=abc; token=xyz"), "***");
        assert_eq!(mask_header_value("X-API-Key", "secret-key"), "***");
        assert_eq!(mask_header_value("Content-Type", "application/json"), "application/json");

        let headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Authorization".to_string(), "Bearer tk-123".to_string()),
            ("Cookie".to_string(), "sid=abc".to_string()),
        ];
        let masked = masked_headers(&headers);
        assert_eq!(masked.len(), 3);
        assert_eq!(masked[0].value, "application/json");
        assert_eq!(masked[1].value, "Bearer ***");
        assert_eq!(masked[2].value, "***");
    }

    #[test]
    fn build_request_rejects_empty_or_invalid_url() {
        let mut payload = sample_payload(String::new());
        assert!(build_request(&payload, &HashMap::new()).is_err());
        payload.url = "not a url".into();
        assert!(build_request(&payload, &HashMap::new()).is_err());
        payload.url = "example.com/path".into();
        let built = build_request(&payload, &HashMap::new()).unwrap();
        assert_eq!(built.url, "http://example.com/path");
        assert_eq!(built.unresolved, vec!["uid".to_string(), "baseUrl".to_string()].into_iter().filter(|x| x != "baseUrl").collect::<Vec<_>>());
    }

    #[test]
    fn classify_text_and_hex_dump() {
        assert!(classify_text("application/json; charset=utf-8", b"{}"));
        assert!(!classify_text("application/octet-stream", &[0xff, 0x00, 0x01]));
        let dump = hex_dump(&[0x41, 0x00, 0xff]);
        assert!(dump.contains("41 00 ff"));
        assert!(dump.contains("A.."));
    }

    fn auth_payload(url: &str, auth: AuthConfig) -> RequestPayload {
        RequestPayload {
            base_url_override: String::new(),
            request_id: String::new(),
            project_id: None,
            interface_id: None,
            name: "auth-test".into(),
            method: "GET".into(),
            url: url.into(),
            headers: vec![],
            auth,
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            env_id: None,
            timeout_ms: Some(5000),
            follow_redirects: None,
            ssl_verify: None,
            save_history: None,
            temp_vars: vec![],
        }
    }

    #[test]
    fn api_key_header_and_query_injection() {
        // header 模式
        let payload = auth_payload(
            "http://example.com/api",
            AuthConfig {
                kind: "apiKey".into(),
                api_key: "X-API-Key".into(),
                api_key_value: "v".into(),
                api_key_in: "header".into(),
                ..Default::default()
            },
        );
        let built = build_request(&payload, &HashMap::new()).unwrap();
        assert!(built.headers.iter().any(|(k, v)| k == "X-API-Key" && v == "v"));
        assert!(built.unresolved.is_empty());

        // 手动设置的同名请求头优先（大小写不敏感），不重复添加
        let mut payload_manual = payload.clone();
        payload_manual.headers = vec![KV::pair("x-api-key", "manual")];
        let built_manual = build_request(&payload_manual, &HashMap::new()).unwrap();
        let hits: Vec<&(String, String)> = built_manual
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("x-api-key"))
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].1, "manual");

        // query 模式：追加参数
        let payload_query = auth_payload(
            "http://example.com/api?x=1",
            AuthConfig {
                kind: "apiKey".into(),
                api_key: "api_key".into(),
                api_key_value: "v".into(),
                api_key_in: "query".into(),
                ..Default::default()
            },
        );
        let built_query = build_request(&payload_query, &HashMap::new()).unwrap();
        assert_eq!(built_query.url, "http://example.com/api?x=1&api_key=v");
        assert!(!built_query.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("api_key")));

        // 已有同名查询参数时不重复
        let payload_dup = auth_payload("http://example.com/api?api_key=old", payload_query.auth.clone());
        let built_dup = build_request(&payload_dup, &HashMap::new()).unwrap();
        assert_eq!(built_dup.url, "http://example.com/api?api_key=old");

        // apiKey 为空则跳过
        let payload_empty = auth_payload(
            "http://example.com/api",
            AuthConfig { kind: "apiKey".into(), api_key: "  ".into(), api_key_value: "v".into(), ..Default::default() },
        );
        let built_empty = build_request(&payload_empty, &HashMap::new()).unwrap();
        assert!(!built_empty.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("x-api-key")));
        assert!(built_empty.unresolved.is_empty());
    }

    #[test]
    fn auth_fields_substitute_variables_and_report_unresolved() {
        // apiKey value 中缺失变量进入 unresolved
        let payload = auth_payload(
            "http://example.com/api",
            AuthConfig {
                kind: "apiKey".into(),
                api_key: "X-API-Key".into(),
                api_key_value: "{{missing}}".into(),
                api_key_in: "header".into(),
                ..Default::default()
            },
        );
        let built = build_request(&payload, &HashMap::new()).unwrap();
        assert_eq!(built.unresolved, vec!["missing".to_string()]);
        assert!(built.headers.iter().any(|(k, v)| k == "X-API-Key" && v == "{{missing}}"));

        // digest 用户名/密码替换；不添加 Authorization，凭据交给 execute 处理
        let mut vars = HashMap::new();
        vars.insert("user".to_string(), "alice".to_string());
        vars.insert("pass".to_string(), "s3cret".to_string());
        let payload = auth_payload(
            "http://example.com/secret",
            AuthConfig {
                kind: "digest".into(),
                username: "{{user}}".into(),
                password: "{{pass}}".into(),
                ..Default::default()
            },
        );
        let built = build_request(&payload, &vars).unwrap();
        assert!(built.unresolved.is_empty());
        assert!(!built.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        let creds = built.digest.expect("digest creds");
        assert_eq!(creds.username, "alice");
        assert_eq!(creds.password, "s3cret");

        // 手动 Authorization 优先 → 不做 Digest 挑战
        let mut payload_manual = payload.clone();
        payload_manual.headers = vec![KV::pair("Authorization", "Bearer manual")];
        let built_manual = build_request(&payload_manual, &vars).unwrap();
        assert!(built_manual.digest.is_none());
    }

    #[test]
    fn hmac_rfc_vectors_and_unknown_algorithm() {
        let jefe_msg = b"what do ya want for nothing?";
        assert_eq!(
            hex_lower(&hmac_sign("sha256", b"Jefe", jefe_msg).unwrap()),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex_lower(&hmac_sign("sha1", b"Jefe", jefe_msg).unwrap()),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
        assert_eq!(
            hex_lower(&hmac_sign("sha512", b"Jefe", jefe_msg).unwrap()),
            "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
        );
        assert_eq!(hex_lower(&hmac_sign("md5", b"Jefe", jefe_msg).unwrap()), "750c783e6ab0b503eaa86e310a5db738");
        assert!(hmac_sign("sha3", b"k", b"m").is_err());
    }

    #[test]
    fn hmac_build_request_renders_template_headers_and_unresolved() {
        let mut vars = HashMap::new();
        vars.insert("secret".to_string(), "s3cr3t".to_string());
        vars.insert("n".to_string(), "7".to_string());
        let mut payload = auth_payload(
            "https://api.example.com/v1/items?page=2",
            AuthConfig {
                kind: "hmac".into(),
                hmac_algorithm: "sha256".into(),
                hmac_secret: "{{secret}}".into(),
                hmac_template: "{{method}}\n{{path}}\n{{body}}\n{{missing}}".into(),
                hmac_header: "Authorization".into(),
                hmac_header_value: "HMAC-SHA256 {signature}".into(),
                hmac_encoding: "hex".into(),
                ..Default::default()
            },
        );
        payload.method = "POST".into();
        payload.body_type = "json".into();
        payload.body = r#"{"a":{{n}}}"#.into();
        let built = build_request(&payload, &vars).unwrap();
        let message = "POST\n/v1/items\n{\"a\":7}\n{{missing}}";
        let expected = hex_lower(&hmac_sign("sha256", b"s3cr3t", message.as_bytes()).unwrap());
        assert_eq!(expected.len(), 64);
        let header = built.headers.iter().find(|(k, _)| k == "Authorization").expect("Authorization header");
        assert_eq!(header.1, format!("HMAC-SHA256 {expected}"));
        assert!(header.1.starts_with("HMAC-SHA256 "));
        assert_eq!(header.1["HMAC-SHA256 ".len()..].len(), 64);
        assert_eq!(built.unresolved, vec!["missing".to_string()]);

        // 上下文变量 host / url / query 可确定性验证
        let mut p2 = payload.clone();
        p2.auth.hmac_template = "{{host}}|{{url}}|{{query}}".into();
        let built2 = build_request(&p2, &vars).unwrap();
        let expected2 = hex_lower(
            &hmac_sign("sha256", b"s3cr3t", b"api.example.com|https://api.example.com/v1/items?page=2|page=2").unwrap(),
        );
        let header2 = built2.headers.iter().find(|(k, _)| k == "Authorization").expect("Authorization header");
        assert_eq!(header2.1, format!("HMAC-SHA256 {expected2}"));
        assert!(built2.unresolved.is_empty());

        // 空模板回退到默认模板（{{method}} / {{path}} / {{timestamp}}），不应产生 unresolved
        let mut p3 = payload.clone();
        p3.auth.hmac_template = "   ".into();
        p3.auth.hmac_header_value = "HMAC-SHA256 {signature}".into();
        let built3 = build_request(&p3, &vars).unwrap();
        assert!(built3.unresolved.is_empty());
        let header3 = built3.headers.iter().find(|(k, _)| k == "Authorization").expect("Authorization header");
        assert!(header3.1.starts_with("HMAC-SHA256 "));
        assert_eq!(header3.1["HMAC-SHA256 ".len()..].len(), 64);

        // headerValue 模板支持 {algorithm} / {timestamp}
        let mut p4 = payload.clone();
        p4.auth.hmac_algorithm = "sha1".into();
        p4.auth.hmac_header = "X-Signature".into();
        p4.auth.hmac_header_value = "{algorithm} {signature} {timestamp}".into();
        let built4 = build_request(&p4, &vars).unwrap();
        let header4 = built4.headers.iter().find(|(k, _)| k == "X-Signature").expect("X-Signature header");
        assert!(header4.1.starts_with("HMAC-SHA1 "));
        let rest = &header4.1["HMAC-SHA1 ".len()..];
        let (sig, ts) = rest.split_once(' ').unwrap();
        assert_eq!(sig.len(), 40);
        assert!(ts.chars().all(|c| c.is_ascii_digit()));

        // 手动设置的同名头优先
        let mut p5 = payload.clone();
        p5.headers = vec![KV::pair("Authorization", "manual")];
        let built5 = build_request(&p5, &vars).unwrap();
        let auth_headers: Vec<&(String, String)> = built5.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("authorization")).collect();
        assert_eq!(auth_headers.len(), 1);
        assert_eq!(auth_headers[0].1, "manual");

        // 密钥为空 → 中文错误
        let mut p6 = payload.clone();
        p6.auth.hmac_secret = "  ".into();
        let err = build_request(&p6, &vars).err().unwrap();
        assert!(err.to_string().contains("HMAC 密钥不能为空"));

        // 密钥/模板中的缺失变量进 unresolved
        let mut p7 = payload.clone();
        p7.auth.hmac_secret = "{{nokey}}".into();
        p7.auth.hmac_template = "{{method}} {{alsomissing}}".into();
        let built7 = build_request(&p7, &vars).unwrap();
        assert!(built7.unresolved.contains(&"nokey".to_string()));
        assert!(built7.unresolved.contains(&"alsomissing".to_string()));
    }

    #[test]
    fn digest_rfc2617_and_rfc2069_vectors() {
        let challenge = r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41", algorithm=MD5"#;
        let authz =
            digest_authorization_with(challenge, "Mufasa", "Circle Of Life", "GET", "/dir/index.html", "0a4f113b", "00000001")
                .unwrap();
        assert!(
            authz.starts_with(
                r#"Digest username="Mufasa", realm="testrealm@host.com", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", uri="/dir/index.html", response="6629fae49393a05397450978507c4ef1", algorithm=MD5"#
            ),
            "{authz}"
        );
        assert!(authz.contains("qop=auth, nc=00000001, cnonce="));
        assert!(authz.contains("0a4f113b"));
        assert!(authz.contains(r#"opaque="5ccc069c403ebaf9f0171e9517f40e41""#));
        assert_eq!(parse_digest_challenge(challenge).get("qop").map(String::as_str), Some("auth,auth-int"));

        // RFC 2069（无 qop）：response = H(HA1:nonce:HA2)，不带 qop/nc/cnonce
        let no_qop = r#"Digest realm="testrealm@host.com", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093""#;
        use md5::Digest as _;
        let h = |s: &str| hex_lower(&md5::Md5::digest(s.as_bytes()));
        let ha1 = h("Mufasa:testrealm@host.com:Circle Of Life");
        let ha2 = h("GET:/dir/index.html");
        let expected = h(&format!("{ha1}:dcd98b7102dd2f0e8b11d0f600bfb0c093:{ha2}"));
        let authz2069 =
            digest_authorization_with(no_qop, "Mufasa", "Circle Of Life", "GET", "/dir/index.html", "deadbeef", "00000001")
                .unwrap();
        assert!(authz2069.contains(&format!("response=\"{expected}\"")), "{authz2069}");
        assert!(!authz2069.contains("qop="));
        assert!(!authz2069.contains("cnonce="));
        assert!(authz2069.ends_with("algorithm=MD5"));

        // MD5-sess：HA1 = H(H(user:realm:pass):nonce:cnonce)
        let sess_challenge = r#"Digest realm="r", nonce="n", algorithm=MD5-sess, qop="auth""#;
        let sess = digest_authorization_with(sess_challenge, "u", "p", "GET", "/", "cnonce1", "00000001").unwrap();
        let sess_ha1 = h(&format!("{}:n:cnonce1", h("u:r:p")));
        let sess_ha2 = h("GET:/");
        let sess_resp = h(&format!("{sess_ha1}:n:00000001:cnonce1:auth:{sess_ha2}"));
        assert!(sess.contains(&format!("response=\"{sess_resp}\"")), "{sess}");
        assert!(sess.contains("algorithm=MD5-sess"));

        // 不支持的算法 / 不支持的 qop → 报错（execute 不重试）
        assert!(digest_authorization_with(r#"Digest realm="r", nonce="n", algorithm=SHA-512-256"#, "u", "p", "GET", "/", "c", "00000001").is_err());
        assert!(digest_authorization_with(r#"Digest realm="r", nonce="n", qop="auth-int""#, "u", "p", "GET", "/", "c", "00000001").is_err());
    }

    #[tokio::test]
    async fn digest_execute_retries_once_with_sha256_authorization() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let req_log = requests.clone();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let has_auth = req.to_ascii_lowercase().contains("authorization:");
                req_log.lock().unwrap().push(req);
                let resp = if has_auth {
                    let body = r#"{"ok":true}"#;
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                } else {
                    [
                        "HTTP/1.1 401 Unauthorized",
                        r#"WWW-Authenticate: Digest realm="pulse", nonce="abc123", qop="auth", algorithm=SHA-256, opaque="op9""#,
                        "Content-Length: 0",
                        "Connection: close",
                        "",
                        "",
                    ]
                    .join("\r\n")
                };
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let payload = auth_payload(
            &format!("http://{addr}/secret?x=1"),
            AuthConfig {
                kind: "digest".into(),
                username: "alice".into(),
                password: "s3cret".into(),
                ..Default::default()
            },
        );
        let built = build_request(&payload, &HashMap::new()).unwrap();
        let client = create_client().unwrap();
        let raw = execute(&client, &built).await.unwrap();
        handle.join().unwrap();

        assert_eq!(raw.status, 200);
        assert_eq!(raw.status_text, "OK");
        assert_eq!(String::from_utf8_lossy(&raw.bytes), r#"{"ok":true}"#);

        let log = requests.lock().unwrap();
        assert_eq!(log.len(), 2);
        assert!(!log[0].to_ascii_lowercase().contains("authorization:"));
        let auth_line = log[1]
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
            .expect("digest Authorization header");
        let auth_value = auth_line.split_once(':').unwrap().1.trim().to_string();
        assert!(auth_value.starts_with("Digest "), "{auth_value}");
        assert!(auth_value.contains(r#"realm="pulse""#));
        assert!(auth_value.contains(r#"nonce="abc123""#));
        assert!(auth_value.contains(r#"uri="/secret?x=1""#));
        assert!(auth_value.contains("algorithm=SHA-256"));
        assert!(auth_value.contains("qop=auth"));
        assert!(auth_value.contains("nc=00000001"));
        assert!(auth_value.contains(r#"opaque="op9""#));

        let marker = "cnonce=\"";
        let start = auth_value.find(marker).expect("cnonce") + marker.len();
        let rest = &auth_value[start..];
        let cnonce = &rest[..rest.find('"').unwrap()];
        assert_eq!(cnonce.len(), 32);

        use sha2::Digest as _;
        let h = |s: &str| hex_lower(&sha2::Sha256::digest(s.as_bytes()));
        let ha1 = h("alice:pulse:s3cret");
        let ha2 = h("GET:/secret?x=1");
        let expected = h(&format!("{ha1}:abc123:00000001:{cnonce}:auth:{ha2}"));
        assert!(auth_value.contains(&format!("response=\"{expected}\"")), "{auth_value}");
    }

    #[tokio::test]
    async fn digest_execute_does_not_retry_more_than_once_or_on_bad_challenge() {
        // 一直 401：只重试一次
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let counter = Arc::new(AtomicUsize::new(0));
        let c = counter.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                let mut buf = [0u8; 8192];
                let _ = stream.read(&mut buf);
                c.fetch_add(1, Ordering::SeqCst);
                let resp = [
                    "HTTP/1.1 401 Unauthorized",
                    r#"WWW-Authenticate: Digest realm="pulse", nonce="abc123", qop="auth", algorithm=SHA-256"#,
                    "Content-Length: 0",
                    "Connection: close",
                    "",
                    "",
                ]
                .join("\r\n");
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        let client = create_client().unwrap();
        let payload = auth_payload(
            &format!("http://{addr}/secret"),
            AuthConfig { kind: "digest".into(), username: "alice".into(), password: "s3cret".into(), ..Default::default() },
        );
        let built = build_request(&payload, &HashMap::new()).unwrap();
        let raw = execute(&client, &built).await.unwrap();
        assert_eq!(raw.status, 401);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(counter.load(Ordering::SeqCst), 2);

        // 不支持的算法：不重试，直接返回原 401
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let counter2 = Arc::new(AtomicUsize::new(0));
        let c2 = counter2.clone();
        std::thread::spawn(move || {
            for stream in listener2.incoming() {
                let mut stream = match stream {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                let mut buf = [0u8; 8192];
                let _ = stream.read(&mut buf);
                c2.fetch_add(1, Ordering::SeqCst);
                let resp = [
                    "HTTP/1.1 401 Unauthorized",
                    r#"WWW-Authenticate: Digest realm="pulse", nonce="abc123", qop="auth", algorithm=SHA-512-256"#,
                    "Content-Length: 0",
                    "Connection: close",
                    "",
                    "",
                ]
                .join("\r\n");
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        let payload2 = auth_payload(
            &format!("http://{addr2}/secret"),
            AuthConfig { kind: "digest".into(), username: "alice".into(), password: "s3cret".into(), ..Default::default() },
        );
        let built2 = build_request(&payload2, &HashMap::new()).unwrap();
        let raw2 = execute(&client, &built2).await.unwrap();
        assert_eq!(raw2.status, 401);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(counter2.load(Ordering::SeqCst), 1);
    }

    fn body_payload(body_type: &str) -> RequestPayload {
        RequestPayload {
            base_url_override: String::new(),
            request_id: String::new(),
            project_id: None,
            interface_id: None,
            name: "body-test".into(),
            method: "POST".into(),
            url: "http://example.com/api".into(),
            headers: vec![],
            auth: AuthConfig::default(),
            body_type: body_type.into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            env_id: None,
            timeout_ms: Some(5000),
            follow_redirects: None,
            ssl_verify: None,
            save_history: None,
            temp_vars: vec![],
        }
    }

    fn content_type_header(built: &BuiltRequest) -> Option<&str> {
        built
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.as_str())
    }

    fn unique_temp_path(tag: &str, ext: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("pulse-test-{tag}-{}.{ext}", Uuid::new_v4().simple()))
    }

    fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
        !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn raw_body_languages_and_legacy_json_text_content_types() {
        // raw 各子格式的默认 Content-Type
        for (lang, expected) in [
            ("", "application/json"),
            ("json", "application/json"),
            ("xml", "application/xml"),
            ("html", "text/html; charset=utf-8"),
            ("plain", "text/plain; charset=utf-8"),
            ("javascript", "application/javascript; charset=utf-8"),
            ("unknown-lang", "text/plain; charset=utf-8"),
        ] {
            let mut p = body_payload("raw");
            p.body_raw_lang = lang.into();
            p.body = r#"{"a": {{n}}}"#.into();
            let mut vars = HashMap::new();
            vars.insert("n".to_string(), "7".to_string());
            let built = build_request(&p, &vars).unwrap();
            assert_eq!(content_type_header(&built), Some(expected), "lang={lang}");
            assert_eq!(built.body.as_deref(), Some(&br#"{"a": 7}"#[..]), "lang={lang}");
            assert!(built.unresolved.is_empty(), "lang={lang}");
        }

        // 用户手工设置的 Content-Type 优先
        let mut custom = body_payload("raw");
        custom.body_raw_lang = "xml".into();
        custom.body = "<a/>".into();
        custom.headers = vec![KV::pair("Content-Type", "text/csv")];
        let built = build_request(&custom, &HashMap::new()).unwrap();
        assert_eq!(content_type_header(&built), Some("text/csv"));
        assert_eq!(built.body.as_deref(), Some(&b"<a/>"[..]));

        // legacy json / text 等价于 raw + json / plain，忽略 body_raw_lang
        let mut legacy_json = body_payload("json");
        legacy_json.body_raw_lang = "xml".into();
        legacy_json.body = r#"{"id": {{uid}}}"#.into();
        let built_json = build_request(&legacy_json, &HashMap::new()).unwrap();
        assert_eq!(content_type_header(&built_json), Some("application/json"));
        assert_eq!(built_json.body.as_deref(), Some(&br#"{"id": {{uid}}}"#[..]));
        assert_eq!(built_json.unresolved, vec!["uid".to_string()]);

        let mut legacy_text = body_payload("text");
        legacy_text.body_raw_lang = "html".into();
        legacy_text.body = "hello".into();
        let built_text = build_request(&legacy_text, &HashMap::new()).unwrap();
        assert_eq!(content_type_header(&built_text), Some("text/plain; charset=utf-8"));
        assert_eq!(built_text.body.as_deref(), Some(&b"hello"[..]));

        // 空 body 不发送、也不添加默认 Content-Type
        let empty = body_payload("raw");
        let built_empty = build_request(&empty, &HashMap::new()).unwrap();
        assert!(built_empty.body.is_none());
        assert!(content_type_header(&built_empty).is_none());
        let legacy_empty = body_payload("json");
        let built_legacy_empty = build_request(&legacy_empty, &HashMap::new()).unwrap();
        assert!(built_legacy_empty.body.is_none());
        assert!(content_type_header(&built_legacy_empty).is_none());

        // none 不产生 body
        let none = body_payload("none");
        let built_none = build_request(&none, &HashMap::new()).unwrap();
        assert!(built_none.body.is_none());
        assert!(content_type_header(&built_none).is_none());
    }

    #[test]
    fn urlencoded_body_encodes_substitutes_and_skips_disabled() {
        let mut p = body_payload("urlencoded");
        p.body_fields = vec![
            BodyField { key: "q".into(), value: "hello world".into(), ..Default::default() },
            BodyField { key: "name".into(), value: "张三&x=1".into(), ..Default::default() },
            BodyField { key: "{{k}}".into(), value: "{{v}}".into(), ..Default::default() },
            BodyField { key: "disabled".into(), value: "skip".into(), enabled: false, ..Default::default() },
            BodyField { key: "   ".into(), value: "nokey".into(), ..Default::default() },
            // urlencoded 忽略 kind/files，一律按文本值发送
            BodyField {
                key: "asText".into(),
                value: "a/b".into(),
                kind: "file".into(),
                files: vec!["C:/x.png".into()],
                ..Default::default()
            },
        ];
        let mut vars = HashMap::new();
        vars.insert("k".to_string(), "token".to_string());
        vars.insert("v".to_string(), "a+b".to_string());
        let built = build_request(&p, &vars).unwrap();
        assert_eq!(content_type_header(&built), Some("application/x-www-form-urlencoded"));
        assert_eq!(
            built.body.as_deref(),
            Some(&b"q=hello+world&name=%E5%BC%A0%E4%B8%89%26x%3D1&token=a%2Bb&asText=a%2Fb"[..])
        );
        assert!(built.unresolved.is_empty());

        // 全部禁用/为空 → 不发送 body 也不加 Content-Type
        let mut p2 = body_payload("urlencoded");
        p2.body_fields = vec![BodyField { key: "a".into(), value: "1".into(), enabled: false, ..Default::default() }];
        let built2 = build_request(&p2, &HashMap::new()).unwrap();
        assert!(built2.body.is_none());
        assert!(content_type_header(&built2).is_none());

        // 缺失变量进入 unresolved 并按字面量编码
        let mut p3 = body_payload("urlencoded");
        p3.body_fields = vec![BodyField { key: "a".into(), value: "{{missing}}".into(), ..Default::default() }];
        let built3 = build_request(&p3, &HashMap::new()).unwrap();
        assert_eq!(built3.unresolved, vec!["missing".to_string()]);
        assert_eq!(built3.body.as_deref(), Some(&b"a=%7B%7Bmissing%7D%7D"[..]));
    }

    #[test]
    fn graphql_body_builds_stable_json_and_validates_variables() {
        let mut vars = HashMap::new();
        vars.insert("id".to_string(), "42".to_string());
        let mut p = body_payload("graphql");
        p.body = "query User($id: ID!) { user(id: {{id}}) { name } }".into();
        p.graphql_variables = r#"{"id": {{id}}, "active": true}"#.into();
        let built = build_request(&p, &vars).unwrap();
        assert_eq!(content_type_header(&built), Some("application/json"));
        assert!(built.unresolved.is_empty());
        let parsed: serde_json::Value = serde_json::from_slice(built.body.as_ref().unwrap()).unwrap();
        assert_eq!(parsed["query"], "query User($id: ID!) { user(id: 42) { name } }");
        assert_eq!(parsed["variables"]["id"], 42);
        assert_eq!(parsed["variables"]["active"], true);

        // variables 为空 → 省略 variables 字段，结构固定为 {"query":"..."}
        let mut p2 = body_payload("graphql");
        p2.body = "query { me }".into();
        p2.graphql_variables = "   ".into();
        let built2 = build_request(&p2, &HashMap::new()).unwrap();
        assert_eq!(built2.body.as_deref(), Some(&br#"{"query":"query { me }"}"#[..]));
        assert_eq!(content_type_header(&built2), Some("application/json"));

        // variables 非法 JSON → 中文错误
        let mut p3 = body_payload("graphql");
        p3.body = "query { me }".into();
        p3.graphql_variables = "{not json".into();
        let err = build_request(&p3, &HashMap::new()).err().unwrap();
        assert!(err.to_string().contains("GraphQL 变量不是合法 JSON"), "{err}");

        // query 含中文与引号时序列化仍为合法 JSON
        let mut p4 = body_payload("graphql");
        p4.body = r#"query { "用户"(id: 1) { name } }"#.into();
        p4.graphql_variables = r#"{"id": 1}"#.into();
        let built4 = build_request(&p4, &HashMap::new()).unwrap();
        let parsed4: serde_json::Value = serde_json::from_slice(built4.body.as_ref().unwrap()).unwrap();
        assert_eq!(parsed4["query"], r#"query { "用户"(id: 1) { name } }"#);
        assert_eq!(parsed4["variables"]["id"], 1);
    }

    #[test]
    fn binary_body_reads_file_sets_content_type_and_reports_errors() {
        let bin_path = unique_temp_path("bin", "png");
        let payload_bytes: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x01\x02binary";
        std::fs::write(&bin_path, payload_bytes).unwrap();

        let mut p = body_payload("binary");
        p.body_file = bin_path.to_string_lossy().into_owned();
        let built = build_request(&p, &HashMap::new()).unwrap();
        assert_eq!(built.body.as_deref(), Some(payload_bytes));
        assert_eq!(content_type_header(&built), Some("image/png"));

        let json_path = unique_temp_path("bin", "json");
        std::fs::write(&json_path, b"{\"a\":1}").unwrap();
        p.body_file = json_path.to_string_lossy().into_owned();
        let built_json = build_request(&p, &HashMap::new()).unwrap();
        assert_eq!(content_type_header(&built_json), Some("application/json"));

        let dat_path = unique_temp_path("bin", "bin");
        std::fs::write(&dat_path, [0u8, 1, 2, 255]).unwrap();
        p.body_file = dat_path.to_string_lossy().into_owned();
        let built_bin = build_request(&p, &HashMap::new()).unwrap();
        assert_eq!(built_bin.body.as_deref(), Some(&[0u8, 1, 2, 255][..]));
        assert_eq!(content_type_header(&built_bin), Some("application/octet-stream"));

        // 手工 Content-Type 优先
        let mut custom = body_payload("binary");
        custom.body_file = dat_path.to_string_lossy().into_owned();
        custom.headers = vec![KV::pair("Content-Type", "application/x-custom")];
        let built_custom = build_request(&custom, &HashMap::new()).unwrap();
        assert_eq!(content_type_header(&built_custom), Some("application/x-custom"));

        // body_file 支持变量替换
        let mut vars = HashMap::new();
        vars.insert("file".to_string(), dat_path.to_string_lossy().into_owned());
        let mut pv = body_payload("binary");
        pv.body_file = "{{file}}".into();
        let built_var = build_request(&pv, &vars).unwrap();
        assert_eq!(built_var.body.as_deref(), Some(&[0u8, 1, 2, 255][..]));

        // 空路径报中文错
        let mut empty = body_payload("binary");
        empty.body_file = "   ".into();
        let err = build_request(&empty, &HashMap::new()).err().unwrap();
        assert!(err.to_string().contains("二进制 Body 未选择文件"), "{err}");

        // 文件不存在报中文错
        let mut missing = body_payload("binary");
        let ghost = unique_temp_path("missing", "bin");
        missing.body_file = ghost.to_string_lossy().into_owned();
        let err2 = build_request(&missing, &HashMap::new()).err().unwrap();
        assert!(err2.to_string().contains("读取文件失败"), "{err2}");

        let _ = std::fs::remove_file(&bin_path);
        let _ = std::fs::remove_file(&json_path);
        let _ = std::fs::remove_file(&dat_path);
    }

    #[test]
    fn multipart_body_builds_rfc7578_parts_with_text_and_files() {
        let txt_path = unique_temp_path("mp", "txt");
        let png_path = unique_temp_path("mp", "png");
        let txt_bytes = "hello 文本".as_bytes();
        let png_bytes: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xffBINARY";
        std::fs::write(&txt_path, txt_bytes).unwrap();
        std::fs::write(&png_path, png_bytes).unwrap();
        let txt_name = txt_path.file_name().unwrap().to_string_lossy().into_owned();
        let png_name = png_path.file_name().unwrap().to_string_lossy().into_owned();

        // Content-Disposition 值中的引号转义、换行去除
        assert_eq!(sanitize_disposition_value("a\"b"), r#"a\"b"#);
        assert_eq!(sanitize_disposition_value("line1\r\nline2"), "line1line2");

        let mut vars = HashMap::new();
        vars.insert("uid".to_string(), "42".to_string());
        vars.insert("png".to_string(), png_path.to_string_lossy().into_owned());
        let mut p = body_payload("formData");
        p.headers = vec![KV::pair("Content-Type", "text/plain")]; // 会被 multipart 头替换
        p.body_fields = vec![
            BodyField { key: "name".into(), value: "张三 {{uid}}".into(), ..Default::default() },
            BodyField {
                key: "avatar".into(),
                value: String::new(),
                kind: "file".into(),
                files: vec![txt_path.to_string_lossy().into_owned(), "{{png}}".into()],
                ..Default::default()
            },
            BodyField { key: "disabled".into(), value: "nope".into(), enabled: false, ..Default::default() },
            BodyField { key: "  ".into(), value: "nokey".into(), ..Default::default() },
            BodyField { key: "bad\"key".into(), value: "quoted".into(), ..Default::default() },
        ];

        let built = build_request(&p, &vars).unwrap();
        assert!(built.unresolved.is_empty());
        let cts: Vec<&str> = built
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(cts.len(), 1, "旧的 Content-Type 必须被替换：{cts:?}");
        let boundary = cts[0]
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap_or_else(|| panic!("unexpected content-type: {}", cts[0]));
        assert!(boundary.starts_with("----PulseBoundary"), "{boundary}");

        let body = built.body.expect("multipart body");
        // 文本字段（含变量替换）
        let text_part = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n张三 42\r\n"
        );
        assert!(
            body.starts_with(text_part.as_bytes()),
            "body start: {}",
            String::from_utf8_lossy(&body[..body.len().min(200)])
        );

        // 文件字段：同一 key 的多个文件各生成一个 part，保留原始字节
        let file1_head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"{txt_name}\"\r\nContent-Type: text/plain\r\n\r\n"
        );
        let mut expected1 = file1_head.into_bytes();
        expected1.extend_from_slice(txt_bytes);
        expected1.extend_from_slice(b"\r\n");
        assert!(contains_bytes(&body, &expected1), "missing txt file part");

        let file2_head = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"{png_name}\"\r\nContent-Type: image/png\r\n\r\n"
        );
        let mut expected2 = file2_head.into_bytes();
        expected2.extend_from_slice(png_bytes);
        expected2.extend_from_slice(b"\r\n");
        assert!(contains_bytes(&body, &expected2), "missing png file part");

        // 含引号的字段名被转义
        let quoted_part = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\nquoted\r\n",
            sanitize_disposition_value("bad\"key")
        );
        assert!(contains_bytes(&body, quoted_part.as_bytes()), "missing quoted key part");

        // 禁用/空 key 字段不出现
        assert!(!contains_bytes(&body, b"disabled"));
        assert!(!contains_bytes(&body, b"nope"));
        assert!(!contains_bytes(&body, b"nokey"));

        // multipart 结尾
        assert!(body.ends_with(format!("--{boundary}--\r\n").as_bytes()));

        // 没有任何有效字段 → 不发送 body、不添加 Content-Type
        let mut empty = body_payload("formData");
        empty.body_fields = vec![BodyField { key: "x".into(), value: "1".into(), enabled: false, ..Default::default() }];
        let built_empty = build_request(&empty, &HashMap::new()).unwrap();
        assert!(built_empty.body.is_none());
        assert!(content_type_header(&built_empty).is_none());

        // 文件不存在 → 中文错误
        let mut missing = body_payload("formData");
        missing.body_fields = vec![BodyField {
            key: "f".into(),
            kind: "file".into(),
            files: vec![unique_temp_path("ghost", "txt").to_string_lossy().into_owned()],
            ..Default::default()
        }];
        let err = build_request(&missing, &HashMap::new()).err().unwrap();
        assert!(err.to_string().contains("读取文件失败"), "{err}");

        let _ = std::fs::remove_file(&txt_path);
        let _ = std::fs::remove_file(&png_path);
    }

    #[test]
    fn append_cookie_header_appends_to_manual_cookie_or_adds_new() {
        let payload = auth_payload("http://example.com/api", AuthConfig::default());

        // 没有 Cookie 头 → 新增；空/None 不产生头
        let mut built = build_request(&payload, &HashMap::new()).unwrap();
        append_cookie_header(&mut built, None);
        append_cookie_header(&mut built, Some("   "));
        assert!(!built.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie")));
        append_cookie_header(&mut built, Some("a=1; b=2"));
        assert_eq!(
            built.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")).count(),
            1
        );
        assert_eq!(
            built.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("cookie")).unwrap().1,
            "a=1; b=2"
        );

        // 已手工设置 Cookie 头 → 追加
        let mut manual = payload.clone();
        manual.headers = vec![KV::pair("cookie", "manual=1")];
        let mut built2 = build_request(&manual, &HashMap::new()).unwrap();
        append_cookie_header(&mut built2, Some("a=1; b=2"));
        let cookie_headers: Vec<&(String, String)> =
            built2.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")).collect();
        assert_eq!(cookie_headers.len(), 1);
        assert_eq!(cookie_headers[0].1, "manual=1; a=1; b=2");

        // 已有但值为空 → 直接替换
        let mut empty_manual = payload.clone();
        empty_manual.headers = vec![KV::pair("Cookie", "")];
        let mut built3 = build_request(&empty_manual, &HashMap::new()).unwrap();
        append_cookie_header(&mut built3, Some("a=1"));
        let cookie_value = &built3.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("cookie")).unwrap().1;
        assert_eq!(cookie_value, "a=1");
    }

    #[test]
    fn resolve_request_options_merges_overrides_and_clamps_timeout() {
        let mut payload = auth_payload("http://example.com/api", AuthConfig::default());
        let settings = AppSettings { request_timeout_ms: 12_000, follow_redirects: false, ssl_verify: false, ..AppSettings::default() };

        // no per-request timeout → global timeout; no overrides → global flags
        payload.timeout_ms = None;
        let r = resolve_request_options(&settings, &payload);
        assert_eq!(r, ResolvedRequestOptions { timeout_ms: 12_000, follow_redirects: false, ssl_verify: false });

        // explicit per-request values win over global settings
        payload.timeout_ms = Some(2500);
        payload.follow_redirects = Some(true);
        payload.ssl_verify = Some(true);
        let r = resolve_request_options(&settings, &payload);
        assert_eq!(r, ResolvedRequestOptions { timeout_ms: 2500, follow_redirects: true, ssl_verify: true });

        // 0 means unlimited and stays 0
        payload.timeout_ms = Some(0);
        assert_eq!(resolve_request_options(&settings, &payload).timeout_ms, 0);

        // timeout is clamped to 0..=600000
        payload.timeout_ms = Some(999_999);
        assert_eq!(resolve_request_options(&settings, &payload).timeout_ms, 600_000);
        payload.timeout_ms = None;
        let bad_low = AppSettings { request_timeout_ms: -100, follow_redirects: true, ssl_verify: true, ..AppSettings::default() };
        assert_eq!(resolve_request_options(&bad_low, &payload).timeout_ms, 0);
        let bad_high = AppSettings { request_timeout_ms: 9_000_000, follow_redirects: true, ssl_verify: true, ..AppSettings::default() };
        assert_eq!(resolve_request_options(&bad_high, &payload).timeout_ms, 600_000);

        // defaults: 30s, follow redirects, verify TLS
        let d = resolve_request_options(&AppSettings::default(), &payload);
        assert_eq!(d, ResolvedRequestOptions { timeout_ms: 30_000, follow_redirects: true, ssl_verify: true });
    }

    #[test]
    fn curl_from_renders_json_post_headers_quoting_and_flags() {
        let mut payload = sample_payload("http://example.com/api?x=1".into());
        payload.body = r#"{"name":"it's fine"}"#.into();
        payload.auth.kind = "bearer".into();
        payload.auth.token = "tok".into();
        payload.timeout_ms = Some(1500);
        let mut vars = HashMap::new();
        vars.insert("uid".to_string(), "42".to_string());
        let built = build_request(&payload, &vars).unwrap();
        let curl = curl_from(&built, &payload, &vars, true, false).unwrap();

        // lines are joined with " \<newline>  "; -L / -k / --max-time follow -X
        assert!(curl.starts_with("curl -X 'POST' \\\n  -L \\\n  -k \\\n  --max-time 2 \\\n  "), "{curl}");
        assert!(curl.contains("  -H 'X-Custom: 42' \\\n"), "{curl}");
        assert!(curl.contains("  -H 'Authorization: Bearer tok' \\\n"), "{curl}");
        assert!(curl.contains("  -H 'Content-Type: application/json' \\\n"), "{curl}");
        // single quotes inside values are escaped as '\''
        assert!(curl.contains("  --data-raw '{\"name\":\"it'\\''s fine\"}' \\\n"), "{curl}");
        assert!(curl.ends_with("  'http://example.com/api?x=1'"), "{curl}");

        // no -L / -k / --max-time when follow+verify are on and timeout is unlimited (0)
        payload.timeout_ms = Some(0);
        let built = build_request(&payload, &vars).unwrap();
        let curl2 = curl_from(&built, &payload, &vars, false, true).unwrap();
        assert!(!curl2.contains("-L"), "{curl2}");
        assert!(!curl2.contains("-k"), "{curl2}");
        assert!(!curl2.contains("--max-time"), "{curl2}");
    }

    #[test]
    fn curl_from_renders_formdata_fields_without_content_type() {
        let a = unique_temp_path("curlmp", "png");
        let b = unique_temp_path("curlmp", "png");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        let mut vars = HashMap::new();
        vars.insert("uid".to_string(), "42".to_string());
        vars.insert("png".to_string(), b.to_string_lossy().into_owned());

        let mut payload = body_payload("formData");
        payload.headers = vec![KV::pair("Content-Type", "text/plain"), KV::pair("X-Trace", "1")];
        payload.body_fields = vec![
            BodyField { key: "name".into(), value: "张三 {{uid}}".into(), ..Default::default() },
            BodyField {
                key: "avatar".into(),
                kind: "file".into(),
                files: vec![a.to_string_lossy().into_owned(), "{{png}}".into()],
                ..Default::default()
            },
            BodyField { key: "skip".into(), value: "no".into(), enabled: false, ..Default::default() },
            BodyField { key: "  ".into(), value: "blank".into(), ..Default::default() },
        ];
        let built = build_request(&payload, &vars).unwrap();
        assert!(content_type_header(&built).unwrap().starts_with("multipart/form-data"));
        let curl = curl_from(&built, &payload, &vars, true, true).unwrap();
        // multipart boundary header is omitted; fields become -F flags
        assert!(!curl.contains("Content-Type"), "{curl}");
        assert!(!curl.contains("--data-raw"), "{curl}");
        assert!(curl.contains("  -H 'X-Trace: 1' \\\n"), "{curl}");
        assert!(curl.contains("  -F 'name=张三 42' \\\n"), "{curl}");
        assert!(curl.contains(&format!("  -F 'avatar=@{}' \\\n", a.to_string_lossy())), "{curl}");
        assert!(curl.contains(&format!("  -F 'avatar=@{}' \\\n", b.to_string_lossy())), "{curl}");
        assert!(!curl.contains("skip"), "{curl}");
        assert!(!curl.contains("blank"), "{curl}");
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn curl_from_renders_binary_body_and_digest_credentials() {
        let bin = unique_temp_path("curlbin", "bin");
        std::fs::write(&bin, [0u8, 1, 2]).unwrap();
        let mut payload = body_payload("binary");
        payload.body_file = "{{file}}".into();
        let mut vars = HashMap::new();
        vars.insert("file".to_string(), bin.to_string_lossy().into_owned());
        let built = build_request(&payload, &vars).unwrap();
        let curl = curl_from(&built, &payload, &vars, false, true).unwrap();
        assert!(curl.contains(&format!("  --data-binary '@{}' \\\n", bin.to_string_lossy())), "{curl}");
        assert!(!curl.contains("--data-raw"), "{curl}");
        assert!(!curl.contains("-L"), "{curl}");
        assert!(!curl.contains("-k"), "{curl}");
        let _ = std::fs::remove_file(&bin);

        // digest: --digest -u 'user:pass'
        let mut digest_payload = auth_payload(
            "http://example.com/secret",
            AuthConfig { kind: "digest".into(), username: "alice".into(), password: "s3cret".into(), ..Default::default() },
        );
        digest_payload.timeout_ms = None;
        let built = build_request(&digest_payload, &HashMap::new()).unwrap();
        let curl = curl_from(&built, &digest_payload, &HashMap::new(), false, true).unwrap();
        assert!(curl.contains("  --digest -u 'alice:s3cret' \\\n"), "{curl}");
        assert!(!curl.contains("Authorization"), "{curl}");

        // a manual Authorization header disables digest credentials
        let mut manual = digest_payload.clone();
        manual.headers = vec![KV::pair("Authorization", "Bearer manual")];
        let built = build_request(&manual, &HashMap::new()).unwrap();
        let curl = curl_from(&built, &manual, &HashMap::new(), false, true).unwrap();
        assert!(!curl.contains("--digest"), "{curl}");
        assert!(curl.contains("  -H 'Authorization: Bearer manual' \\\n"), "{curl}");
    }

    #[test]
    fn relative_path_url_uses_base_url_and_reports_missing_base() {
        let mut vars = HashMap::new();
        vars.insert("baseUrl".to_string(), "http://10.7.0.10:8080/".to_string());
        let built = build_request(&sample_payload("/api/buzz/getxxx".to_string()), &vars).unwrap();
        assert_eq!(built.url, "http://10.7.0.10:8080/api/buzz/getxxx");

        let empty_vars = HashMap::new();
        let err = match build_request(&sample_payload("/api/buzz/getxxx".to_string()), &empty_vars) { Ok(_) => panic!("expected missing baseUrl error"), Err(e) => e };
        assert!(err.to_string().contains("baseUrl"), "{err}");
    }

    #[test]
    fn channel_compose_marker_rewrites_hardcoded_origin_and_relative_paths() {
        let mut vars = HashMap::new();
        vars.insert("baseUrl".to_string(), "http://10.1.7.20:8918".to_string());
        vars.insert("__pulseChannelBase".to_string(), "http://10.1.7.20:8918".to_string());

        // 写死的完整 URL（别的 IP:端口）也换成当前环境 IP + 通道服务端口，路径与 Query 保留
        let (u1, _) = resolve_url_with_vars("http://192.168.9.9:8912/api/list?a=1", &vars).unwrap();
        assert_eq!(u1, "http://10.1.7.20:8918/api/list?a=1");
        // 相对路径拼接通道 base
        let (u2, _) = resolve_url_with_vars("/api/list", &vars).unwrap();
        assert_eq!(u2, "http://10.1.7.20:8918/api/list");
        // {{baseUrl}} 形式同样生效
        let (u3, _) = resolve_url_with_vars("{{baseUrl}}/x", &vars).unwrap();
        assert_eq!(u3, "http://10.1.7.20:8918/x");
    }

    #[test]
    fn explicit_base_url_override_wins_over_channel_compose_and_base_url() {
        let mut vars = HashMap::new();
        vars.insert("baseUrl".to_string(), "http://10.9.9.9:8080".to_string());
        vars.insert("__pulseChannelBase".to_string(), "http://10.9.9.9:8912".to_string());

        let mut p = sample_payload("http://10.8.8.8:9999/order/list?x=1".to_string());
        p.base_url_override = " http://10.1.7.20:8918/ ".to_string();
        assert_eq!(build_request(&p, &vars).unwrap().url, "http://10.1.7.20:8918/order/list?x=1");

        p.url = "/stock/list".to_string();
        assert_eq!(build_request(&p, &vars).unwrap().url, "http://10.1.7.20:8918/stock/list");

        p.url = "{{baseUrl}}/stock/list".to_string();
        assert_eq!(build_request(&p, &vars).unwrap().url, "http://10.1.7.20:8918/stock/list");

        p.url = "/api/rel".to_string();
        p.base_url_override = "{{baseUrl}}/v2".to_string();
        // {{baseUrl}} 解析时若 vars 中 baseUrl 会被覆盖自身，apply_explicit 只替换非自引用后保留干净前缀
        let mut vars_no_self = vars.clone();
        vars_no_self.remove("baseUrl");
        let mut vars_clean = vars_no_self;
        vars_clean.insert("envBase".to_string(), "http://10.2.2.2:9000".to_string());
        p.base_url_override = "{{envBase}}/v2".to_string();
        assert_eq!(build_request(&p, &vars_clean).unwrap().url, "http://10.2.2.2:9000/v2/api/rel");
    }

    #[test]
    fn strip_json_comments_preserves_strings_and_newlines() {
        let src = "{\n  // 单行注释\n  \"url\": \"https://example.com/a//b\", /* 块注释 */\n  \"escaped\": \"a\\\"//not-comment\",\n  \"n\": 1 // 行尾注释\n}";
        let out = strip_json_comments(src);
        assert!(out.contains("\"url\": \"https://example.com/a//b\""));
        assert!(out.contains("\"escaped\": \"a\\\"//not-comment\""));
        assert!(!out.contains("单行注释"));
        assert!(!out.contains("块注释"));
        assert!(!out.contains("行尾注释"));
        assert_eq!(out.matches('\n').count(), src.matches('\n').count(), "换行结构应保留");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["n"], 1);
    }

    #[test]
    fn json_comment_setting_only_strips_json_raw_when_enabled() {
        let mut p = body_payload("json");
        p.body = "{\n // c\n \"a\": 1\n}".into();
        apply_json_comment_compat(&mut p, false);
        assert!(p.body.contains("// c"));
        apply_json_comment_compat(&mut p, true);
        assert!(!p.body.contains("// c"));
        assert!(serde_json::from_str::<serde_json::Value>(&p.body).is_ok());

        // 非 JSON 请求体不处理
        let mut xml = body_payload("raw");
        xml.body_raw_lang = "xml".into();
        xml.body = "<a>//keep</a>".into();
        apply_json_comment_compat(&mut xml, true);
        assert_eq!(xml.body, "<a>//keep</a>");

        // raw + json 子格式生效
        let mut raw = body_payload("raw");
        raw.body_raw_lang = "json".into();
        raw.body = "{ /* x */ \"k\": \"v\" }".into();
        apply_json_comment_compat(&mut raw, true);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&raw.body).unwrap()["k"], "v");
    }
}
