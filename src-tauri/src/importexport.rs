//! Phase C: 导入（cURL 解析 / Postman v2.1 / OpenAPI 2·3 / Apifox / YApi）与
//! 导出（OpenAPI 3 / Postman / Markdown / HTML）。
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use base64::Engine as _;
use regex::Regex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::db;
use crate::docs_c::{self, CommonResponse, DataModel, ResponseExample};
use crate::error::{PulseError, PulseResult};
use crate::models::{ApiDesignParam, ApiSpec, AuthConfig, BodyField, Folder, KV, Project};
use crate::vars::{self, Variable};

static PATH_PARAM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([^{}/]+)\}").unwrap());

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedCurl {
    pub method: String,
    pub url: String,
    pub headers: Vec<KV>,
    pub params: Vec<KV>,
    pub body_type: String,
    pub body_raw_lang: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportResult {
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub folders_created: usize,
}

// =====================================================================================
// 一、cURL 解析
// =====================================================================================

/// 去掉行尾续行符（`\\\n`、`\^\n`），统一为空格。
fn strip_line_continuations(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            if chars[i + 1] == '\n' {
                out.push(' ');
                i += 2;
                continue;
            }
            if chars[i + 1] == '\r' && i + 2 < chars.len() && chars[i + 2] == '\n' {
                out.push(' ');
                i += 3;
                continue;
            }
        }
        if c == '^' && i + 1 < chars.len() {
            if chars[i + 1] == '\n' {
                out.push(' ');
                i += 2;
                continue;
            }
            if chars[i + 1] == '\r' && i + 2 < chars.len() && chars[i + 2] == '\n' {
                out.push(' ');
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Shell 风格分词：支持单引号 / 双引号（含 \" 转义）/ `$'...'` / 反斜杠转义。
fn tokenize_curl(input: &str) -> Vec<String> {
    let normalized = strip_line_continuations(input);
    let chars: Vec<char> = normalized.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            if has_token {
                tokens.push(std::mem::take(&mut cur));
                has_token = false;
            }
            i += 1;
            continue;
        }
        if c == '\'' {
            has_token = true;
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                cur.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            has_token = true;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    let n = chars[i + 1];
                    match n {
                        '"' | '\\' | '$' | '`' => {
                            cur.push(n);
                            i += 2;
                        }
                        '\n' => {
                            i += 2;
                        }
                        '\r' if i + 2 < chars.len() && chars[i + 2] == '\n' => {
                            i += 3;
                        }
                        _ => {
                            cur.push('\\');
                            cur.push(n);
                            i += 2;
                        }
                    }
                } else {
                    cur.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            continue;
        }
        if c == '$' && i + 1 < chars.len() && chars[i + 1] == '\'' {
            has_token = true;
            i += 2;
            while i < chars.len() && chars[i] != '\'' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    let n = chars[i + 1];
                    match n {
                        'n' => {
                            cur.push('\n');
                            i += 2;
                        }
                        't' => {
                            cur.push('\t');
                            i += 2;
                        }
                        'r' => {
                            cur.push('\r');
                            i += 2;
                        }
                        '\\' => {
                            cur.push('\\');
                            i += 2;
                        }
                        '\'' => {
                            cur.push('\'');
                            i += 2;
                        }
                        '"' => {
                            cur.push('"');
                            i += 2;
                        }
                        'x' if i + 3 < chars.len() => {
                            let hex: String = [chars[i + 2], chars[i + 3]].iter().collect();
                            if let Ok(b) = u8::from_str_radix(&hex, 16) {
                                cur.push(b as char);
                                i += 4;
                            } else {
                                cur.push('x');
                                i += 2;
                            }
                        }
                        other => {
                            cur.push(other);
                            i += 2;
                        }
                    }
                } else {
                    cur.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() {
            has_token = true;
            cur.push(chars[i + 1]);
            i += 2;
            continue;
        }
        has_token = true;
        cur.push(c);
        i += 1;
    }
    if has_token {
        tokens.push(cur);
    }
    tokens
}

fn take_opt_value(tokens: &[String], i: &mut usize) -> Option<String> {
    if *i < tokens.len() {
        let v = tokens[*i].clone();
        *i += 1;
        Some(v)
    } else {
        None
    }
}

fn push_parsed_header(headers: &mut Vec<(String, String)>, raw: &str) {
    let raw = raw.trim();
    if raw.is_empty() {
        return;
    }
    if let Some((k, v)) = raw.split_once(':') {
        let key = k.trim();
        if key.is_empty() {
            return;
        }
        headers.push((key.to_string(), v.trim().to_string()));
    } else if let Some(k) = raw.strip_suffix(';') {
        let key = k.trim();
        if !key.is_empty() {
            headers.push((key.to_string(), String::new()));
        }
    } else {
        headers.push((raw.to_string(), String::new()));
    }
}

fn push_parsed_form(form: &mut Vec<BodyField>, raw: &str, allow_file: bool) {
    let Some((k, v)) = raw.split_once('=') else { return };
    let key = k.trim().to_string();
    if key.is_empty() {
        return;
    }
    if allow_file && v.starts_with('@') {
        let path = v[1..].split(';').next().unwrap_or("").trim().to_string();
        let files = if path.is_empty() { Vec::new() } else { vec![path] };
        form.push(BodyField { key, value: String::new(), kind: "file".into(), files, enabled: true });
    } else if allow_file && v.starts_with('<') {
        let path = v[1..].split(';').next().unwrap_or("").trim().to_string();
        let value = std::fs::read_to_string(&path).unwrap_or_else(|_| path.clone());
        form.push(BodyField { key, value, kind: "text".into(), files: Vec::new(), enabled: true });
    } else {
        form.push(BodyField { key, value: v.to_string(), kind: "text".into(), files: Vec::new(), enabled: true });
    }
}

#[derive(Default)]
struct CurlAcc {
    method: Option<String>,
    head: bool,
    get: bool,
    url: Option<String>,
    headers: Vec<(String, String)>,
    data: Vec<(String, bool)>,
    form: Vec<BodyField>,
    user: Option<String>,
    cookies: Vec<String>,
    user_agent: Option<String>,
    referer: Option<String>,
    json_flag: bool,
    oauth_bearer: Option<String>,
}

pub fn parse_curl(content: &str) -> PulseResult<ParsedCurl> {
    let tokens = tokenize_curl(content);
    if tokens.is_empty() {
        return Err(PulseError::BadInput("cURL 命令内容不能为空".into()));
    }
    let mut i = 0usize;
    let first = tokens[0].trim().to_ascii_lowercase();
    if first == "curl" || first.ends_with("/curl") || first.ends_with("\\curl") || first.ends_with("curl.exe") {
        i = 1;
    }
    let mut acc = CurlAcc::default();
    while i < tokens.len() {
        let tok = tokens[i].clone();
        i += 1;
        if tok == "--" {
            if i < tokens.len() && acc.url.is_none() {
                acc.url = Some(tokens[i].clone());
                i += 1;
            }
            continue;
        }
        if let Some(long) = tok.strip_prefix("--") {
            let (name, inline_val) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let lname = name.to_ascii_lowercase();
            match lname.as_str() {
                "url" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.url = Some(v);
                    }
                }
                "request" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.method = Some(v.trim().to_ascii_uppercase());
                    }
                }
                "header" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        push_parsed_header(&mut acc.headers, &v);
                    }
                }
                "data" | "data-raw" | "data-binary" | "data-ascii" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.data.push((v, false));
                    }
                }
                "data-urlencode" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.data.push((v, true));
                    }
                }
                "json" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.data.push((v, false));
                        acc.json_flag = true;
                    }
                }
                "form" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        push_parsed_form(&mut acc.form, &v, true);
                    }
                }
                "form-string" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        push_parsed_form(&mut acc.form, &v, false);
                    }
                }
                "user" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.user = Some(v);
                    }
                }
                "cookie" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.cookies.push(v);
                    }
                }
                "user-agent" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.user_agent = Some(v);
                    }
                }
                "referer" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.referer = Some(v);
                    }
                }
                "oauth2-bearer" => {
                    if let Some(v) = inline_val.or_else(|| take_opt_value(&tokens, &mut i)) {
                        acc.oauth_bearer = Some(v.trim().to_string());
                    }
                }
                "head" => acc.head = true,
                "get" => acc.get = true,
                // 带值但忽略的参数
                "max-time" | "connect-timeout" | "output" | "proxy" | "proxy-user" | "cacert" | "capath"
                | "cert" | "cert-type" | "key" | "key-type" | "pass" | "resolve" | "interface" | "limit-rate"
                | "retry" | "retry-delay" | "retry-max-time" | "max-redirs" | "write-out" | "output-dir"
                | "trace" | "trace-ascii" | "stderr" | "dump-header" | "cookie-jar" | "save-cookies"
                | "upload-file" | "continue-at" | "config" | "range" | "time-cond" | "unix-socket"
                | "connect-to" | "dns-servers" | "expect100-timeout" | "happy-eyeballs-timeout-ms" | "tls-max"
                | "curves" | "ciphers" | "aws-sigv4" | "variable" | "expand-url" | "proxy-header"
                | "login-options" | "mail-from" | "mail-rcpt" | "quote" | "request-target" | "preproxy"
                | "proxy-cacert" | "proxy-capath" | "proxy-cert" | "proxy-cert-type" | "proxy-key"
                | "proxy-key-type" | "proxy-pass" | "socks4" | "socks4a" | "socks5" | "socks5-hostname"
                | "service-name" | "proxy-service-name" | "krb" | "delegation" | "local-port"
                | "keepalive-time" | "max-filesize" | "speed-limit" | "speed-time" | "proxy1.0" | "noproxy" => {
                    let _ = inline_val.or_else(|| take_opt_value(&tokens, &mut i));
                }
                // 无值布尔旗标：忽略
                _ => {}
            }
        } else if tok.starts_with('-') && tok.len() > 1 {
            let body: Vec<char> = tok[1..].chars().collect();
            let mut j = 0usize;
            while j < body.len() {
                let ch = body[j];
                let takes_value = matches!(
                    ch,
                    'X' | 'H' | 'd' | 'F' | 'u' | 'b' | 'm' | 'o' | 'A' | 'x' | 'e' | 'w' | 'T' | 'U' | 'c'
                        | 'D' | 'K' | 'E' | 'r' | 'y' | 'Y' | 'z' | 'C' | 'P' | 'Q' | 't' | 'B'
                );
                if takes_value {
                    let rest: String = body[j + 1..].iter().collect();
                    let val = if !rest.is_empty() { rest } else { take_opt_value(&tokens, &mut i).unwrap_or_default() };
                    match ch {
                        'X' => acc.method = Some(val.trim().to_ascii_uppercase()),
                        'H' => push_parsed_header(&mut acc.headers, &val),
                        'd' => acc.data.push((val, false)),
                        'F' => push_parsed_form(&mut acc.form, &val, true),
                        'u' => acc.user = Some(val),
                        'b' => acc.cookies.push(val),
                        'A' => acc.user_agent = Some(val),
                        'e' => acc.referer = Some(val),
                        _ => {}
                    }
                    break;
                } else {
                    match ch {
                        'I' => acc.head = true,
                        'G' => acc.get = true,
                        _ => {}
                    }
                    j += 1;
                }
            }
        } else if acc.url.is_none() {
            acc.url = Some(tok);
        }
    }

    let raw_url = acc
        .url
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .ok_or_else(|| PulseError::BadInput("未能从 cURL 命令中解析出 URL".into()))?;
    let mut full_url = raw_url;
    if !full_url.contains("://") && !full_url.starts_with('/') && !full_url.starts_with("{{") {
        full_url = format!("http://{full_url}");
    }
    let (base_url, raw_query) = split_url_query(&full_url);
    let url = base_url;
    let mut params: Vec<KV> = raw_query_pairs_to_params(&raw_query);

    // headers 组装
    let mut headers: Vec<KV> = Vec::new();
    for (k, v) in acc.headers {
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        headers.push(KV { key: key.to_string(), value: v, description: String::new(), enabled: true, secret: false });
    }
    let has_header = |hs: &[KV], name: &str| hs.iter().any(|h| h.key.eq_ignore_ascii_case(name));
    if let Some(ua) = acc.user_agent {
        if !has_header(&headers, "user-agent") && !ua.trim().is_empty() {
            headers.push(KV::pair("User-Agent", ua.trim()));
        }
    }
    if let Some(referer) = acc.referer {
        if !has_header(&headers, "referer") && !referer.trim().is_empty() {
            headers.push(KV::pair("Referer", referer.trim()));
        }
    }
    if let Some(user) = acc.user {
        if !has_header(&headers, "authorization") {
            let (u, p) = match user.split_once(':') {
                Some((u, p)) => (u, p),
                None => (user.as_str(), ""),
            };
            let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
            headers.push(KV::pair("Authorization", &format!("Basic {encoded}")));
        }
    }
    if let Some(token) = acc.oauth_bearer {
        if !has_header(&headers, "authorization") && !token.is_empty() {
            headers.push(KV::pair("Authorization", &format!("Bearer {token}")));
        }
    }
    if acc.json_flag && !has_header(&headers, "content-type") {
        headers.push(KV::pair("Content-Type", "application/json"));
    }
    let cookie_joined = acc
        .cookies
        .iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    if !cookie_joined.is_empty() {
        if let Some(h) = headers.iter_mut().find(|h| h.key.eq_ignore_ascii_case("cookie")) {
            let existing = h.value.trim().trim_end_matches(';').trim_end();
            if existing.is_empty() {
                h.value = cookie_joined;
            } else {
                h.value = format!("{existing}; {cookie_joined}");
            }
        } else {
            headers.push(KV::pair("Cookie", &cookie_joined));
        }
    }

    // -G/--get：把 data 移到查询参数
    let mut data_parts = acc.data;
    if acc.get && !data_parts.is_empty() {
        for (part, is_urlencode) in data_parts.drain(..) {
            if is_urlencode {
                if let Some((k, v)) = split_urlencode_pair(&part) {
                    params.push(KV::pair(&k, &v));
                }
            } else {
                for (k, v) in url::form_urlencoded::parse(part.as_bytes()) {
                    if k.is_empty() {
                        continue;
                    }
                    params.push(KV::pair(&k, &v));
                }
            }
        }
    }

    let content_type = headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.to_ascii_lowercase())
        .unwrap_or_default();
    let has_form = !acc.form.is_empty();
    let has_data = !data_parts.is_empty();

    let mut body_type = "none".to_string();
    let mut body_raw_lang = String::new();
    let mut body = String::new();
    if has_form {
        body_type = "formData".into();
        body = serde_json::to_string(&acc.form).unwrap_or_else(|_| "[]".into());
    } else if has_data {
        let any_urlencode = data_parts.iter().any(|(_, u)| *u);
        let is_urlencoded = any_urlencode || content_type.contains("x-www-form-urlencoded");
        if is_urlencoded {
            body_type = "urlencoded".into();
            let mut fields: Vec<BodyField> = Vec::new();
            for (part, is_urlencode) in &data_parts {
                if *is_urlencode {
                    if let Some((k, v)) = split_urlencode_pair(part) {
                        fields.push(BodyField { key: k, value: v, kind: "text".into(), files: Vec::new(), enabled: true });
                    }
                } else {
                    for (k, v) in url::form_urlencoded::parse(part.as_bytes()) {
                        if k.is_empty() {
                            continue;
                        }
                        fields.push(BodyField { key: k.into_owned(), value: v.into_owned(), kind: "text".into(), files: Vec::new(), enabled: true });
                    }
                }
            }
            body = serde_json::to_string(&fields).unwrap_or_else(|_| "[]".into());
        } else {
            body_type = "raw".into();
            let raw = data_parts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("&");
            let trimmed = raw.trim_start();
            body_raw_lang = if content_type.contains("json") {
                "json".into()
            } else if content_type.contains("xml") {
                "xml".into()
            } else if trimmed.starts_with('{') || trimmed.starts_with('[') {
                "json".into()
            } else {
                "plain".into()
            };
            body = raw;
        }
    }

    let method = if let Some(m) = acc.method {
        if m.is_empty() { "GET".into() } else { m.to_ascii_uppercase() }
    } else if acc.head {
        "HEAD".into()
    } else if acc.get {
        "GET".into()
    } else if has_form || has_data {
        "POST".into()
    } else {
        "GET".into()
    };

    Ok(ParsedCurl { method, url, headers, params, body_type, body_raw_lang, body })
}

// =====================================================================================
// 通用辅助
// =====================================================================================

fn split_url_query(url: &str) -> (String, String) {
    let Some(q) = url.find('?') else {
        if let Some(h) = url.find('#') {
            return (url[..h].to_string(), String::new());
        }
        return (url.to_string(), String::new());
    };
    let base = url[..q].to_string();
    let rest = &url[q + 1..];
    let query = rest.split('#').next().unwrap_or("").to_string();
    (base, query)
}

fn raw_query_pairs_to_params(query: &str) -> Vec<KV> {
    let mut out = Vec::new();
    if query.trim().is_empty() {
        return out;
    }
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        if k.is_empty() {
            continue;
        }
        out.push(KV { key: k.into_owned(), value: v.into_owned(), description: String::new(), enabled: true, secret: false });
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(b) = hex {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_urlencode_pair(part: &str) -> Option<(String, String)> {
    let (k, v) = part.split_once('=')?;
    Some((percent_decode(k.trim()), percent_decode(v)))
}

fn ensure_scheme(url: &str) -> String {
    let url = url.trim();
    if url.is_empty() || url.contains("://") || url.starts_with("{{") || url.starts_with('/') {
        url.to_string()
    } else {
        format!("http://{url}")
    }
}

fn value_to_string(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn description_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Object(o)) => o.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string(),
        _ => String::new(),
    }
}

fn clean_text(raw: &str, fallback: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        fallback.to_string()
    } else {
        t.to_string()
    }
}

fn strip_query_and_fragment(url: &str) -> &str {
    let s = url.trim();
    let s = s.split('#').next().unwrap_or(s);
    s.split('?').next().unwrap_or(s)
}

/// 规范化路径（去掉 `{{baseUrl}}` 前缀、scheme://host 与查询串，保证以 `/` 开头、去掉末尾 `/`）。
fn normalize_path(url: &str) -> String {
    let cleaned = strip_query_and_fragment(url);
    let mut rest = cleaned.trim();
    loop {
        if let Some(r) = rest.strip_prefix("{{") {
            if let Some(end) = r.find("}}") {
                rest = r[end + 2..].trim();
                continue;
            }
        }
        break;
    }
    let path = if let Some(idx) = rest.find("://") {
        let after = &rest[idx + 3..];
        match after.find('/') {
            Some(slash) => &after[slash..],
            None => "/",
        }
    } else if let Some(after) = rest.strip_prefix("//") {
        match after.find('/') {
            Some(slash) => &after[slash..],
            None => "/",
        }
    } else {
        rest
    };
    let path = path.trim();
    if path.is_empty() {
        return "/".into();
    }
    let norm = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let norm = norm.trim_end_matches('/').to_string();
    if norm.is_empty() {
        "/".into()
    } else {
        norm
    }
}

fn match_key(method: &str, url: &str) -> String {
    format!("{} {}", method.trim().to_ascii_uppercase(), normalize_path(url))
}

// =====================================================================================
// 二、导入：中间表示
// =====================================================================================

struct BundleFolder {
    key: String,
    name: String,
    parent: Option<String>,
}

struct BundleExample {
    name: String,
    status_code: i64,
    content_type: String,
    body: String,
    /// 响应结构（JSON Schema 文本，来自 OpenAPI responses schema；其它来源为空）
    schema_json: String,
}

struct BundleInterface {
    folder: Option<String>,
    spec: ApiSpec,
    examples: Vec<BundleExample>,
}

#[derive(Default)]
struct ImportBundle {
    folders: Vec<BundleFolder>,
    interfaces: Vec<BundleInterface>,
    variables: Vec<(String, String)>,
}

impl ImportBundle {
    fn add_folder(&mut self, name: &str, parent: Option<&str>) -> String {
        let key = format!("f{}", self.folders.len() + 1);
        self.folders.push(BundleFolder {
            key: key.clone(),
            name: clean_text(name, "未命名目录"),
            parent: parent.map(str::to_string),
        });
        key
    }

    fn add_variable(&mut self, key: &str, value: &str) {
        let key = key.trim();
        if key.is_empty() {
            return;
        }
        if self.variables.iter().any(|(k, _)| k == key) {
            return;
        }
        self.variables.push((key.to_string(), value.to_string()));
    }
}

fn new_spec(project_id: &str, now: i64) -> ApiSpec {
    ApiSpec {
        design_params: Default::default(),
        id: String::new(),
        project_id: project_id.to_string(),
        folder_id: None,
        name: String::new(),
        method: "GET".into(),
        url: String::new(),
        params: Vec::new(),
        headers: Vec::new(),
        auth: AuthConfig::default(),
        body_type: "none".into(),
        body: String::new(),
        body_raw_lang: String::new(),
        body_fields: Vec::new(),
        body_file: String::new(),
        graphql_variables: String::new(),
        description: String::new(),
        req_timeout_ms: None,
        req_follow_redirects: None,
        req_ssl_verify: None,
        status: String::new(),
        tags: Vec::new(),
        owner: String::new(),
        created_at: now,
        updated_at: now,
    }
}

// =====================================================================================
// 三、导入：入口与落库
// =====================================================================================

/// 解析导入文档：JSON 优先，失败时回退 YAML（OpenAPI / Swagger / Apifox 常导出 YAML）。
fn parse_doc_value(content: &str) -> PulseResult<Value> {
    let trimmed = content.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(PulseError::BadInput("导入内容不能为空".into()));
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    serde_yaml_ng::from_str::<Value>(trimmed)
        .map_err(|e| PulseError::BadInput(format!("导入内容不是合法的 JSON 或 YAML：{e}")))
}

/// 递归解析 OpenAPI Schema 中的 `$ref`（带环检测与深度上限），返回可直接落库/展示的内联 Schema。
fn resolve_schema_for_import(root: &Value, schema: &Value, depth: usize, seen: &mut HashSet<String>) -> Value {
    if depth > 24 {
        return json!({});
    }
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        if !seen.insert(r.to_string()) {
            return json!({});
        }
        let resolved = resolve_ref(root, schema).cloned().unwrap_or_else(|| json!({}));
        let mut out = resolve_schema_for_import(root, &resolved, depth + 1, seen);
        seen.remove(r);
        // 合并 $ref 同级的描述等注解（OpenAPI 3.1 合法）
        if let (Some(src), Some(dst)) = (schema.as_object(), out.as_object_mut()) {
            for (k, v) in src {
                if k != "$ref" && !dst.contains_key(k) {
                    dst.insert(k.clone(), v.clone());
                }
            }
        }
        return out;
    }
    match schema {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), resolve_schema_for_import(root, v, depth + 1, seen)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items.iter().map(|v| resolve_schema_for_import(root, v, depth + 1, seen)).collect(),
        ),
        other => other.clone(),
    }
}

/// 把 Schema 中的 Pulse 内部模型引用注解（`x-pulse-model-ref`）转换为标准 `$ref`，便于被 Apifox/Swagger 还原为模型引用。
fn schema_with_model_refs(schema: &Value, model_names: &HashMap<String, String>) -> Value {
    if let Value::Object(map) = schema {
        if let Some(model_id) = map.get("x-pulse-model-ref").and_then(Value::as_str) {
            if let Some(name) = model_names.get(model_id) {
                return json!({ "$ref": format!("#/components/schemas/{name}") });
            }
        }
        let mut out = Map::new();
        for (k, v) in map {
            if k == "x-pulse-model-ref" || k == "x-pulse-model-name" {
                continue;
            }
            out.insert(k.clone(), schema_with_model_refs(v, model_names));
        }
        Value::Object(out)
    } else if let Value::Array(items) = schema {
        Value::Array(items.iter().map(|v| schema_with_model_refs(v, model_names)).collect())
    } else {
        schema.clone()
    }
}

/// conflict: "skip" | "overwrite" | "duplicate"（匹配键 method + path）。
pub fn import_data(
    conn: &Connection,
    project_id: &str,
    format: &str,
    content: &str,
    conflict: &str,
    now: i64,
) -> PulseResult<ImportResult> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, project_id)?;
    let fmt_raw = format.trim();
    let fmt = fmt_raw.to_ascii_lowercase();
    if !matches!(fmt.as_str(), "postman" | "openapi" | "apifox" | "yapi") {
        return Err(PulseError::BadInput(format!("不支持的导入格式：{fmt_raw}")));
    }
    if content.trim().is_empty() {
        return Err(PulseError::BadInput("导入内容不能为空".into()));
    }
    let root: Value = parse_doc_value(content)?;
    let conflict = match conflict.trim().to_ascii_lowercase().as_str() {
        "overwrite" => "overwrite",
        "duplicate" => "duplicate",
        _ => "skip",
    };

    let bundle = match fmt.as_str() {
        "postman" => parse_postman(&root, project_id, now)?,
        "openapi" => parse_openapi(&root, project_id, now, false)?,
        "apifox" => {
            if root.get("openapi").is_some() || root.get("swagger").is_some() {
                parse_openapi(&root, project_id, now, true)?
            } else {
                return Err(PulseError::BadInput("仅支持 Apifox 导出的 OpenAPI/JSON 格式".into()));
            }
        }
        "yapi" => parse_yapi(&root, project_id, now)?,
        _ => unreachable!(),
    };

    apply_bundle(conn, project_id, &bundle, conflict, now)
}

fn ensure_folder(
    conn: &Connection,
    project_id: &str,
    bundle: &ImportBundle,
    key: &str,
    now: i64,
    existing_folders: &mut Vec<Folder>,
    folder_map: &mut HashMap<String, String>,
    result: &mut ImportResult,
) -> PulseResult<String> {
    if let Some(id) = folder_map.get(key) {
        return Ok(id.clone());
    }
    let Some(bf) = bundle.folders.iter().find(|f| f.key == key) else {
        return Err(PulseError::Other(format!("内部错误：未找到目录 {key}")));
    };
    let parent_id = match &bf.parent {
        Some(p) => Some(ensure_folder(conn, project_id, bundle, p, now, existing_folders, folder_map, result)?),
        None => None,
    };
    if let Some(found) = existing_folders.iter().find(|f| f.name == bf.name && f.parent_id == parent_id) {
        folder_map.insert(key.to_string(), found.id.clone());
        return Ok(found.id.clone());
    }
    let id = Uuid::new_v4().to_string();
    let mut folder = Folder {
        id: id.clone(),
        project_id: project_id.to_string(),
        parent_id,
        name: bf.name.clone(),
        sort_order: 0,
        created_at: now,
        updated_at: now,
    };
    db::upsert_folder(conn, &mut folder)?;
    existing_folders.push(folder);
    folder_map.insert(key.to_string(), id.clone());
    result.folders_created += 1;
    Ok(id)
}

fn apply_bundle(
    conn: &Connection,
    project_id: &str,
    bundle: &ImportBundle,
    conflict: &str,
    now: i64,
) -> PulseResult<ImportResult> {
    db::with_tx(conn, |c| {
        let mut result = ImportResult::default();

        // 全局变量：同名已存在跳过
        let mut known_globals: HashSet<String> = vars::list_variables(c, project_id)?
            .into_iter()
            .filter(|v| v.scope == "global")
            .map(|v| v.key)
            .collect();
        for (key, value) in &bundle.variables {
            let key = key.trim();
            if key.is_empty() || !known_globals.insert(key.to_string()) {
                continue;
            }
            let var = Variable {
                project_id: project_id.to_string(),
                scope: "global".into(),
                owner_id: project_id.to_string(),
                key: key.to_string(),
                value: value.clone(),
                enabled: true,
                ..Default::default()
            };
            vars::save_variable(c, var, now)?;
        }

        // 现有接口按 method + path 建索引
        let mut by_key: HashMap<String, ApiSpec> = HashMap::new();
        for spec in db::list_interfaces(c, project_id)? {
            by_key.entry(match_key(&spec.method, &spec.url)).or_insert(spec);
        }
        let mut existing_folders = db::list_folders(c, project_id)?;
        let mut folder_map: HashMap<String, String> = HashMap::new();

        for item in &bundle.interfaces {
            let mk = match_key(&item.spec.method, &item.spec.url);
            let existing = by_key.get(&mk).cloned();

            // 冲突策略：skip 先返回，避免为被跳过的接口创建目录
            if existing.is_some() && conflict == "skip" {
                result.skipped += 1;
                continue;
            }

            let imported_folder_id = match &item.folder {
                Some(key) => Some(ensure_folder(
                    c,
                    project_id,
                    bundle,
                    key,
                    now,
                    &mut existing_folders,
                    &mut folder_map,
                    &mut result,
                )?),
                None => None,
            };

            let mut spec = item.spec.clone();
            spec.project_id = project_id.to_string();
            spec.updated_at = now;
            let overwrite = existing.is_some() && conflict == "overwrite";

            match &existing {
                Some(old) if overwrite => {
                    spec.id = old.id.clone();
                    spec.created_at = old.created_at;
                    spec.folder_id = imported_folder_id.or_else(|| old.folder_id.clone());
                    db::upsert_interface(c, &mut spec)?;
                    if !item.examples.is_empty() {
                        c.execute("DELETE FROM response_examples WHERE interface_id = ?1", rusqlite::params![spec.id])?;
                    }
                    result.updated += 1;
                }
                _ => {
                    // 新增或 duplicate
                    spec.id = Uuid::new_v4().to_string();
                    spec.created_at = now;
                    spec.folder_id = imported_folder_id;
                    db::upsert_interface(c, &mut spec)?;
                    result.imported += 1;
                }
            }

            for ex in &item.examples {
                let name = if ex.name.trim().is_empty() {
                    format!("响应示例 {}", ex.status_code)
                } else {
                    ex.name.trim().to_string()
                };
                let example = ResponseExample {
                    id: String::new(),
                    project_id: project_id.to_string(),
                    interface_id: spec.id.clone(),
                    name,
                    status_code: ex.status_code,
                    content_type: ex.content_type.clone(),
                    body: ex.body.clone(),
                    schema_json: ex.schema_json.clone(),
                    common_ref: String::new(),
                    created_at: now,
                    updated_at: now,
                };
                docs_c::save_response_example(c, example, now)?;
            }
        }

        Ok(result)
    })
}

// =====================================================================================
// 四、Postman 解析
// =====================================================================================

fn parse_postman(root: &Value, project_id: &str, now: i64) -> PulseResult<ImportBundle> {
    let Some(obj) = root.as_object() else {
        return Err(PulseError::BadInput("Postman 集合格式无效：根节点应为 JSON 对象".into()));
    };
    let items = match obj.get("item") {
        Some(Value::Array(a)) => a.clone(),
        _ => return Err(PulseError::BadInput("Postman 集合中缺少 item 数组（仅支持 Collection v2.1）".into())),
    };
    let mut bundle = ImportBundle::default();
    if let Some(Value::Array(vars)) = obj.get("variable") {
        for v in vars {
            let key = v.get("key").and_then(Value::as_str).unwrap_or("");
            let value = value_to_string(v.get("value"));
            bundle.add_variable(key, &value);
        }
    }
    walk_postman_items(&items, None, &mut bundle, project_id, now);
    Ok(bundle)
}

fn walk_postman_items(
    items: &[Value],
    parent_folder: Option<&str>,
    bundle: &mut ImportBundle,
    project_id: &str,
    now: i64,
) {
    for item in items {
        let Some(obj) = item.as_object() else { continue };
        if let Some(Value::Array(children)) = obj.get("item") {
            let name = obj.get("name").and_then(Value::as_str).unwrap_or("未命名目录");
            let folder_key = bundle.add_folder(name, parent_folder);
            walk_postman_items(children, Some(&folder_key), bundle, project_id, now);
            continue;
        }
        if let Some(req) = obj.get("request") {
            let item_name = obj.get("name").and_then(Value::as_str).unwrap_or("");
            let item_desc = description_text(obj.get("description"));
            let spec = parse_postman_request(req, item_name, &item_desc, project_id, now);
            bundle.interfaces.push(BundleInterface {
                folder: parent_folder.map(str::to_string),
                spec,
                examples: Vec::new(),
            });
        }
    }
}

fn parse_postman_request(req: &Value, item_name: &str, item_desc: &str, project_id: &str, now: i64) -> ApiSpec {
    let mut spec = new_spec(project_id, now);
    let (method_raw, url_val, headers_val, body_val, auth_val, req_desc) = match req {
        Value::Object(o) => (
            o.get("method").and_then(Value::as_str).unwrap_or("GET").to_string(),
            o.get("url"),
            o.get("header"),
            o.get("body"),
            o.get("auth"),
            o.get("description"),
        ),
        // 字符串形式等价于只给了 URL 的 GET 请求
        other => (
            "GET".to_string(),
            Some(other).filter(|v| v.is_string()),
            None,
            None,
            None,
            None,
        ),
    };
    let method = method_raw.trim().to_ascii_uppercase();
    let method = if method.is_empty() { "GET".to_string() } else { method };

    let (url, params) = parse_postman_url(url_val);
    spec.url = url;
    spec.params = params;

    if let Some(Value::Array(headers)) = headers_val {
        for h in headers {
            if h.get("disabled").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            let key = h.get("key").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if key.is_empty() {
                continue;
            }
            let value = value_to_string(h.get("value"));
            let desc = description_text(h.get("description"));
            spec.headers.push(KV { key, value, description: desc, enabled: true, secret: false });
        }
    }

    parse_postman_body(body_val, &mut spec);
    if let Some(a) = auth_val {
        spec.auth = parse_postman_auth(a);
    }
    let desc = if item_desc.trim().is_empty() { description_text(req_desc) } else { item_desc.to_string() };
    spec.description = desc.trim().to_string();
    spec.name = clean_text(item_name, &format!("{method} {}", normalize_path(&spec.url)));
    spec.method = method;
    spec
}

fn parse_postman_url(url_val: Option<&Value>) -> (String, Vec<KV>) {
    let Some(v) = url_val else {
        return (String::new(), Vec::new());
    };
    match v {
        Value::String(s) => {
            let (base, query) = split_url_query(s.trim());
            (ensure_scheme(&base), raw_query_pairs_to_params(&query))
        }
        Value::Object(o) => {
            let mut params: Vec<KV> = Vec::new();
            let raw = o.get("raw").and_then(Value::as_str).map(str::trim).unwrap_or("");
            let mut base;
            if !raw.is_empty() {
                let (b, q) = split_url_query(raw);
                base = b;
                let has_query_array = o.get("query").and_then(Value::as_array).is_some();
                if !has_query_array {
                    params = raw_query_pairs_to_params(&q);
                }
            } else {
                let protocol = o.get("protocol").and_then(Value::as_str).unwrap_or("");
                let host = match o.get("host") {
                    Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("."),
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                };
                let path = match o.get("path") {
                    Some(Value::Array(a)) => a
                        .iter()
                        .map(|x| match x {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join("/"),
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                };
                let path = path.trim_start_matches('/').to_string();
                if !host.is_empty() {
                    if host.starts_with("{{") {
                        base = if path.is_empty() {
                            host
                        } else {
                            format!("{}/{}", host.trim_end_matches('/'), path)
                        };
                    } else {
                        let proto = if protocol.trim().is_empty() { "https" } else { protocol.trim() };
                        base = format!("{}://{}", proto, host);
                        if !path.is_empty() {
                            base.push('/');
                            base.push_str(&path);
                        }
                    }
                } else {
                    base = if path.is_empty() { String::new() } else { format!("/{path}") };
                }
            }
            if let Some(Value::Array(qarr)) = o.get("query") {
                for q in qarr {
                    if q.get("disabled").and_then(Value::as_bool).unwrap_or(false) {
                        continue;
                    }
                    let key = q.get("key").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    if key.is_empty() {
                        continue;
                    }
                    let value = value_to_string(q.get("value"));
                    let desc = description_text(q.get("description"));
                    params.push(KV { key, value, description: desc, enabled: true, secret: false });
                }
            }
            (ensure_scheme(&base), params)
        }
        _ => (String::new(), Vec::new()),
    }
}

fn parse_postman_body(body_val: Option<&Value>, spec: &mut ApiSpec) {
    let Some(Value::Object(body)) = body_val else { return };
    let mode = body.get("mode").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    match mode.as_str() {
        "raw" => {
            let raw = body.get("raw").map(|v| value_to_string(Some(v))).unwrap_or_default();
            let lang_opt = body
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase());
            let lang = match lang_opt.as_deref() {
                Some("json") => "json".to_string(),
                Some("xml") => "xml".to_string(),
                Some("html") => "html".to_string(),
                Some("javascript") | Some("js") => "javascript".to_string(),
                Some("text") | Some("plain") => "plain".to_string(),
                _ => {
                    let t = raw.trim_start();
                    if t.starts_with('{') || t.starts_with('[') {
                        "json".to_string()
                    } else if t.starts_with('<') {
                        "xml".to_string()
                    } else {
                        "plain".to_string()
                    }
                }
            };
            spec.body_type = "raw".into();
            spec.body_raw_lang = lang;
            spec.body = raw;
        }
        "urlencoded" => {
            spec.body_type = "urlencoded".into();
            spec.body_fields = parse_postman_fields(body.get("urlencoded"), false);
            spec.body.clear();
        }
        "formdata" => {
            spec.body_type = "formData".into();
            spec.body_fields = parse_postman_fields(body.get("formdata"), true);
            spec.body.clear();
        }
        "graphql" => {
            let gql = body.get("graphql");
            let query = gql.and_then(|g| g.get("query")).map(|v| value_to_string(Some(v))).unwrap_or_default();
            let vars_text = match gql.and_then(|g| g.get("variables")) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => serde_json::to_string(other).unwrap_or_default(),
            };
            spec.body_type = "graphql".into();
            spec.body = query;
            spec.graphql_variables = vars_text;
        }
        "file" => {
            spec.body_type = "none".into();
        }
        _ => {}
    }
}

fn parse_postman_fields(arr: Option<&Value>, is_form: bool) -> Vec<BodyField> {
    let mut out = Vec::new();
    let Some(Value::Array(items)) = arr else { return out };
    for item in items {
        if item.get("disabled").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let key = item.get("key").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if key.is_empty() {
            continue;
        }
        let is_file = is_form && item.get("type").and_then(Value::as_str).map(|t| t.eq_ignore_ascii_case("file")).unwrap_or(false);
        if is_file {
            let files = match item.get("src") {
                Some(Value::String(s)) if !s.trim().is_empty() => vec![s.clone()],
                Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str()).filter(|s| !s.trim().is_empty()).map(str::to_string).collect(),
                _ => Vec::new(),
            };
            out.push(BodyField { key, value: String::new(), kind: "file".into(), files, enabled: true });
        } else {
            let value = item.get("value").map(|v| value_to_string(Some(v))).unwrap_or_default();
            out.push(BodyField { key, value, kind: "text".into(), files: Vec::new(), enabled: true });
        }
    }
    out
}

fn auth_list_value(v: &Value, name: &str) -> String {
    match v {
        Value::Array(items) => items
            .iter()
            .find(|it| {
                it.get("key")
                    .and_then(Value::as_str)
                    .map(|k| k.eq_ignore_ascii_case(name))
                    .unwrap_or(false)
            })
            .map(|it| value_to_string(it.get("value")))
            .unwrap_or_default(),
        Value::Object(map) => map.get(name).map(|x| value_to_string(Some(x))).unwrap_or_default(),
        _ => String::new(),
    }
}

fn parse_postman_auth(auth: &Value) -> AuthConfig {
    let Some(obj) = auth.as_object() else { return AuthConfig::default() };
    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
    match kind.as_str() {
        "bearer" => AuthConfig {
            kind: "bearer".into(),
            token: obj.get("bearer").map(|v| auth_list_value(v, "token")).unwrap_or_default(),
            ..Default::default()
        },
        "basic" => AuthConfig {
            kind: "basic".into(),
            username: obj.get("basic").map(|v| auth_list_value(v, "username")).unwrap_or_default(),
            password: obj.get("basic").map(|v| auth_list_value(v, "password")).unwrap_or_default(),
            ..Default::default()
        },
        "apikey" => {
            let key_name = obj.get("apikey").map(|v| auth_list_value(v, "key")).unwrap_or_default();
            let key_value = obj.get("apikey").map(|v| auth_list_value(v, "value")).unwrap_or_default();
            let location = obj.get("apikey").map(|v| auth_list_value(v, "in")).unwrap_or_default();
            AuthConfig {
                kind: "apiKey".into(),
                api_key: key_name,
                api_key_value: key_value,
                api_key_in: if location.eq_ignore_ascii_case("query") { "query".into() } else { "header".into() },
                ..Default::default()
            }
        }
        _ => AuthConfig::default(),
    }
}

// =====================================================================================
// 五、OpenAPI / Swagger 解析
// =====================================================================================

fn resolve_json_pointer<'a>(root: &'a Value, r: &str) -> Option<&'a Value> {
    let ptr = r.trim().strip_prefix("#/")?;
    let mut cur = root;
    for seg in ptr.split('/') {
        let key = seg.replace("~1", "/").replace("~0", "~");
        cur = match cur {
            Value::Object(map) => map.get(&key)?,
            Value::Array(arr) => arr.get(key.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn resolve_ref<'a>(root: &'a Value, value: &'a Value) -> Option<&'a Value> {
    let mut cur = value;
    for _ in 0..16 {
        let Some(r) = cur.get("$ref").and_then(Value::as_str) else {
            return Some(cur);
        };
        cur = resolve_json_pointer(root, r)?;
    }
    Some(cur)
}

fn schema_type(schema: &Value) -> Option<String> {
    match schema.get("type") {
        Some(Value::String(s)) => Some(s.trim().to_ascii_lowercase()),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str())
            .find(|s| !s.eq_ignore_ascii_case("null"))
            .map(|s| s.to_ascii_lowercase()),
        _ => None,
    }
}

pub(crate) fn schema_example_value(root: &Value, schema: &Value, depth: usize, ref_stack: &mut Vec<String>) -> Option<Value> {
    if depth > 10 {
        return None;
    }
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        if ref_stack.iter().any(|s| s == r) {
            return None;
        }
        ref_stack.push(r.to_string());
        let res = resolve_json_pointer(root, r).and_then(|t| schema_example_value(root, t, depth + 1, ref_stack));
        ref_stack.pop();
        return res;
    }
    if let Some(v) = schema.get("example") {
        if !v.is_null() {
            return Some(v.clone());
        }
    }
    if let Some(v) = schema.get("default") {
        return Some(v.clone());
    }
    if let Some(en) = schema.get("enum").and_then(Value::as_array) {
        if let Some(v) = en.first() {
            return Some(v.clone());
        }
    }
    if let Some(arr) = schema.get("allOf").and_then(Value::as_array) {
        let mut merged = Map::new();
        for sub in arr {
            if let Some(Value::Object(m)) = schema_example_value(root, sub, depth + 1, ref_stack) {
                for (k, v) in m {
                    merged.insert(k, v);
                }
            }
        }
        if !merged.is_empty() {
            return Some(Value::Object(merged));
        }
    }
    for comb in ["oneOf", "anyOf"] {
        if let Some(first) = schema.get(comb).and_then(Value::as_array).and_then(|a| a.first()) {
            if let Some(v) = schema_example_value(root, first, depth + 1, ref_stack) {
                return Some(v);
            }
        }
    }
    let ty = schema_type(schema);
    let has_props = schema.get("properties").and_then(Value::as_object).is_some();
    let effective = ty.as_deref().or(if has_props {
        Some("object")
    } else if schema.get("items").is_some() {
        Some("array")
    } else {
        None
    });
    match effective {
        Some("object") => {
            let mut map = Map::new();
            if let Some(props) = schema.get("properties").and_then(Value::as_object) {
                for (k, prop) in props {
                    let v = schema_example_value(root, prop, depth + 1, ref_stack).unwrap_or(Value::Null);
                    map.insert(k.clone(), v);
                }
            }
            Some(Value::Object(map))
        }
        Some("array") => {
            let item = schema
                .get("items")
                .and_then(|it| schema_example_value(root, it, depth + 1, ref_stack))
                .unwrap_or(Value::Null);
            Some(Value::Array(vec![item]))
        }
        Some("string") => Some(Value::String(String::new())),
        Some("integer") | Some("number") => Some(json!(0)),
        Some("boolean") => Some(json!(false)),
        Some("null") => Some(Value::Null),
        _ => Some(Value::Object(Map::new())),
    }
}

fn scalar_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn param_example_string(root: &Value, param: &Value) -> String {
    if let Some(v) = param.get("example") {
        if !v.is_null() {
            return scalar_to_string(v);
        }
    }
    if let Some(examples) = param.get("examples").and_then(Value::as_object) {
        if let Some(first) = examples.values().next() {
            let first = resolve_ref(root, first).unwrap_or(first);
            if let Some(v) = first.get("value") {
                return scalar_to_string(v);
            }
        }
    }
    if let Some(schema) = param.get("schema") {
        if let Some(sv) = schema_example_value(root, schema, 0, &mut Vec::new()) {
            return scalar_to_string(&sv);
        }
    }
    if let Some(v) = param.get("default") {
        return scalar_to_string(v);
    }
    if let Some(first) = param.get("enum").and_then(Value::as_array).and_then(|a| a.first()) {
        return scalar_to_string(first);
    }
    String::new()
}

fn pick_json_content_key(content: &Map<String, Value>) -> Option<String> {
    if content.contains_key("application/json") {
        return Some("application/json".to_string());
    }
    for k in content.keys() {
        if k.to_ascii_lowercase().contains("json") {
            return Some(k.clone());
        }
    }
    None
}

fn media_example_value(root: &Value, media: &Value) -> Option<Value> {
    if let Some(v) = media.get("example") {
        if !v.is_null() {
            return Some(v.clone());
        }
    }
    if let Some(examples) = media.get("examples").and_then(Value::as_object) {
        for (_, ex) in examples {
            let ex = resolve_ref(root, ex).unwrap_or(ex);
            if let Some(v) = ex.get("value") {
                if !v.is_null() {
                    return Some(v.clone());
                }
            }
        }
    }
    if let Some(schema) = media.get("schema") {
        if let Some(v) = schema_example_value(root, schema, 0, &mut Vec::new()) {
            return Some(v);
        }
    }
    None
}

fn form_fields_from_schema(root: &Value, media: &Value) -> Vec<BodyField> {
    let mut out = Vec::new();
    let Some(schema_raw) = media.get("schema") else { return out };
    let Some(schema) = resolve_ref(root, schema_raw) else { return out };
    let Some(props) = schema.get("properties").and_then(Value::as_object) else { return out };
    for (name, prop_raw) in props {
        let prop = resolve_ref(root, prop_raw).unwrap_or(prop_raw);
        let val = schema_example_value(root, prop_raw, 0, &mut Vec::new()).unwrap_or(Value::Null);
        let kind = if prop.get("format").and_then(Value::as_str) == Some("binary")
            || prop.get("type").and_then(Value::as_str) == Some("file")
        {
            "file"
        } else {
            "text"
        };
        let value = if kind == "file" { String::new() } else { scalar_to_string(&val) };
        out.push(BodyField {
            key: name.clone(),
            value,
            kind: kind.into(),
            files: Vec::new(),
            enabled: true,
        });
    }
    out
}

fn parse_openapi(root: &Value, project_id: &str, now: i64, is_apifox: bool) -> PulseResult<ImportBundle> {
    let Some(obj) = root.as_object() else {
        if is_apifox {
            return Err(PulseError::BadInput("仅支持 Apifox 导出的 OpenAPI/JSON 格式".into()));
        }
        return Err(PulseError::BadInput("OpenAPI 文档格式无效：根节点应为 JSON 对象".into()));
    };
    let has_openapi = obj.contains_key("openapi");
    let has_swagger = obj.contains_key("swagger");
    if !has_openapi && !has_swagger {
        if is_apifox {
            return Err(PulseError::BadInput("仅支持 Apifox 导出的 OpenAPI/JSON 格式".into()));
        }
        return Err(PulseError::BadInput("不是有效的 OpenAPI/Swagger 文档：缺少 openapi 或 swagger 字段".into()));
    }
    let is_swagger2 = has_swagger
        && obj.get("swagger").and_then(Value::as_str).map(|s| s.trim().starts_with('2')).unwrap_or(has_swagger);

    let mut bundle = ImportBundle::default();

    // baseUrl
    let base_url_raw = if is_swagger2 {
        let host = obj.get("host").and_then(Value::as_str).unwrap_or("").trim();
        let base_path = obj.get("basePath").and_then(Value::as_str).unwrap_or("").trim();
        let scheme = obj
            .get("schemes")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .unwrap_or("https");
        if host.is_empty() {
            String::new()
        } else {
            format!("{}://{}{}", scheme, host, base_path.trim_end_matches('/'))
        }
    } else {
        match obj.get("servers").and_then(Value::as_array).and_then(|a| a.first()) {
            Some(server) => {
                let mut resolved = server.get("url").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if let Some(vars_obj) = server.get("variables").and_then(Value::as_object) {
                    for (name, def) in vars_obj {
                        if let Some(dv) = def.get("default") {
                            resolved = resolved.replace(&format!("{{{name}}}"), &value_to_string(Some(dv)));
                        }
                    }
                }
                resolved
            }
            None => String::new(),
        }
    };
    let base_url = if base_url_raw.trim().is_empty() {
        "http://localhost".to_string()
    } else {
        base_url_raw.trim().trim_end_matches('/').to_string()
    };
    bundle.add_variable("baseUrl", &base_url);

    if let Some(paths) = obj.get("paths").and_then(Value::as_object) {
        for (path, path_item) in paths {
            let Some(path_obj) = path_item.as_object() else { continue };
            let path_level_params: Vec<Value> = path_obj
                .get("parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for method_key in ["get", "post", "put", "delete", "patch", "head", "options", "trace"] {
                let Some(op) = path_obj.get(method_key).and_then(Value::as_object) else { continue };
                let op_val = Value::Object(op.clone());
                let mut spec = build_openapi_operation(
                    root,
                    path,
                    &method_key.to_ascii_uppercase(),
                    &op_val,
                    &path_level_params,
                    project_id,
                    now,
                    is_swagger2,
                );
                let tags: Vec<String> = op
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let folder_key = tags.first().map(|first_tag| {
                    match bundle
                        .folders
                        .iter()
                        .find(|f| f.parent.is_none() && f.name == *first_tag)
                        .map(|f| f.key.clone())
                    {
                        Some(k) => k,
                        None => bundle.add_folder(first_tag, None),
                    }
                });
                spec.tags = tags;
                let examples = build_openapi_examples(root, &op_val);
                bundle.interfaces.push(BundleInterface { folder: folder_key, spec, examples });
            }
        }
    }
    Ok(bundle)
}

fn openapi_param_type(root: &Value, p: &Value) -> String {
    let schema_src = p.get("schema").or_else(|| if p.get("type").is_some() { Some(p) } else { None });
    let resolved: &Value = schema_src.and_then(|s| resolve_ref(root, s)).unwrap_or(p);
    let t = resolved.get("type").and_then(Value::as_str).unwrap_or("string").trim().to_ascii_lowercase();
    match t.as_str() {
        "integer" | "int" | "int32" | "int64" | "long" => "integer".into(),
        "number" | "float" | "double" => "number".into(),
        "boolean" | "bool" => "boolean".into(),
        "array" => "array".into(),
        "object" => "object".into(),
        _ => "string".into(),
    }
}

fn build_openapi_operation(
    root: &Value,
    path: &str,
    method: &str,
    op: &Value,
    path_params: &[Value],
    project_id: &str,
    now: i64,
    is_swagger2: bool,
) -> ApiSpec {
    let normalized_path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let url = format!("{{{{baseUrl}}}}{normalized_path}");
    let summary = op.get("summary").and_then(Value::as_str).unwrap_or("").trim();
    let op_id = op.get("operationId").and_then(Value::as_str).unwrap_or("").trim();
    let name = if !summary.is_empty() {
        summary.to_string()
    } else if !op_id.is_empty() {
        op_id.to_string()
    } else {
        format!("{method} {normalized_path}")
    };
    let description = op.get("description").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let deprecated = op.get("deprecated").and_then(Value::as_bool).unwrap_or(false);

    // 合并 path 级 + operation 级参数，按 (name, in) 去重（operation 覆盖 path 级）
    let mut merged: Vec<(String, String, Value)> = Vec::new();
    let candidates: Vec<&Value> = path_params
        .iter()
        .chain(op.get("parameters").and_then(Value::as_array).map(|a| a.iter()).unwrap_or_default())
        .collect();
    for raw in candidates {
        let Some(p) = resolve_ref(root, raw) else { continue };
        let pname = p.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let loc = p.get("in").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
        if pname.is_empty() || loc.is_empty() {
            continue;
        }
        if let Some(entry) = merged.iter_mut().find(|(n, l, _)| *n == pname && *l == loc) {
            entry.2 = p.clone();
        } else {
            merged.push((pname, loc, p.clone()));
        }
    }

    let mut params: Vec<KV> = Vec::new();
    let mut headers: Vec<KV> = Vec::new();
    let mut design_query: Vec<ApiDesignParam> = Vec::new();
    let mut design_headers: Vec<ApiDesignParam> = Vec::new();
    let mut design_path: Vec<ApiDesignParam> = Vec::new();
    let mut swagger_form_fields: Vec<BodyField> = Vec::new();
    let mut swagger_body_schema: Option<Value> = None;
    let mut swagger_has_form = false;
    let mut imported_body_schema: Option<String> = None;
    for (pname, loc, p) in &merged {
        let param_type = openapi_param_type(root, p);
        let required = p.get("required").and_then(Value::as_bool).unwrap_or(false);
        match loc.as_str() {
            "query" => {
                let value = param_example_string(root, p);
                let desc = p.get("description").and_then(Value::as_str).unwrap_or("").to_string();
                design_query.push(ApiDesignParam {
                    key: pname.clone(),
                    param_type,
                    required,
                    example: value.clone(),
                    description: desc.clone(),
                    enabled: true,
                });
                params.push(KV { key: pname.clone(), value, description: desc, enabled: true, secret: false });
            }
            "header" => {
                let value = param_example_string(root, p);
                let desc = p.get("description").and_then(Value::as_str).unwrap_or("").to_string();
                design_headers.push(ApiDesignParam {
                    key: pname.clone(),
                    param_type,
                    required,
                    example: value.clone(),
                    description: desc.clone(),
                    enabled: true,
                });
                headers.push(KV { key: pname.clone(), value, description: desc, enabled: true, secret: false });
            }
            "path" => {
                let desc = p.get("description").and_then(Value::as_str).unwrap_or("").to_string();
                design_path.push(ApiDesignParam {
                    key: pname.clone(),
                    param_type,
                    required: true,
                    example: param_example_string(root, p),
                    description: desc,
                    enabled: true,
                });
            }
            "body" if is_swagger2 => {
                swagger_body_schema = p.get("schema").cloned();
                if let Some(schema) = &swagger_body_schema {
                    let resolved = resolve_schema_for_import(root, schema, 0, &mut HashSet::new());
                    if !resolved.is_null() {
                        imported_body_schema = serde_json::to_string_pretty(&resolved).ok();
                    }
                }
            }
            "formdata" if is_swagger2 => {
                swagger_has_form = true;
                let is_file = p.get("type").and_then(Value::as_str) == Some("file");
                let value = if is_file { String::new() } else { param_example_string(root, p) };
                swagger_form_fields.push(BodyField {
                    key: pname.clone(),
                    value,
                    kind: if is_file { "file".into() } else { "text".into() },
                    files: Vec::new(),
                    enabled: true,
                });
            }
            // path 参数：保留路径中的 {name} 占位符；cookie 忽略
            _ => {}
        }
    }

    let mut body_type = "none".to_string();
    let mut body_raw_lang = String::new();
    let mut body = String::new();
    let mut body_fields: Vec<BodyField> = Vec::new();
    let mut graphql_variables = String::new();

    if is_swagger2 {
        if swagger_has_form {
            let consumes = op
                .get("consumes")
                .and_then(Value::as_array)
                .or_else(|| root.get("consumes").and_then(Value::as_array));
            let is_multipart = consumes
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str())
                        .any(|s| s.to_ascii_lowercase().contains("multipart/form-data"))
                })
                .unwrap_or(false);
            body_type = if is_multipart { "formData".into() } else { "urlencoded".into() };
            body_fields = swagger_form_fields;
        } else if let Some(schema) = &swagger_body_schema {
            let example = schema_example_value(root, schema, 0, &mut Vec::new()).unwrap_or_else(|| json!({}));
            body_type = "raw".into();
            body_raw_lang = "json".into();
            body = serde_json::to_string_pretty(&example).unwrap_or_else(|_| "{}".into());
        }
    } else if let Some(rb_raw) = op.get("requestBody") {
        if let Some(rb) = resolve_ref(root, rb_raw) {
            if let Some(content) = rb.get("content").and_then(Value::as_object) {
                let json_key = pick_json_content_key(content);
                let form_url_key = content
                    .keys()
                    .find(|k| k.to_ascii_lowercase().contains("x-www-form-urlencoded"))
                    .cloned();
                let multipart_key = content
                    .keys()
                    .find(|k| k.to_ascii_lowercase().contains("multipart/form-data"))
                    .cloned();
                if let Some(key) = json_key {
                    let media = &content[&key];
                    // 请求体 JSON Schema 一并导入到接口设计字段树（解析 $ref）
                    if let Some(raw_schema) = media.get("schema") {
                        let resolved = resolve_schema_for_import(root, raw_schema, 0, &mut HashSet::new());
                        if !resolved.is_null() {
                            imported_body_schema = serde_json::to_string_pretty(&resolved).ok();
                        }
                    }
                    let example = media_example_value(root, media).unwrap_or_else(|| json!({}));
                    // 识别 Pulse 导出的 GraphQL 形态：{"query": "...", "variables": {...}}
                    let gql = match &example {
                        Value::Object(obj) => {
                            let allowed = obj
                                .keys()
                                .all(|k| matches!(k.as_str(), "query" | "variables" | "operationName"));
                            obj.get("query").and_then(Value::as_str).filter(|_| allowed).map(|q| {
                                (
                                    q.to_string(),
                                    obj.get("variables")
                                        .filter(|v| !v.is_null())
                                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                                        .unwrap_or_default(),
                                )
                            })
                        }
                        _ => None,
                    };
                    if let Some((query, vars)) = gql {
                        body_type = "graphql".into();
                        body = query;
                        graphql_variables = vars;
                    } else {
                        body_type = "raw".into();
                        body_raw_lang = "json".into();
                        body = serde_json::to_string_pretty(&example).unwrap_or_else(|_| "{}".into());
                    }
                } else if let Some(key) = form_url_key {
                    body_type = "urlencoded".into();
                    body_fields = form_fields_from_schema(root, &content[&key]);
                } else if let Some(key) = multipart_key {
                    body_type = "formData".into();
                    body_fields = form_fields_from_schema(root, &content[&key]);
                } else if let Some((key, media)) = content.iter().next() {
                    let lower = key.to_ascii_lowercase();
                    body_type = "raw".into();
                    body_raw_lang = if lower.contains("xml") {
                        "xml".into()
                    } else if lower.contains("html") {
                        "html".into()
                    } else {
                        "plain".into()
                    };
                    body = match media.get("example") {
                        Some(v) => scalar_to_string(v),
                        None => {
                            let example = media_example_value(root, media).unwrap_or_else(|| json!({}));
                            serde_json::to_string_pretty(&example).unwrap_or_default()
                        }
                    };
                }
            }
        }
    }

    let mut spec = new_spec(project_id, now);
    spec.name = name;
    spec.method = method.to_string();
    spec.url = url;
    spec.params = params;
    spec.headers = headers;
    spec.body_type = body_type;
    spec.body = body;
    spec.body_raw_lang = body_raw_lang;
    spec.body_fields = body_fields;
    spec.graphql_variables = graphql_variables;
    spec.description = description;
    if deprecated {
        spec.status = "deprecated".into();
    }
    // 接口设计参数结构（类型 / 必填 / 示例 / 说明）与请求体 JSON Schema
    spec.design_params.query = design_query;
    spec.design_params.headers = design_headers;
    spec.design_params.path = design_path;
    if let Some(schema_text) = imported_body_schema {
        if !schema_text.trim().is_empty() {
            spec.design_params.body_schema = schema_text;
        }
    }
    spec
}

fn build_openapi_examples(root: &Value, op: &Value) -> Vec<BundleExample> {
    let mut out = Vec::new();
    let Some(responses) = op.get("responses").and_then(Value::as_object) else {
        return out;
    };
    let mut codes: Vec<(i64, &Value)> = Vec::new();
    for (k, v) in responses {
        let lower = k.trim().to_ascii_lowercase();
        let code: Option<i64> = if lower.len() == 3 && lower.chars().all(|c| c.is_ascii_digit()) {
            lower.parse::<i64>().ok()
        } else if lower == "2xx" {
            Some(200)
        } else {
            None
        };
        // 导入全部 HTTP 状态码的参考响应（200 成功 + 4xx/5xx 错误响应），而不只取 2xx
        if let Some(c) = code {
            if (100..=599).contains(&c) {
                codes.push((c, v));
            }
        }
    }
    codes.sort_by_key(|(c, _)| *c);
    for (code, resp_raw) in codes {
        let Some(resp) = resolve_ref(root, resp_raw) else { continue };
        let desc = resp.get("description").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let mut body_opt: Option<String> = None;
        let mut content_type = "application/json".to_string();
        let mut schema_opt: Option<String> = None;

        // 记录响应结构 Schema：Swagger 2 在 response.schema；OpenAPI 3 在 content.<ct>.schema
        if let Some(schema) = resp.get("schema") {
            let resolved = resolve_schema_for_import(root, schema, 0, &mut HashSet::new());
            if !resolved.is_null() {
                schema_opt = serde_json::to_string_pretty(&resolved).ok();
            }
        }
        if let Some(content) = resp.get("content").and_then(Value::as_object) {
            if let Some(key) = pick_json_content_key(content) {
                let media = &content[&key];
                if let Some(raw_schema) = media.get("schema") {
                    let resolved = resolve_schema_for_import(root, raw_schema, 0, &mut HashSet::new());
                    if !resolved.is_null() {
                        schema_opt = serde_json::to_string_pretty(&resolved).ok();
                    }
                }
                if let Some(v) = media_example_value(root, media) {
                    body_opt = Some(serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()));
                    content_type = key;
                }
            }
        }
        if body_opt.is_none() {
            if let Some(examples) = resp.get("examples").and_then(Value::as_object) {
                let pick = examples
                    .get("application/json")
                    .or_else(|| examples.iter().find(|(k, _)| k.to_ascii_lowercase().contains("json")).map(|(_, v)| v))
                    .or_else(|| examples.values().next());
                if let Some(v) = pick {
                    body_opt = Some(serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()));
                    content_type = "application/json".into();
                }
            }
        }
        if body_opt.is_none() {
            if let Some(schema) = resp.get("schema") {
                if let Some(v) = schema_example_value(root, schema, 0, &mut Vec::new()) {
                    body_opt = Some(serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()));
                }
            }
        }
        if let Some(body) = body_opt {
            let name = if desc.is_empty() { format!("响应 {code}") } else { desc };
            out.push(BundleExample {
                name,
                status_code: code,
                content_type,
                body,
                schema_json: schema_opt.unwrap_or_default(),
            });
        }
    }
    out
}

// =====================================================================================
// 六、YApi 解析
// =====================================================================================

fn parse_yapi(root: &Value, project_id: &str, now: i64) -> PulseResult<ImportBundle> {
    let categories: Vec<&Value> = if let Some(arr) = root.as_array() {
        arr.iter().collect()
    } else if let Some(data) = root.get("data").and_then(Value::as_array) {
        data.iter().collect()
    } else {
        return Err(PulseError::BadInput(
            "无法识别的 YApi 数据格式：应为分类数组或包含 data 数组的对象".into(),
        ));
    };
    let mut bundle = ImportBundle::default();
    for cat in categories {
        let Some(cat_obj) = cat.as_object() else { continue };
        let cat_name = cat_obj.get("name").and_then(Value::as_str).unwrap_or("").trim();
        let list: Vec<&Value> = cat_obj
            .get("list")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        if list.is_empty() {
            continue;
        }
        let folder_key = bundle.add_folder(if cat_name.is_empty() { "未命名分类" } else { cat_name }, None);
        for item in list {
            let Some(obj) = item.as_object() else { continue };
            let title = obj.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let method = obj.get("method").and_then(Value::as_str).unwrap_or("GET").trim().to_ascii_uppercase();
            let method = if method.is_empty() { "GET".to_string() } else { method };
            let raw_path = obj.get("path").and_then(Value::as_str).unwrap_or("/").trim().to_string();
            let path = if raw_path.is_empty() {
                "/".to_string()
            } else if raw_path.contains("://") {
                raw_path.clone()
            } else if raw_path.starts_with('/') {
                raw_path.clone()
            } else {
                format!("/{raw_path}")
            };
            let url = if path.contains("://") {
                path.clone()
            } else {
                format!("http://localhost{path}")
            };

            let mut headers: Vec<KV> = Vec::new();
            for h in obj.get("req_headers").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                let key = h.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if key.is_empty() {
                    continue;
                }
                let value = if h.get("value").is_some() {
                    value_to_string(h.get("value"))
                } else {
                    value_to_string(h.get("example"))
                };
                let desc = h.get("desc").and_then(Value::as_str).unwrap_or("").to_string();
                headers.push(KV { key, value, description: desc, enabled: true, secret: false });
            }

            let mut params: Vec<KV> = Vec::new();
            for q in obj.get("req_query").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                let key = q.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if key.is_empty() {
                    continue;
                }
                let example = q.get("example").map(|v| value_to_string(Some(v))).unwrap_or_default();
                let value = if !example.is_empty() {
                    example
                } else {
                    q.get("value").map(|v| value_to_string(Some(v))).unwrap_or_default()
                };
                let desc = q.get("desc").and_then(Value::as_str).unwrap_or("").to_string();
                params.push(KV { key, value, description: desc, enabled: true, secret: false });
            }

            let body_type_raw = obj.get("req_body_type").and_then(Value::as_str).unwrap_or("").trim().to_ascii_lowercase();
            let body_other = obj.get("req_body_other").map(|v| value_to_string(Some(v))).unwrap_or_default();
            let mut body_type = "none".to_string();
            let mut body_raw_lang = String::new();
            let mut body = String::new();
            let mut body_fields: Vec<BodyField> = Vec::new();
            match body_type_raw.as_str() {
                "json" => {
                    if !body_other.trim().is_empty() {
                        body_type = "raw".into();
                        body_raw_lang = "json".into();
                        body = body_other;
                    }
                }
                "raw" => {
                    if !body_other.trim().is_empty() {
                        body_type = "raw".into();
                        body_raw_lang = "plain".into();
                        body = body_other;
                    }
                }
                "form" => {
                    let mut fields = Vec::new();
                    for f in obj.get("req_body_form").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                        let key = f.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                        if key.is_empty() {
                            continue;
                        }
                        let ftype = f.get("type").and_then(Value::as_str).unwrap_or("text").trim().to_ascii_lowercase();
                        let is_file = ftype == "file";
                        let example = f.get("example").map(|v| value_to_string(Some(v))).unwrap_or_default();
                        let value = if is_file {
                            String::new()
                        } else if !example.is_empty() {
                            example
                        } else {
                            f.get("value").map(|v| value_to_string(Some(v))).unwrap_or_default()
                        };
                        fields.push(BodyField {
                            key,
                            value,
                            kind: if is_file { "file".into() } else { "text".into() },
                            files: Vec::new(),
                            enabled: true,
                        });
                    }
                    if !fields.is_empty() {
                        body_type = "formData".into();
                        body_fields = fields;
                    }
                }
                _ => {}
            }

            let res_body = obj.get("res_body").map(|v| value_to_string(Some(v))).unwrap_or_default();
            let mut examples = Vec::new();
            if !res_body.trim().is_empty() {
                let content_type = if serde_json::from_str::<Value>(&res_body).is_ok() {
                    "application/json"
                } else {
                    "text/plain"
                };
                examples.push(BundleExample {
                    name: "响应示例".into(),
                    status_code: 200,
                    content_type: content_type.into(),
                    body: res_body,
                    schema_json: String::new(),
                });
            }

            let name = if title.is_empty() {
                format!("{method} {}", normalize_path(&url))
            } else {
                title
            };
            let description = obj.get("desc").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let mut spec = new_spec(project_id, now);
            spec.name = name;
            spec.method = method;
            spec.url = url;
            spec.params = params;
            spec.headers = headers;
            spec.body_type = body_type;
            spec.body = body;
            spec.body_raw_lang = body_raw_lang;
            spec.body_fields = body_fields;
            spec.description = description;
            bundle.interfaces.push(BundleInterface {
                folder: Some(folder_key.clone()),
                spec,
                examples,
            });
        }
    }
    Ok(bundle)
}

// =====================================================================================
// 七、导出：数据收集
// =====================================================================================

struct ExportData {
    project: Project,
    folders: Vec<Folder>,
    interfaces: Vec<ApiSpec>,
    global_vars: Vec<Variable>,
    data_models: Vec<DataModel>,
    common_responses: Vec<CommonResponse>,
    examples: HashMap<String, Vec<ResponseExample>>,
}

fn load_export_data(conn: &Connection, project_id: &str) -> PulseResult<ExportData> {
    let project = db::get_project(conn, project_id)?;
    let folders = db::list_folders(conn, project_id)?;
    let interfaces = db::list_interfaces(conn, project_id)?;
    let global_vars: Vec<Variable> = vars::list_variables(conn, project_id)?
        .into_iter()
        .filter(|v| v.scope == "global")
        .collect();
    let data_models = docs_c::list_data_models(conn, project_id)?;
    let common_responses = docs_c::list_common_responses(conn, project_id)?;
    let mut examples: HashMap<String, Vec<ResponseExample>> = HashMap::new();
    for spec in &interfaces {
        if let Ok(list) = docs_c::list_response_examples(conn, &spec.id) {
            if !list.is_empty() {
                examples.insert(spec.id.clone(), list);
            }
        }
    }
    Ok(ExportData { project, folders, interfaces, global_vars, data_models, common_responses, examples })
}

/// 导出范围：全部 / 指定目录（含子目录）/ 指定接口列表。
#[derive(Debug, Clone, Default)]
pub struct ExportScope {
    pub folder_id: Option<String>,
    pub interface_ids: Option<Vec<String>>,
}

/// format: "openapi" | "openapi-yaml" | "postman" | "markdown" | "html"；返回生成的文件内容。
#[allow(dead_code)]
pub fn export_data(conn: &Connection, project_id: &str, format: &str) -> PulseResult<String> {
    export_data_scoped(conn, project_id, format, &ExportScope::default())
}

/// 带范围过滤的导出：按目录（含子目录）或接口 ID 列表选择性导出。
pub fn export_data_scoped(
    conn: &Connection,
    project_id: &str,
    format: &str,
    scope: &ExportScope,
) -> PulseResult<String> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    let fmt_raw = format.trim();
    let fmt = fmt_raw.to_ascii_lowercase();
    if !matches!(fmt.as_str(), "openapi" | "openapi-yaml" | "postman" | "markdown" | "html") {
        return Err(PulseError::BadInput(format!("不支持的导出格式：{fmt_raw}")));
    }
    let mut data = load_export_data(conn, project_id)?;
    apply_export_scope(&mut data, scope);
    match fmt.as_str() {
        "openapi" => export_openapi(&data, false),
        "openapi-yaml" => export_openapi(&data, true),
        "postman" => export_postman(&data),
        "markdown" => Ok(export_markdown(&data)),
        "html" => Ok(export_html(&data)),
        _ => unreachable!(),
    }
}

fn apply_export_scope(data: &mut ExportData, scope: &ExportScope) {
    if let Some(ids) = &scope.interface_ids {
        if !ids.is_empty() {
            let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
            data.interfaces.retain(|s| set.contains(s.id.as_str()));
            return;
        }
    }
    if let Some(fid) = scope.folder_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        // 目录过滤包含全部子孙目录
        let mut keep: HashSet<String> = HashSet::new();
        keep.insert(fid.to_string());
        let mut changed = true;
        while changed {
            changed = false;
            for f in &data.folders {
                if let Some(pid) = &f.parent_id {
                    if keep.contains(pid) && !keep.contains(&f.id) {
                        keep.insert(f.id.clone());
                        changed = true;
                    }
                }
            }
        }
        data.interfaces.retain(|s| s.folder_id.as_deref().map(|x| keep.contains(x)).unwrap_or(false));
    }
}

// =====================================================================================
// 八、导出：OpenAPI 3.0.3
// =====================================================================================

fn raw_lang_for_spec(spec: &ApiSpec) -> &'static str {
    match spec.body_type.as_str() {
        "json" => return "json",
        "text" => return "plain",
        _ => {}
    }
    match spec.body_raw_lang.trim().to_ascii_lowercase().as_str() {
        "json" | "" => "json",
        "xml" => "xml",
        "html" => "html",
        "javascript" | "js" => "javascript",
        _ => "plain",
    }
}

fn sanitize_operation_id(id: &str, idx: usize) -> String {
    let mut out = String::new();
    for ch in id.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        format!("op_{idx}")
    } else {
        out
    }
}

fn json_example_from_body(text: &str, lang: &str) -> Value {
    if lang == "json" || lang.is_empty() {
        serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_string()))
    } else {
        Value::String(text.to_string())
    }
}

fn example_value_for_content_type(body: &str, content_type: &str) -> Value {
    let ct = content_type.trim().to_ascii_lowercase();
    if ct.is_empty() || ct.contains("json") {
        serde_json::from_str::<Value>(body).unwrap_or_else(|_| Value::String(body.to_string()))
    } else {
        Value::String(body.to_string())
    }
}

/// 去掉 Schema 中的 Pulse 内部模型引用注解（用于 components.schemas 的模型本体导出）。
fn strip_model_annotations(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if k == "x-pulse-model-ref" || k == "x-pulse-model-name" {
                    continue;
                }
                out.insert(k.clone(), strip_model_annotations(v));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(strip_model_annotations).collect()),
        other => other.clone(),
    }
}

fn build_openapi_request_body(spec: &ApiSpec, model_names: &HashMap<String, String>) -> Option<Value> {
    match spec.body_type.as_str() {
        "raw" | "json" | "text" => {
            let design_schema = serde_json::from_str::<Value>(spec.design_params.body_schema.trim())
                .ok()
                .filter(|v| v.is_object());
            if spec.body.is_empty() && design_schema.is_none() {
                return None;
            }
            let lang = raw_lang_for_spec(spec);
            let ct = match lang {
                "json" => "application/json",
                "xml" => "application/xml",
                "html" => "text/html",
                "javascript" => "application/javascript",
                _ => "text/plain",
            };
            let example = json_example_from_body(&spec.body, lang);
            let schema = match design_schema {
                Some(s) => schema_with_model_refs(&s, model_names),
                None => match &example {
                    Value::Object(_) => json!({"type": "object"}),
                    Value::Array(_) => json!({"type": "array"}),
                    Value::Number(n) if n.is_i64() || n.is_u64() => json!({"type": "integer"}),
                    Value::Number(_) => json!({"type": "number"}),
                    Value::Bool(_) => json!({"type": "boolean"}),
                    _ => json!({"type": "string"}),
                },
            };
            let mut media = Map::new();
            media.insert("schema".into(), schema);
            if !spec.body.is_empty() {
                media.insert("example".into(), example);
            }
            let mut content = Map::new();
            content.insert(ct.to_string(), Value::Object(media));
            Some(json!({"content": Value::Object(content)}))
        }
        "urlencoded" | "formData" => {
            let mut props = Map::new();
            for f in &spec.body_fields {
                let key = f.key.trim();
                if key.is_empty() || !f.enabled {
                    continue;
                }
                if f.kind == "file" {
                    props.insert(key.to_string(), json!({"type": "string", "format": "binary"}));
                } else {
                    props.insert(key.to_string(), json!({"type": "string", "example": f.value}));
                }
            }
            if props.is_empty() {
                return None;
            }
            let ct = if spec.body_type == "formData" {
                "multipart/form-data"
            } else {
                "application/x-www-form-urlencoded"
            };
            let mut content = Map::new();
            content.insert(
                ct.to_string(),
                json!({"schema": {"type": "object", "properties": Value::Object(props)}}),
            );
            Some(json!({"content": Value::Object(content)}))
        }
        "graphql" => {
            let vars: Value = serde_json::from_str(spec.graphql_variables.trim()).unwrap_or_else(|_| json!({}));
            let mut content = Map::new();
            content.insert(
                "application/json".to_string(),
                json!({"example": {"query": spec.body, "variables": vars}}),
            );
            Some(json!({"content": Value::Object(content)}))
        }
        "binary" => {
            let mut content = Map::new();
            content.insert(
                "application/octet-stream".to_string(),
                json!({"schema": {"type": "string", "format": "binary"}}),
            );
            Some(json!({"content": Value::Object(content)}))
        }
        _ => None,
    }
}

fn openapi_schema_type(param_type: &str) -> Value {
    match param_type.trim().to_ascii_lowercase().as_str() {
        "integer" => json!({"type": "integer"}),
        "number" => json!({"type": "number"}),
        "boolean" => json!({"type": "boolean"}),
        "array" => json!({"type": "array", "items": {"type": "string"}}),
        "object" => json!({"type": "object"}),
        _ => json!({"type": "string"}),
    }
}

fn model_id_name_map(data: &ExportData) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    for model in &data.data_models {
        if model.id.trim().is_empty() {
            continue;
        }
        let base = if model.name.trim().is_empty() {
            "Schema".to_string()
        } else {
            model.name.trim().to_string()
        };
        let mut name = base.clone();
        let mut n = 2;
        while used.contains(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        used.insert(name.clone());
        names.insert(model.id.clone(), name);
    }
    names
}

fn build_openapi_export_operation(data: &ExportData, spec: &ApiSpec, model_names: &HashMap<String, String>) -> Value {
    let path = normalize_path(&spec.url);
    let mut op = Map::new();
    let idx = data.interfaces.iter().position(|s| s.id == spec.id).unwrap_or(0);
    op.insert("operationId".into(), json!(sanitize_operation_id(&spec.id, idx)));
    op.insert("summary".into(), json!(spec.name));
    if !spec.description.trim().is_empty() {
        op.insert("description".into(), json!(spec.description));
    }
    if spec.status.trim() == "deprecated" {
        op.insert("deprecated".into(), json!(true));
    }
    let mut op_tags: Vec<String> = spec.tags.clone();
    if op_tags.is_empty() {
        if let Some(folder_id) = spec.folder_id.as_deref() {
            if let Some(f) = data.folders.iter().find(|f| f.id == folder_id) {
                op_tags.push(f.name.clone());
            }
        }
    }
    if !op_tags.is_empty() {
        op.insert("tags".into(), json!(op_tags));
    }
    if !spec.status.trim().is_empty() && spec.status.trim() != "deprecated" {
        op.insert("x-pulse-status".into(), json!(spec.status.trim()));
    }
    if !spec.owner.trim().is_empty() {
        op.insert("x-pulse-owner".into(), json!(spec.owner.trim()));
    }

    let mut parameters: Vec<Value> = Vec::new();
    // --- Query 参数（运行参数 + 设计参数合并：优先保留运行值与设计类型/必填/说明） ---
    let mut seen_query: HashSet<String> = HashSet::new();
    for kv in &spec.params {
        let key = kv.key.trim();
        if key.is_empty() || !kv.enabled || !seen_query.insert(key.to_string()) {
            continue;
        }
        let dp = spec.design_params.query.iter().find(|p| p.key.trim() == key && p.enabled);
        let mut p = Map::new();
        p.insert("name".into(), json!(key));
        p.insert("in".into(), json!("query"));
        let desc = if !kv.description.trim().is_empty() {
            kv.description.trim().to_string()
        } else {
            dp.map(|d| d.description.trim().to_string()).unwrap_or_default()
        };
        if !desc.is_empty() {
            p.insert("description".into(), json!(desc));
        }
        if dp.map(|d| d.required).unwrap_or(false) {
            p.insert("required".into(), json!(true));
        }
        let example = if !kv.value.trim().is_empty() {
            kv.value.clone()
        } else {
            dp.map(|d| d.example.clone()).unwrap_or_default()
        };
        if !example.is_empty() {
            p.insert("example".into(), json!(example));
        }
        p.insert("schema".into(), openapi_schema_type(dp.map(|d| d.param_type.as_str()).unwrap_or("string")));
        parameters.push(Value::Object(p));
    }
    for dp in &spec.design_params.query {
        let key = dp.key.trim();
        if key.is_empty() || !dp.enabled || !seen_query.insert(key.to_string()) {
            continue;
        }
        let mut p = Map::new();
        p.insert("name".into(), json!(key));
        p.insert("in".into(), json!("query"));
        if !dp.description.trim().is_empty() {
            p.insert("description".into(), json!(dp.description.trim()));
        }
        if dp.required {
            p.insert("required".into(), json!(true));
        }
        if !dp.example.trim().is_empty() {
            p.insert("example".into(), json!(dp.example.trim()));
        }
        p.insert("schema".into(), openapi_schema_type(&dp.param_type));
        parameters.push(Value::Object(p));
    }
    // --- 请求头参数（展开为 in: header；跳过 Content-Type/Content-Length 等传输头） ---
    let mut seen_header: HashSet<String> = HashSet::new();
    let is_transport_header = |key: &str| {
        matches!(key.to_ascii_lowercase().as_str(), "content-type" | "content-length" | "host" | "connection")
    };
    for kv in &spec.headers {
        let key = kv.key.trim();
        if key.is_empty() || !kv.enabled || is_transport_header(key) || !seen_header.insert(key.to_ascii_lowercase()) {
            continue;
        }
        let dp = spec.design_params.headers.iter().find(|p| p.key.trim().eq_ignore_ascii_case(key) && p.enabled);
        let mut p = Map::new();
        p.insert("name".into(), json!(key));
        p.insert("in".into(), json!("header"));
        let desc = if !kv.description.trim().is_empty() {
            kv.description.trim().to_string()
        } else {
            dp.map(|d| d.description.trim().to_string()).unwrap_or_default()
        };
        if !desc.is_empty() {
            p.insert("description".into(), json!(desc));
        }
        if dp.map(|d| d.required).unwrap_or(false) {
            p.insert("required".into(), json!(true));
        }
        let example = if !kv.value.trim().is_empty() {
            kv.value.clone()
        } else {
            dp.map(|d| d.example.clone()).unwrap_or_default()
        };
        if !example.is_empty() {
            p.insert("example".into(), json!(example));
        }
        p.insert("schema".into(), openapi_schema_type(dp.map(|d| d.param_type.as_str()).unwrap_or("string")));
        parameters.push(Value::Object(p));
    }
    for dp in &spec.design_params.headers {
        let key = dp.key.trim();
        if key.is_empty() || !dp.enabled || is_transport_header(key) || !seen_header.insert(key.to_ascii_lowercase()) {
            continue;
        }
        let mut p = Map::new();
        p.insert("name".into(), json!(key));
        p.insert("in".into(), json!("header"));
        if !dp.description.trim().is_empty() {
            p.insert("description".into(), json!(dp.description.trim()));
        }
        if dp.required {
            p.insert("required".into(), json!(true));
        }
        if !dp.example.trim().is_empty() {
            p.insert("example".into(), json!(dp.example.trim()));
        }
        p.insert("schema".into(), openapi_schema_type(&dp.param_type));
        parameters.push(Value::Object(p));
    }
    // --- Path 参数 ---
    let mut seen_path: HashSet<String> = HashSet::new();
    for caps in PATH_PARAM_RE.captures_iter(&path) {
        let name = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        if name.is_empty() || !seen_path.insert(name.to_string()) {
            continue;
        }
        let dp = spec.design_params.path.iter().find(|p| p.key.trim() == name);
        let mut p = Map::new();
        p.insert("name".into(), json!(name));
        p.insert("in".into(), json!("path"));
        p.insert("required".into(), json!(true));
        if let Some(d) = dp {
            if !d.description.trim().is_empty() {
                p.insert("description".into(), json!(d.description.trim()));
            }
            if !d.example.trim().is_empty() {
                p.insert("example".into(), json!(d.example.trim()));
            }
            p.insert("schema".into(), openapi_schema_type(&d.param_type));
        } else {
            p.insert("schema".into(), json!({"type": "string"}));
        }
        parameters.push(Value::Object(p));
    }
    if !parameters.is_empty() {
        op.insert("parameters".into(), Value::Array(parameters));
    }

    if let Some(rb) = build_openapi_request_body(spec, model_names) {
        op.insert("requestBody".into(), rb);
    }

    // --- 响应：导出全部参考响应（按状态码去重）并带 Schema / 示例 ---
    let examples = data.examples.get(&spec.id).map(|v| v.as_slice()).unwrap_or(&[]);
    let mut responses = Map::new();
    for ex in examples {
        let code = if (100..=599).contains(&ex.status_code) {
            ex.status_code.to_string()
        } else {
            "200".to_string()
        };
        if responses.contains_key(&code) {
            continue;
        }
        let mut resp = Map::new();
        resp.insert(
            "description".into(),
            json!(if ex.name.trim().is_empty() { "成功响应".to_string() } else { ex.name.clone() }),
        );
        if !ex.body.is_empty() || !ex.schema_json.trim().is_empty() {
            let ct = if ex.content_type.trim().is_empty() {
                "application/json"
            } else {
                ex.content_type.trim()
            };
            let mut media = Map::new();
            if let Ok(schema_val) = serde_json::from_str::<Value>(ex.schema_json.trim()) {
                if schema_val.is_object() {
                    media.insert("schema".into(), schema_with_model_refs(&schema_val, model_names));
                }
            }
            if !ex.body.is_empty() {
                media.insert("example".into(), example_value_for_content_type(&ex.body, ct));
            }
            if !media.is_empty() {
                let mut content = Map::new();
                content.insert(ct.to_string(), Value::Object(media));
                resp.insert("content".into(), Value::Object(content));
            }
        }
        responses.insert(code, Value::Object(resp));
    }
    if responses.is_empty() {
        responses.insert("200".into(), json!({"description": "成功响应"}));
    }
    op.insert("responses".into(), Value::Object(responses));
    Value::Object(op)
}

fn export_openapi(data: &ExportData, as_yaml: bool) -> PulseResult<String> {
    let base_url = data
        .global_vars
        .iter()
        .find(|v| v.key == "baseUrl" && v.enabled && !v.value.trim().is_empty())
        .or_else(|| data.global_vars.iter().find(|v| v.key == "baseUrl" && !v.value.trim().is_empty()))
        .map(|v| v.value.trim().to_string())
        .unwrap_or_else(|| "http://localhost".to_string());

    let model_names = model_id_name_map(data);
    let mut paths = Map::new();
    for spec in &data.interfaces {
        let path = normalize_path(&spec.url);
        let method = spec.method.trim().to_ascii_lowercase();
        let method = match method.as_str() {
            "get" | "post" | "put" | "delete" | "patch" | "head" | "options" | "trace" => method,
            _ => continue,
        };
        let op = build_openapi_export_operation(data, spec, &model_names);
        let entry = paths.entry(path).or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = entry.as_object_mut() {
            obj.entry(method).or_insert(op);
        }
    }

    let mut root = Map::new();
    root.insert("openapi".into(), json!(if as_yaml { "3.1.0" } else { "3.0.3" }));
    root.insert(
        "info".into(),
        json!({
            "title": data.project.name,
            "version": "1.0.0",
            "description": data.project.description,
        }),
    );
    root.insert("servers".into(), json!([{"url": base_url}]));
    let mut tags: Vec<Value> = Vec::new();
    let mut seen_tags: HashSet<String> = HashSet::new();
    for f in &data.folders {
        if seen_tags.insert(f.name.clone()) {
            tags.push(json!({"name": f.name}));
        }
    }
    if !tags.is_empty() {
        root.insert("tags".into(), Value::Array(tags));
    }
    root.insert("paths".into(), Value::Object(paths));

    let mut schemas = Map::new();
    for model in &data.data_models {
        if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&model.schema_json) {
            let name = model_names.get(&model.id).cloned().unwrap_or_else(|| {
                if model.name.trim().is_empty() {
                    "Schema".to_string()
                } else {
                    model.name.trim().to_string()
                }
            });
            if name.is_empty() || schemas.contains_key(&name) {
                continue;
            }
            schemas.insert(name, strip_model_annotations(&Value::Object(obj)));
        }
    }
    if !schemas.is_empty() {
        root.insert("components".into(), json!({"schemas": Value::Object(schemas)}));
    }

    let doc = Value::Object(root);
    if as_yaml {
        serde_yaml_ng::to_string(&doc).map_err(|e| PulseError::Other(format!("生成 OpenAPI YAML 失败：{e}")))
    } else {
        serde_json::to_string_pretty(&doc).map_err(|e| PulseError::Other(format!("生成 OpenAPI 失败：{e}")))
    }
}

// =====================================================================================
// 九、导出：Postman Collection v2.1
// =====================================================================================

fn encode_preserving_placeholders(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last = 0usize;
    let mut matched = false;
    let mut idx = 0usize;
    let bytes = input.as_bytes();
    while idx < bytes.len() {
        if bytes[idx] == b'{' && idx + 1 < bytes.len() && bytes[idx + 1] == b'{' {
            if let Some(rel_end) = input[idx + 2..].find("}}") {
                let end = idx + 2 + rel_end + 2;
                out.extend(url::form_urlencoded::byte_serialize(input[last..idx].as_bytes()));
                out.push_str(&input[idx..end]);
                last = end;
                idx = end;
                matched = true;
                continue;
            }
        }
        idx += 1;
    }
    if !matched {
        return url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
    }
    out.extend(url::form_urlencoded::byte_serialize(input[last..].as_bytes()));
    out
}

fn split_url_for_postman(base: &str) -> (Option<String>, Vec<String>, Vec<String>) {
    let base = base.trim();
    if base.is_empty() {
        return (None, Vec::new(), Vec::new());
    }
    if base.starts_with("{{") {
        if let Some(end) = base.find("}}") {
            let host = base[..end + 2].to_string();
            let rest = base[end + 2..].trim_start_matches('/');
            let path: Vec<String> = rest.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
            return (None, vec![host], path);
        }
    }
    if let Some(idx) = base.find("://") {
        let protocol = base[..idx].to_string();
        let after = &base[idx + 3..];
        let (authority, rest) = match after.find('/') {
            Some(s) => (&after[..s], &after[s + 1..]),
            None => (after, ""),
        };
        let host: Vec<String> = authority
            .split('.')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let path: Vec<String> = rest.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
        return (Some(protocol), host, path);
    }
    if let Some(rest) = base.strip_prefix('/') {
        let path: Vec<String> = rest.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
        return (None, Vec::new(), path);
    }
    // 无协议：首段含 . 或 : 视为 host
    let (first, rest) = match base.find('/') {
        Some(s) => (&base[..s], &base[s + 1..]),
        None => (base, ""),
    };
    if first.contains('.') || first.contains(':') || first.eq_ignore_ascii_case("localhost") {
        let path: Vec<String> = rest.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
        (None, first.split('.').map(str::to_string).collect(), path)
    } else {
        let path: Vec<String> = base.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
        (None, Vec::new(), path)
    }
}

fn build_postman_body(spec: &ApiSpec) -> Option<Value> {
    match spec.body_type.as_str() {
        "raw" | "json" | "text" => {
            if spec.body.is_empty() {
                return None;
            }
            let lang = match spec.body_type.as_str() {
                "json" => "json".to_string(),
                "text" => "text".to_string(),
                _ => match spec.body_raw_lang.trim().to_ascii_lowercase().as_str() {
                    "" | "json" => "json".to_string(),
                    "xml" => "xml".to_string(),
                    "html" => "html".to_string(),
                    "javascript" | "js" => "javascript".to_string(),
                    _ => "text".to_string(),
                },
            };
            Some(json!({"mode": "raw", "raw": spec.body, "options": {"raw": {"language": lang}}}))
        }
        "urlencoded" => {
            let fields: Vec<Value> = spec
                .body_fields
                .iter()
                .filter(|f| f.enabled && !f.key.trim().is_empty())
                .map(|f| json!({"key": f.key.trim(), "value": f.value, "type": "text"}))
                .collect();
            if fields.is_empty() {
                return None;
            }
            Some(json!({"mode": "urlencoded", "urlencoded": fields}))
        }
        "formData" => {
            let mut fields: Vec<Value> = Vec::new();
            for f in spec.body_fields.iter().filter(|f| f.enabled && !f.key.trim().is_empty()) {
                if f.kind == "file" {
                    let src: Value = if f.files.len() > 1 {
                        json!(f.files)
                    } else {
                        json!(f.files.first().cloned().unwrap_or_default())
                    };
                    fields.push(json!({"key": f.key.trim(), "type": "file", "src": src}));
                } else {
                    fields.push(json!({"key": f.key.trim(), "value": f.value, "type": "text"}));
                }
            }
            if fields.is_empty() {
                return None;
            }
            Some(json!({"mode": "formdata", "formdata": fields}))
        }
        "graphql" => {
            let vars: Value = if spec.graphql_variables.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str::<Value>(spec.graphql_variables.trim()).unwrap_or_else(|_| json!({}))
            };
            Some(json!({"mode": "graphql", "graphql": {"query": spec.body, "variables": vars}}))
        }
        _ => None,
    }
}

fn build_postman_auth(auth: &AuthConfig) -> Value {
    match auth.kind.as_str() {
        "bearer" => json!({
            "type": "bearer",
            "bearer": [{"key": "token", "value": auth.token, "type": "string"}]
        }),
        "basic" => json!({
            "type": "basic",
            "basic": [
                {"key": "username", "value": auth.username, "type": "string"},
                {"key": "password", "value": auth.password, "type": "string"}
            ]
        }),
        "apiKey" => json!({
            "type": "apikey",
            "apikey": [
                {"key": "key", "value": auth.api_key, "type": "string"},
                {"key": "value", "value": auth.api_key_value, "type": "string"},
                {"key": "in", "value": if auth.api_key_in.eq_ignore_ascii_case("query") { "query" } else { "header" }, "type": "string"}
            ]
        }),
        _ => json!({"type": "noauth"}),
    }
}

fn status_text(code: i64) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Response",
    }
}

fn preview_language(content_type: &str) -> &'static str {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("json") {
        "json"
    } else if ct.contains("xml") {
        "xml"
    } else if ct.contains("html") {
        "html"
    } else {
        "text"
    }
}

fn build_postman_responses(data: &ExportData, spec: &ApiSpec) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(list) = data.examples.get(&spec.id) {
        for ex in list {
            let mut header = Vec::new();
            if !ex.content_type.trim().is_empty() {
                header.push(json!({"key": "Content-Type", "value": ex.content_type.trim(), "type": "text"}));
            }
            out.push(json!({
                "name": ex.name,
                "status": status_text(ex.status_code),
                "code": ex.status_code,
                "header": header,
                "body": ex.body,
                "_postman_previewlanguage": preview_language(&ex.content_type),
            }));
        }
    }
    out
}

fn build_postman_item(data: &ExportData, spec: &ApiSpec) -> Value {
    let (base, raw_query) = split_url_query(&spec.url);
    let mut pairs: Vec<(String, String, String)> = Vec::new(); // key, value, description
    let mut seen: HashSet<String> = HashSet::new();
    for (k, v) in url::form_urlencoded::parse(raw_query.as_bytes()) {
        if k.is_empty() || !seen.insert(k.to_string()) {
            continue;
        }
        pairs.push((k.into_owned(), v.into_owned(), String::new()));
    }
    for kv in &spec.params {
        let key = kv.key.trim();
        if key.is_empty() || !kv.enabled || !seen.insert(key.to_string()) {
            continue;
        }
        pairs.push((key.to_string(), kv.value.clone(), kv.description.clone()));
    }
    let mut query_list: Vec<Value> = Vec::new();
    for (k, v, desc) in &pairs {
        let mut q = Map::new();
        q.insert("key".into(), json!(k));
        q.insert("value".into(), json!(v));
        if !desc.trim().is_empty() {
            q.insert("description".into(), json!(desc));
        }
        query_list.push(Value::Object(q));
    }
    let mut raw_url = base.clone();
    if !pairs.is_empty() {
        let mut qs = String::new();
        for (i, (k, v, _)) in pairs.iter().enumerate() {
            if i > 0 {
                qs.push('&');
            }
            qs.push_str(&encode_preserving_placeholders(k));
            qs.push('=');
            qs.push_str(&encode_preserving_placeholders(v));
        }
        raw_url = format!("{base}?{qs}");
    }
    let (protocol, host, path) = split_url_for_postman(&base);
    let mut url_obj = Map::new();
    url_obj.insert("raw".into(), json!(raw_url));
    if let Some(p) = protocol {
        url_obj.insert("protocol".into(), json!(p));
    }
    url_obj.insert("host".into(), Value::Array(host.into_iter().map(Value::String).collect()));
    url_obj.insert("path".into(), Value::Array(path.into_iter().map(Value::String).collect()));
    if !query_list.is_empty() {
        url_obj.insert("query".into(), Value::Array(query_list));
    }

    let mut request = Map::new();
    request.insert("method".into(), json!(spec.method.trim().to_ascii_uppercase()));
    let headers: Vec<Value> = spec
        .headers
        .iter()
        .filter(|h| h.enabled && !h.key.trim().is_empty())
        .map(|h| {
            let mut m = Map::new();
            m.insert("key".into(), json!(h.key.trim()));
            m.insert("value".into(), json!(h.value));
            m.insert("type".into(), json!("text"));
            if !h.description.trim().is_empty() {
                m.insert("description".into(), json!(h.description));
            }
            Value::Object(m)
        })
        .collect();
    request.insert("header".into(), Value::Array(headers));
    request.insert("url".into(), Value::Object(url_obj));
    if let Some(body) = build_postman_body(spec) {
        request.insert("body".into(), body);
    }
    request.insert("auth".into(), build_postman_auth(&spec.auth));
    if !spec.description.trim().is_empty() {
        request.insert("description".into(), json!(spec.description));
    }

    let responses = build_postman_responses(data, spec);
    let mut item = Map::new();
    item.insert("name".into(), json!(spec.name));
    item.insert("request".into(), Value::Object(request));
    if !responses.is_empty() {
        item.insert("response".into(), Value::Array(responses));
    }
    Value::Object(item)
}

fn build_postman_items(data: &ExportData, parent: Option<&str>) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    for f in &data.folders {
        let f_parent = f.parent_id.as_deref().filter(|s| !s.is_empty());
        if f_parent != parent {
            continue;
        }
        let children = build_postman_items(data, Some(&f.id));
        items.push(json!({"name": f.name, "item": children}));
    }
    for spec in &data.interfaces {
        let s_parent = spec.folder_id.as_deref().filter(|s| !s.is_empty());
        if s_parent != parent {
            continue;
        }
        items.push(build_postman_item(data, spec));
    }
    items
}

fn export_postman(data: &ExportData) -> PulseResult<String> {
    let mut root = Map::new();
    root.insert(
        "info".into(),
        json!({
            "name": data.project.name,
            "description": data.project.description,
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        }),
    );
    root.insert("item".into(), Value::Array(build_postman_items(data, None)));
    let variables: Vec<Value> = data
        .global_vars
        .iter()
        .filter(|v| !v.key.trim().is_empty())
        .map(|v| json!({"key": v.key, "value": v.value, "type": "string"}))
        .collect();
    root.insert("variable".into(), Value::Array(variables));
    serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|e| PulseError::Other(format!("生成 Postman 集合失败：{e}")))
}

// =====================================================================================
// 十、导出：Markdown / HTML
// =====================================================================================

enum DocNode {
    Folder { name: String, children: Vec<DocNode> },
    Interface(ApiSpec),
}

fn build_doc_nodes(data: &ExportData, parent: Option<&str>) -> Vec<DocNode> {
    let mut nodes = Vec::new();
    for spec in &data.interfaces {
        let p = spec.folder_id.as_deref().filter(|s| !s.is_empty());
        if p == parent {
            nodes.push(DocNode::Interface(spec.clone()));
        }
    }
    for f in &data.folders {
        let p = f.parent_id.as_deref().filter(|s| !s.is_empty());
        if p == parent {
            let children = build_doc_nodes(data, Some(&f.id));
            nodes.push(DocNode::Folder { name: f.name.clone(), children });
        }
    }
    nodes
}

fn status_label(status: &str) -> String {
    match status.trim().to_ascii_lowercase().as_str() {
        "" => String::new(),
        "deprecated" => "已废弃".into(),
        "draft" => "草稿".into(),
        "beta" | "testing" => "测试中".into(),
        "stable" | "done" | "released" => "已完成".into(),
        other => other.to_string(),
    }
}

fn auth_summary(auth: &AuthConfig) -> Option<String> {
    match auth.kind.as_str() {
        "none" | "" => None,
        "bearer" => Some(format!("Bearer Token：{}", auth.token)),
        "basic" => Some(format!("Basic 认证：用户名 {} / 密码 {}", auth.username, auth.password)),
        "apiKey" => Some(format!(
            "API Key：{} = {}（{}）",
            auth.api_key,
            auth.api_key_value,
            if auth.api_key_in.eq_ignore_ascii_case("query") { "Query 参数" } else { "请求头" }
        )),
        "oauth2" => Some(format!("OAuth 2.0（{}）", auth.grant_type)),
        "digest" => Some(format!("Digest 认证：用户名 {}", auth.username)),
        "hmac" => Some(format!("HMAC 签名：{} → {}", auth.hmac_algorithm, auth.hmac_header)),
        other => Some(format!("认证类型：{other}")),
    }
}

fn escape_table_cell(input: &str) -> String {
    input
        .replace("\r\n", "\n")
        .replace('\r', "")
        .replace('\n', "<br>")
        .replace('|', "\\|")
}

fn escape_md_heading(input: &str) -> String {
    input.replace("\r", " ").replace('\n', " ").trim().to_string()
}

fn escape_md_code_span(input: &str) -> String {
    input.replace('`', "'")
}

fn md_code_block(lang: &str, content: &str) -> String {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for ch in content.chars() {
        if ch == '`' {
            cur += 1;
            if cur > max_run {
                max_run = cur;
            }
        } else {
            cur = 0;
        }
    }
    let fence_len = if max_run < 2 { 3 } else { max_run + 1 };
    let fence = "`".repeat(fence_len);
    format!("{fence}{}\n{}\n{fence}\n", lang.trim(), content.trim_end_matches('\n'))
}

fn md_lang_for_ct(content_type: &str) -> &'static str {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("json") {
        "json"
    } else if ct.contains("xml") {
        "xml"
    } else if ct.contains("html") {
        "html"
    } else if ct.contains("javascript") {
        "javascript"
    } else {
        "text"
    }
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn html_escape_multiline(input: &str) -> String {
    html_escape(input).replace("\r\n", "\n").replace('\r', "").replace('\n', "<br>\n")
}

fn render_md_interface(spec: &ApiSpec, heading_level: usize, data: &ExportData, md: &mut String) {
    let h = "#".repeat(heading_level.clamp(1, 6));
    let method = spec.method.trim().to_ascii_uppercase();
    let title = if spec.name.trim().is_empty() {
        format!("{method} {}", normalize_path(&spec.url))
    } else {
        spec.name.clone()
    };
    md.push_str(&format!("{h} {method} {}\n\n", escape_md_heading(&title)));
    md.push_str(&format!("`{method} {}`\n\n", escape_md_code_span(spec.url.trim())));

    let mut meta: Vec<String> = Vec::new();
    let status_cn = status_label(&spec.status);
    if !status_cn.is_empty() {
        meta.push(format!("状态：{status_cn}"));
    }
    if !spec.tags.is_empty() {
        meta.push(format!("标签：{}", spec.tags.join("、")));
    }
    if !spec.owner.trim().is_empty() {
        meta.push(format!("负责人：{}", spec.owner.trim()));
    }
    if !meta.is_empty() {
        md.push_str(&format!("> {}\n\n", meta.join(" · ")));
    }
    if !spec.description.trim().is_empty() {
        md.push_str(spec.description.trim());
        md.push_str("\n\n");
    }

    if !spec.params.is_empty() {
        md.push_str("#### 查询参数\n\n| 参数 | 值 | 说明 | 启用 |\n| --- | --- | --- | --- |\n");
        for kv in &spec.params {
            md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                escape_table_cell(&kv.key),
                escape_table_cell(&kv.value),
                escape_table_cell(&kv.description),
                if kv.enabled { "是" } else { "否" }
            ));
        }
        md.push('\n');
    }
    if !spec.headers.is_empty() {
        md.push_str("#### 请求头\n\n| 名称 | 值 | 说明 | 启用 |\n| --- | --- | --- | --- |\n");
        for kv in &spec.headers {
            md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                escape_table_cell(&kv.key),
                escape_table_cell(&kv.value),
                escape_table_cell(&kv.description),
                if kv.enabled { "是" } else { "否" }
            ));
        }
        md.push('\n');
    }

    match spec.body_type.as_str() {
        "none" | "" => {}
        "raw" | "json" | "text" => {
            if !spec.body.is_empty() {
                md.push_str("#### 请求体\n\n");
                md.push_str(&md_code_block(raw_lang_for_spec(spec), &spec.body));
                md.push('\n');
            }
        }
        "urlencoded" | "formData" => {
            if !spec.body_fields.is_empty() {
                md.push_str("#### 请求体（表单）\n\n| 字段 | 类型 | 值 | 启用 |\n| --- | --- | --- | --- |\n");
                for f in &spec.body_fields {
                    let kind = if f.kind == "file" { "文件" } else { "文本" };
                    let val = if f.kind == "file" { f.files.join("、") } else { f.value.clone() };
                    md.push_str(&format!(
                        "| {} | {} | {} | {} |\n",
                        escape_table_cell(&f.key),
                        kind,
                        escape_table_cell(&val),
                        if f.enabled { "是" } else { "否" }
                    ));
                }
                md.push('\n');
            }
        }
        "graphql" => {
            md.push_str("#### 请求体（GraphQL）\n\n");
            md.push_str(&md_code_block("graphql", &spec.body));
            md.push('\n');
            if !spec.graphql_variables.trim().is_empty() {
                md.push_str("变量：\n\n");
                md.push_str(&md_code_block("json", &spec.graphql_variables));
                md.push('\n');
            }
        }
        "binary" => {
            md.push_str(&format!("#### 请求体（二进制文件）\n\n`{}`\n\n", escape_md_code_span(&spec.body_file)));
        }
        _ => {}
    }

    if let Some(summary) = auth_summary(&spec.auth) {
        md.push_str(&format!("#### 认证\n\n{summary}\n\n"));
    }

    if let Some(examples) = data.examples.get(&spec.id) {
        for ex in examples {
            md.push_str(&format!("#### 响应示例：{}（{}）\n\n", escape_md_heading(&ex.name), ex.status_code));
            md.push_str(&format!("- 状态码：{} {}\n", ex.status_code, status_text(ex.status_code)));
            md.push_str(&format!("- Content-Type：`{}`\n\n", escape_md_code_span(&ex.content_type)));
            if !ex.body.trim().is_empty() {
                md.push_str(&md_code_block(md_lang_for_ct(&ex.content_type), &ex.body));
                md.push('\n');
            }
        }
    }
}

fn render_md_nodes(nodes: &[DocNode], level: usize, data: &ExportData, md: &mut String) {
    let lvl = level.clamp(1, 6);
    for node in nodes {
        match node {
            DocNode::Folder { name, children } => {
                md.push_str(&format!("{} {}\n\n", "#".repeat(lvl), escape_md_heading(name)));
                render_md_nodes(children, lvl + 1, data, md);
            }
            DocNode::Interface(spec) => render_md_interface(spec, lvl, data, md),
        }
    }
}

fn export_markdown(data: &ExportData) -> String {
    let mut md = String::new();
    md.push_str(&format!("# {}\n\n", escape_md_heading(&data.project.name)));
    if !data.project.description.trim().is_empty() {
        md.push_str(data.project.description.trim());
        md.push_str("\n\n");
    }
    md.push_str(&format!(
        "> 接口数：{} · 目录数：{} · 全局变量：{} · 数据模型：{}\n\n",
        data.interfaces.len(),
        data.folders.len(),
        data.global_vars.len(),
        data.data_models.len()
    ));

    let nodes = build_doc_nodes(data, None);
    if !nodes.is_empty() {
        md.push_str("## 接口文档\n\n");
        render_md_nodes(&nodes, 2, data, &mut md);
    }

    md.push_str("## 全局变量\n\n");
    if data.global_vars.is_empty() {
        md.push_str("_暂无全局变量_\n\n");
    } else {
        md.push_str("| 名称 | 值 | 说明 | 状态 |\n| --- | --- | --- | --- |\n");
        for v in &data.global_vars {
            md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                escape_table_cell(&v.key),
                escape_table_cell(&v.value),
                escape_table_cell(&v.description),
                if v.enabled { "启用" } else { "停用" }
            ));
        }
        md.push('\n');
    }

    md.push_str("## 数据模型\n\n");
    if data.data_models.is_empty() {
        md.push_str("_暂无数据模型_\n\n");
    } else {
        for m in &data.data_models {
            md.push_str(&format!("### {}\n\n", escape_md_heading(&m.name)));
            if !m.description.trim().is_empty() {
                md.push_str(m.description.trim());
                md.push_str("\n\n");
            }
            md.push_str(&md_code_block("json", m.schema_json.trim()));
            md.push('\n');
        }
    }

    md.push_str("## 公共响应\n\n");
    if data.common_responses.is_empty() {
        md.push_str("_暂无公共响应_\n\n");
    } else {
        for r in &data.common_responses {
            md.push_str(&format!("### {}（{}）\n\n", escape_md_heading(&r.name), r.status_code));
            md.push_str(&format!("- Content-Type：`{}`\n\n", escape_md_code_span(&r.content_type)));
            if !r.body.trim().is_empty() {
                md.push_str(&md_code_block(md_lang_for_ct(&r.content_type), &r.body));
                md.push('\n');
            }
        }
    }
    md
}

const HTML_CSS: &str = r#"
:root { color-scheme: light dark; }
* { box-sizing: border-box; }
body { margin: 0; padding: 24px; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif; line-height: 1.6; background: #f6f7f9; color: #1f2328; }
.doc { max-width: 980px; margin: 0 auto; background: #ffffff; border-radius: 12px; padding: 32px 40px; box-shadow: 0 1px 4px rgba(0,0,0,0.08); }
h1 { margin-top: 0; font-size: 28px; border-bottom: 1px solid #e5e7eb; padding-bottom: 12px; }
h2 { margin-top: 36px; font-size: 22px; border-bottom: 1px solid #e5e7eb; padding-bottom: 8px; }
h3 { margin-top: 28px; font-size: 18px; }
h4 { margin-top: 20px; font-size: 15px; color: #374151; }
h5 { margin-top: 16px; font-size: 14px; color: #374151; }
.meta { color: #6b7280; font-size: 13px; }
.desc { white-space: normal; }
code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 13px; background: #f3f4f6; padding: 1px 5px; border-radius: 4px; }
pre { background: #0f172a; color: #e2e8f0; padding: 14px 16px; border-radius: 8px; overflow-x: auto; }
pre code { background: transparent; padding: 0; color: inherit; }
table { width: 100%; border-collapse: collapse; margin: 12px 0 18px; font-size: 13px; }
th, td { border: 1px solid #e5e7eb; padding: 8px 10px; text-align: left; vertical-align: top; word-break: break-word; }
th { background: #f3f4f6; font-weight: 600; }
.url { margin: 8px 0; }
.empty { color: #9ca3af; }
blockquote { margin: 8px 0; padding: 6px 12px; border-left: 3px solid #d1d5db; color: #4b5563; }
.method { display: inline-block; padding: 1px 8px; border-radius: 4px; background: #e0e7ff; color: #3730a3; font-weight: 600; font-size: 13px; margin-right: 6px; }
@media (prefers-color-scheme: dark) {
  body { background: #0b1120; color: #e5e7eb; }
  .doc { background: #111827; box-shadow: none; }
  h1, h2 { border-color: #1f2937; }
  h4, h5 { color: #cbd5e1; }
  code { background: #1f2937; color: #e2e8f0; }
  pre { background: #020617; }
  th, td { border-color: #1f2937; }
  th { background: #1f2937; }
  .meta, .empty { color: #94a3b8; }
  blockquote { border-color: #334155; color: #cbd5e1; }
  .method { background: #312e81; color: #c7d2fe; }
}
"#;

fn render_html_interface(spec: &ApiSpec, heading_level: usize, data: &ExportData, html: &mut String) {
    let h_tag = format!("h{}", heading_level.clamp(1, 6));
    let method = spec.method.trim().to_ascii_uppercase();
    let title = if spec.name.trim().is_empty() {
        format!("{method} {}", normalize_path(&spec.url))
    } else {
        spec.name.clone()
    };
    html.push_str(&format!(
        "<{h_tag}><span class=\"method\">{}</span>{}</{h_tag}>\n",
        html_escape(&method),
        html_escape(&title)
    ));
    html.push_str(&format!(
        "<p class=\"url\"><code>{} {}</code></p>\n",
        html_escape(&method),
        html_escape(spec.url.trim())
    ));

    let mut meta: Vec<String> = Vec::new();
    let status_cn = status_label(&spec.status);
    if !status_cn.is_empty() {
        meta.push(format!("状态：{status_cn}"));
    }
    if !spec.tags.is_empty() {
        meta.push(format!("标签：{}", spec.tags.join("、")));
    }
    if !spec.owner.trim().is_empty() {
        meta.push(format!("负责人：{}", spec.owner.trim()));
    }
    if !meta.is_empty() {
        html.push_str(&format!("<p class=\"meta\">{}</p>\n", html_escape(&meta.join(" · "))));
    }
    if !spec.description.trim().is_empty() {
        html.push_str(&format!("<div class=\"desc\">{}</div>\n", html_escape_multiline(spec.description.trim())));
    }

    if !spec.params.is_empty() {
        html.push_str("<h4>查询参数</h4>\n<table><thead><tr><th>参数</th><th>值</th><th>说明</th><th>启用</th></tr></thead><tbody>\n");
        for kv in &spec.params {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                html_escape(&kv.key),
                html_escape(&kv.value),
                html_escape(&kv.description),
                if kv.enabled { "是" } else { "否" }
            ));
        }
        html.push_str("</tbody></table>\n");
    }
    if !spec.headers.is_empty() {
        html.push_str("<h4>请求头</h4>\n<table><thead><tr><th>名称</th><th>值</th><th>说明</th><th>启用</th></tr></thead><tbody>\n");
        for kv in &spec.headers {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                html_escape(&kv.key),
                html_escape(&kv.value),
                html_escape(&kv.description),
                if kv.enabled { "是" } else { "否" }
            ));
        }
        html.push_str("</tbody></table>\n");
    }

    match spec.body_type.as_str() {
        "none" | "" => {}
        "raw" | "json" | "text" => {
            if !spec.body.is_empty() {
                html.push_str("<h4>请求体</h4>\n");
                html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(&spec.body)));
            }
        }
        "urlencoded" | "formData" => {
            if !spec.body_fields.is_empty() {
                html.push_str("<h4>请求体（表单）</h4>\n<table><thead><tr><th>字段</th><th>类型</th><th>值</th><th>启用</th></tr></thead><tbody>\n");
                for f in &spec.body_fields {
                    let kind = if f.kind == "file" { "文件" } else { "文本" };
                    let val = if f.kind == "file" { f.files.join("、") } else { f.value.clone() };
                    html.push_str(&format!(
                        "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                        html_escape(&f.key),
                        kind,
                        html_escape(&val),
                        if f.enabled { "是" } else { "否" }
                    ));
                }
                html.push_str("</tbody></table>\n");
            }
        }
        "graphql" => {
            html.push_str("<h4>请求体（GraphQL）</h4>\n");
            html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(&spec.body)));
            if !spec.graphql_variables.trim().is_empty() {
                html.push_str("<p>变量：</p>\n");
                html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(&spec.graphql_variables)));
            }
        }
        "binary" => {
            html.push_str(&format!(
                "<h4>请求体（二进制文件）</h4>\n<p><code>{}</code></p>\n",
                html_escape(&spec.body_file)
            ));
        }
        _ => {}
    }

    if let Some(summary) = auth_summary(&spec.auth) {
        html.push_str(&format!("<h4>认证</h4>\n<p>{}</p>\n", html_escape(&summary)));
    }

    if let Some(examples) = data.examples.get(&spec.id) {
        for ex in examples {
            html.push_str(&format!(
                "<h4>响应示例：{}（{}）</h4>\n",
                html_escape(&ex.name),
                ex.status_code
            ));
            html.push_str(&format!(
                "<p class=\"meta\">状态码：{} {} · Content-Type：{}</p>\n",
                ex.status_code,
                html_escape(status_text(ex.status_code)),
                html_escape(&ex.content_type)
            ));
            if !ex.body.trim().is_empty() {
                html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(&ex.body)));
            }
        }
    }
}

fn render_html_nodes(nodes: &[DocNode], level: usize, data: &ExportData, html: &mut String) {
    let lvl = level.clamp(1, 6);
    for node in nodes {
        match node {
            DocNode::Folder { name, children } => {
                html.push_str(&format!("<h{lvl}>{}</h{lvl}>\n", html_escape(name)));
                render_html_nodes(children, lvl + 1, data, html);
            }
            DocNode::Interface(spec) => render_html_interface(spec, lvl, data, html),
        }
    }
}

fn export_html(data: &ExportData) -> String {
    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str(&format!("<title>{}</title>\n", html_escape(&data.project.name)));
    html.push_str("<style>\n");
    html.push_str(HTML_CSS);
    html.push_str("</style>\n</head>\n<body>\n<main class=\"doc\">\n");
    html.push_str(&format!("<h1>{}</h1>\n", html_escape(&data.project.name)));
    if !data.project.description.trim().is_empty() {
        html.push_str(&format!("<p class=\"desc\">{}</p>\n", html_escape_multiline(data.project.description.trim())));
    }
    html.push_str(&format!(
        "<p class=\"meta\">接口数：{} · 目录数：{} · 全局变量：{} · 数据模型：{}</p>\n",
        data.interfaces.len(),
        data.folders.len(),
        data.global_vars.len(),
        data.data_models.len()
    ));

    let nodes = build_doc_nodes(data, None);
    if !nodes.is_empty() {
        html.push_str("<section>\n<h2>接口文档</h2>\n");
        render_html_nodes(&nodes, 3, data, &mut html);
        html.push_str("</section>\n");
    }

    html.push_str("<section>\n<h2>全局变量</h2>\n");
    if data.global_vars.is_empty() {
        html.push_str("<p class=\"empty\">暂无全局变量</p>\n");
    } else {
        html.push_str("<table><thead><tr><th>名称</th><th>值</th><th>说明</th><th>状态</th></tr></thead><tbody>\n");
        for v in &data.global_vars {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                html_escape(&v.key),
                html_escape(&v.value),
                html_escape(&v.description),
                if v.enabled { "启用" } else { "停用" }
            ));
        }
        html.push_str("</tbody></table>\n");
    }
    html.push_str("</section>\n");

    html.push_str("<section>\n<h2>数据模型</h2>\n");
    if data.data_models.is_empty() {
        html.push_str("<p class=\"empty\">暂无数据模型</p>\n");
    } else {
        for m in &data.data_models {
            let h_lvl = 3;
            html.push_str(&format!("<h{h_lvl}>{}</h{h_lvl}>\n", html_escape(&m.name)));
            if !m.description.trim().is_empty() {
                html.push_str(&format!("<p>{}</p>\n", html_escape_multiline(m.description.trim())));
            }
            html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(m.schema_json.trim())));
        }
    }
    html.push_str("</section>\n");

    html.push_str("<section>\n<h2>公共响应</h2>\n");
    if data.common_responses.is_empty() {
        html.push_str("<p class=\"empty\">暂无公共响应</p>\n");
    } else {
        for r in &data.common_responses {
            html.push_str(&format!("<h3>{}（{}）</h3>\n", html_escape(&r.name), r.status_code));
            html.push_str(&format!("<p class=\"meta\">Content-Type：{}</p>\n", html_escape(&r.content_type)));
            if !r.body.trim().is_empty() {
                html.push_str(&format!("<pre><code>{}</code></pre>\n", html_escape(&r.body)));
            }
        }
    }
    html.push_str("</section>\n");
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        for pid in ["p1", "p2"] {
            db::insert_project(
                &conn,
                &Project {
                    id: pid.into(),
                    name: format!("项目 {pid}"),
                    description: String::new(),
                    icon: String::new(),
                    created_at: 1,
                    updated_at: 1,
                    interface_count: 0,
                    environment_count: 0,
                },
            )
            .unwrap();
        }
        conn
    }

    fn header<'a>(headers: &'a [KV], name: &str) -> Option<&'a KV> {
        headers.iter().find(|h| h.key.eq_ignore_ascii_case(name))
    }

    // ---------------- parse_curl ----------------

    #[test]
    fn parse_curl_multiline_quotes_headers_and_json_body() {
        let cmd = r#"curl -X POST 'https://api.example.com/v1/users' \
  -H 'Content-Type: application/json' \
  -H "X-Token: abc\"def" \
  -d '{"name":"张三","age":18}'"#;
        let parsed = parse_curl(cmd).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "https://api.example.com/v1/users");
        assert!(parsed.params.is_empty());
        assert_eq!(header(&parsed.headers, "Content-Type").unwrap().value, "application/json");
        assert_eq!(header(&parsed.headers, "X-Token").unwrap().value, "abc\"def");
        assert_eq!(parsed.body_type, "raw");
        assert_eq!(parsed.body_raw_lang, "json");
        assert_eq!(parsed.body, r#"{"name":"张三","age":18}"#);

        // 省略 curl 前缀、双引号 body 含转义引号、\n 转义
        let cmd2 = "-X PUT \"https://x.com/a\" -d \"{\\\"k\\\":1}\"";
        let p2 = parse_curl(cmd2).unwrap();
        assert_eq!(p2.method, "PUT");
        assert_eq!(p2.body, r#"{"k":1}"#);
        assert_eq!(p2.body_raw_lang, "json");
    }

    #[test]
    fn parse_curl_form_data_and_files() {
        let cmd = r#"curl https://x.com/upload -F "name=test" -F "avatar=@C:/tmp/a.png;type=image/png" -F 'note=hello=world'"#;
        let parsed = parse_curl(cmd).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "https://x.com/upload");
        assert_eq!(parsed.body_type, "formData");
        assert_eq!(parsed.body_raw_lang, "");
        let fields: Vec<BodyField> = serde_json::from_str(&parsed.body).unwrap();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0].key, "name");
        assert_eq!(fields[0].value, "test");
        assert_eq!(fields[0].kind, "text");
        assert_eq!(fields[1].key, "avatar");
        assert_eq!(fields[1].kind, "file");
        assert_eq!(fields[1].files, vec!["C:/tmp/a.png".to_string()]);
        assert_eq!(fields[2].value, "hello=world");
    }

    #[test]
    fn parse_curl_urlencoded_and_data_urlencode() {
        let cmd = r#"curl 'https://a.com/login' -H 'Content-Type: application/x-www-form-urlencoded' --data-urlencode 'user=hello world' --data-urlencode 'token=x&y' -d 'pass=a%26b&keep=1'"#;
        let parsed = parse_curl(cmd).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.body_type, "urlencoded");
        let fields: Vec<BodyField> = serde_json::from_str(&parsed.body).unwrap();
        assert_eq!(fields.len(), 4);
        let find = |k: &str| fields.iter().find(|f| f.key == k).cloned().unwrap();
        assert_eq!(find("user").value, "hello world");
        assert_eq!(find("token").value, "x&y");
        assert_eq!(find("pass").value, "a&b");
        assert_eq!(find("keep").value, "1");
    }

    #[test]
    fn parse_curl_basic_auth_cookie_get_query_and_scheme() {
        let cmd = r#"curl -u alice:secret 'https://a.com/x?existing=1' -b 'sid=abc; theme=dark' --data 'a=1&b=2' -G -s -k -L --max-time 5"#;
        let parsed = parse_curl(cmd).unwrap();
        assert_eq!(parsed.method, "GET");
        assert_eq!(parsed.url, "https://a.com/x");
        let keys: Vec<&str> = parsed.params.iter().map(|p| p.key.as_str()).collect();
        assert!(keys.contains(&"existing"));
        assert!(keys.contains(&"a"));
        assert!(keys.contains(&"b"));
        assert_eq!(parsed.params.iter().find(|p| p.key == "a").unwrap().value, "1");
        let auth = header(&parsed.headers, "Authorization").unwrap();
        let expected = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("alice:secret"));
        assert_eq!(auth.value, expected);
        assert_eq!(header(&parsed.headers, "Cookie").unwrap().value, "sid=abc; theme=dark");
        assert_eq!(parsed.body_type, "none");

        // 缺少 scheme 补 http://；多 -d 用 & 拼接；$'...' 简单处理
        let p2 = parse_curl("curl -sS example.com/hello -d 'a=1' -d $'line1\\nline2'").unwrap();
        assert_eq!(p2.url, "http://example.com/hello");
        assert_eq!(p2.method, "POST");
        assert_eq!(p2.body_type, "raw");
        assert_eq!(p2.body_raw_lang, "plain");
        assert_eq!(p2.body, "a=1&line1\nline2");

        // 附加短选项值：-XPOST / -H"..." / -I
        let p3 = parse_curl("-XPOST -H\"X-A: 1\" -A MyAgent https://x.com/y").unwrap();
        assert_eq!(p3.method, "POST");
        assert_eq!(header(&p3.headers, "X-A").unwrap().value, "1");
        assert_eq!(header(&p3.headers, "User-Agent").unwrap().value, "MyAgent");
        let p4 = parse_curl("curl -I https://x.com/y").unwrap();
        assert_eq!(p4.method, "HEAD");
        let p5 = parse_curl("curl -H 'Content-Type: application/xml' -d '<a/>' https://x.com/y").unwrap();
        assert_eq!(p5.body_raw_lang, "xml");
    }

    #[test]
    fn parse_curl_rejects_empty() {
        assert!(matches!(parse_curl("   "), Err(PulseError::BadInput(_))));
    }

    // ---------------- 导入：Postman ----------------

    fn postman_sample() -> Value {
        json!({
            "info": { "name": "Demo", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "用户",
                    "item": [
                        {
                            "name": "获取用户",
                            "request": {
                                "method": "GET",
                                "header": [
                                    {"key": "X-Token", "value": "{{token}}"},
                                    {"key": "X-Off", "value": "1", "disabled": true}
                                ],
                                "url": {
                                    "raw": "{{baseUrl}}/users/:id?verbose=true",
                                    "host": ["{{baseUrl}}"],
                                    "path": ["users", ":id"],
                                    "query": [
                                        {"key": "verbose", "value": "true"},
                                        {"key": "off", "value": "1", "disabled": true}
                                    ]
                                },
                                "description": "获取用户信息"
                            }
                        },
                        {
                            "name": "创建用户",
                            "request": {
                                "method": "POST",
                                "header": [{"key": "Content-Type", "value": "application/json"}],
                                "url": "{{baseUrl}}/users",
                                "body": {"mode": "raw", "raw": "{\"name\":\"a\"}", "options": {"raw": {"language": "json"}}},
                                "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "{{token}}"}]}
                            }
                        },
                        {
                            "name": "登录",
                            "request": {
                                "method": "POST",
                                "url": "{{baseUrl}}/login",
                                "body": {"mode": "urlencoded", "urlencoded": [{"key": "user", "value": "a"}, {"key": "disabled", "value": "x", "disabled": true}]},
                                "auth": {"type": "basic", "basic": [{"key": "username", "value": "u"}, {"key": "password", "value": "p"}]}
                            }
                        },
                        {
                            "name": "上传",
                            "request": {
                                "method": "POST",
                                "url": "{{baseUrl}}/upload",
                                "body": {"mode": "formdata", "formdata": [{"key": "file", "type": "file", "src": "C:/a.png"}, {"key": "note", "value": "hi", "type": "text"}]}
                            }
                        },
                        {
                            "name": "APIKey",
                            "request": {
                                "method": "GET",
                                "url": "{{baseUrl}}/key",
                                "auth": {"type": "apikey", "apikey": [{"key": "key", "value": "X-Key"}, {"key": "value", "value": "k123"}, {"key": "in", "value": "query"}]}
                            }
                        }
                    ]
                },
                {
                    "name": "根接口",
                    "request": {"method": "DELETE", "url": "https://api.example.com/v2/root"}
                }
            ],
            "variable": [
                {"key": "baseUrl", "value": "https://api.example.com"},
                {"key": "token", "value": "abc"}
            ]
        })
    }

    #[test]
    fn import_postman_fields_and_conflict_strategies() {
        let conn = setup();
        let content = postman_sample().to_string();
        let r = import_data(&conn, "p1", "postman", &content, "skip", 100).unwrap();
        assert_eq!(r, ImportResult { imported: 6, updated: 0, skipped: 0, folders_created: 1 });

        // 全局变量（collection variable）写入项目全局变量
        let globals: HashMap<String, String> = vars::list_variables(&conn, "p1")
            .unwrap()
            .into_iter()
            .filter(|v| v.scope == "global")
            .map(|v| (v.key, v.value))
            .collect();
        assert_eq!(globals.get("baseUrl").unwrap(), "https://api.example.com");
        assert_eq!(globals.get("token").unwrap(), "abc");

        let folders = db::list_folders(&conn, "p1").unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "用户");

        let specs = db::list_interfaces(&conn, "p1").unwrap();
        assert_eq!(specs.len(), 6);
        let by_name = |n: &str| specs.iter().find(|s| s.name == n).cloned().unwrap();

        let get_user = by_name("获取用户");
        assert_eq!(get_user.method, "GET");
        assert_eq!(get_user.url, "{{baseUrl}}/users/:id");
        assert_eq!(get_user.folder_id.as_deref(), Some(folders[0].id.as_str()));
        assert_eq!(get_user.params.len(), 1);
        assert_eq!(get_user.params[0].key, "verbose");
        assert_eq!(get_user.params[0].value, "true");
        assert!(header(&get_user.headers, "X-Token").is_some());
        assert!(header(&get_user.headers, "X-Off").is_none());
        assert_eq!(get_user.description, "获取用户信息");

        let create_user = by_name("创建用户");
        assert_eq!(create_user.body_type, "raw");
        assert_eq!(create_user.body_raw_lang, "json");
        assert_eq!(create_user.body, r#"{"name":"a"}"#);
        assert_eq!(create_user.auth.kind, "bearer");
        assert_eq!(create_user.auth.token, "{{token}}");

        let login = by_name("登录");
        assert_eq!(login.body_type, "urlencoded");
        assert_eq!(login.body_fields.len(), 1);
        assert_eq!(login.body_fields[0].key, "user");
        assert_eq!(login.body_fields[0].value, "a");
        assert_eq!(login.auth.kind, "basic");
        assert_eq!(login.auth.username, "u");
        assert_eq!(login.auth.password, "p");

        let upload = by_name("上传");
        assert_eq!(upload.body_type, "formData");
        assert_eq!(upload.body_fields.len(), 2);
        let file_field = upload.body_fields.iter().find(|f| f.key == "file").unwrap();
        assert_eq!(file_field.kind, "file");
        assert_eq!(file_field.files, vec!["C:/a.png".to_string()]);
        assert_eq!(upload.body_fields.iter().find(|f| f.key == "note").unwrap().value, "hi");

        let apikey = by_name("APIKey");
        assert_eq!(apikey.auth.kind, "apiKey");
        assert_eq!(apikey.auth.api_key, "X-Key");
        assert_eq!(apikey.auth.api_key_value, "k123");
        assert_eq!(apikey.auth.api_key_in, "query");

        let root = by_name("根接口");
        assert_eq!(root.url, "https://api.example.com/v2/root");
        assert!(root.folder_id.is_none());

        // skip：全部跳过，不新建目录和接口
        let r_skip = import_data(&conn, "p1", "postman", &content, "skip", 200).unwrap();
        assert_eq!(r_skip, ImportResult { imported: 0, updated: 0, skipped: 6, folders_created: 0 });
        assert_eq!(db::list_interfaces(&conn, "p1").unwrap().len(), 6);
        assert_eq!(db::list_folders(&conn, "p1").unwrap().len(), 1);

        // overwrite：更新已有接口，数量不变
        let r_over = import_data(&conn, "p1", "postman", &content, "overwrite", 300).unwrap();
        assert_eq!(r_over, ImportResult { imported: 0, updated: 6, skipped: 0, folders_created: 0 });
        assert_eq!(db::list_interfaces(&conn, "p1").unwrap().len(), 6);
        assert_eq!(db::list_folders(&conn, "p1").unwrap().len(), 1);

        // duplicate：新增副本
        let r_dup = import_data(&conn, "p1", "postman", &content, "duplicate", 400).unwrap();
        assert_eq!(r_dup, ImportResult { imported: 6, updated: 0, skipped: 0, folders_created: 0 });
        assert_eq!(db::list_interfaces(&conn, "p1").unwrap().len(), 12);

        // 无效冲突策略按 skip 处理
        let r_bad = import_data(&conn, "p1", "postman", &content, "weird", 500).unwrap();
        assert_eq!(r_bad.skipped, 6);
        assert_eq!(r_bad.imported, 0);
        // 全局变量重复导入不会重复创建
        assert_eq!(
            vars::list_variables(&conn, "p1").unwrap().iter().filter(|v| v.scope == "global").count(),
            2
        );
    }

    // ---------------- 导入：OpenAPI ----------------

    fn openapi_sample() -> Value {
        json!({
            "openapi": "3.0.3",
            "info": {"title": "用户服务", "version": "1.0.0"},
            "servers": [{"url": "https://api.example.com/v1"}],
            "tags": [{"name": "users"}],
            "paths": {
                "/users/{id}": {
                    "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
                    "get": {
                        "tags": ["users"],
                        "summary": "获取用户",
                        "operationId": "getUser",
                        "parameters": [
                            {"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}},
                            {"name": "verbose", "in": "query", "schema": {"type": "boolean", "example": true}},
                            {"name": "X-Trace", "in": "header", "example": "t1"}
                        ],
                        "responses": {
                            "200": {
                                "description": "OK",
                                "content": {"application/json": {"schema": {"$ref": "#/components/schemas/User"}}}
                            },
                            "404": {"description": "Not found", "content": {"text/plain": {"schema": {"type": "string"}}}},
                            "202": {"description": "Accepted", "content": {"application/json": {"schema": {"type": "object", "properties": {"error": {"type": "string"}}}}}}
                        }
                    }
                },
                "/users": {
                    "post": {
                        "tags": ["users"],
                        "operationId": "createUser",
                        "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/User"}}}},
                        "responses": {
                            "201": {"description": "Created", "content": {"application/json": {"schema": {"type": "object", "properties": {"id": {"type": "integer"}}}}}}
                        },
                        "deprecated": true
                    }
                },
                "/health": {
                    "get": {
                        "responses": {"200": {"description": "OK", "content": {"text/plain": {"schema": {"type": "string"}}}}}
                    }
                }
            },
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "required": ["id"],
                        "properties": {
                            "id": {"type": "integer", "example": 7},
                            "name": {"type": "string"},
                            "active": {"type": "boolean"},
                            "tags": {"type": "array", "items": {"type": "string"}},
                            "profile": {"type": "object", "properties": {"email": {"type": "string"}}}
                        }
                    }
                }
            }
        })
    }

    #[test]
    fn import_openapi_fields_examples_and_base_url() {
        let conn = setup();
        let content = openapi_sample().to_string();
        let r = import_data(&conn, "p1", "openapi", &content, "skip", 100).unwrap();
        assert_eq!(r, ImportResult { imported: 3, updated: 0, skipped: 0, folders_created: 1 });

        let globals: HashMap<String, String> = vars::list_variables(&conn, "p1")
            .unwrap()
            .into_iter()
            .filter(|v| v.scope == "global")
            .map(|v| (v.key, v.value))
            .collect();
        assert_eq!(globals.get("baseUrl").unwrap(), "https://api.example.com/v1");

        let folders = db::list_folders(&conn, "p1").unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "users");

        let specs = db::list_interfaces(&conn, "p1").unwrap();
        assert_eq!(specs.len(), 3);
        let get_user = specs.iter().find(|s| s.name == "获取用户").unwrap();
        assert_eq!(get_user.method, "GET");
        assert_eq!(get_user.url, "{{baseUrl}}/users/{id}");
        assert_eq!(get_user.folder_id.as_deref(), Some(folders[0].id.as_str()));
        assert_eq!(get_user.tags, vec!["users".to_string()]);
        assert_eq!(get_user.params.len(), 1);
        assert_eq!(get_user.params[0].key, "verbose");
        assert_eq!(get_user.params[0].value, "true");
        assert_eq!(get_user.headers.len(), 1);
        assert_eq!(get_user.headers[0].key, "X-Trace");
        assert_eq!(get_user.headers[0].value, "t1");
        assert!(get_user.description.is_empty());

        // 2xx（200 与 202）各生成一份响应示例，404 为 text/plain 不生成
        let examples = docs_c::list_response_examples(&conn, &get_user.id).unwrap();
        assert_eq!(examples.len(), 2);
        assert_eq!(examples[0].status_code, 200);
        assert_eq!(examples[0].name, "OK");
        let body: Value = serde_json::from_str(&examples[0].body).unwrap();
        assert_eq!(body["id"], json!(7));
        assert_eq!(body["name"], json!(""));
        assert_eq!(body["active"], json!(false));
        assert_eq!(body["tags"], json!([""]));
        assert_eq!(body["profile"]["email"], json!(""));
        assert_eq!(examples[1].status_code, 202);
        assert_eq!(examples[1].name, "Accepted");
        let body2: Value = serde_json::from_str(&examples[1].body).unwrap();
        assert_eq!(body2["error"], json!(""));

        let create_user = specs.iter().find(|s| s.name == "createUser").unwrap();
        assert_eq!(create_user.method, "POST");
        assert_eq!(create_user.url, "{{baseUrl}}/users");
        assert_eq!(create_user.body_type, "raw");
        assert_eq!(create_user.body_raw_lang, "json");
        let req_body: Value = serde_json::from_str(&create_user.body).unwrap();
        assert_eq!(req_body["id"], json!(7));
        assert_eq!(create_user.status, "deprecated");
        let create_examples = docs_c::list_response_examples(&conn, &create_user.id).unwrap();
        assert_eq!(create_examples.len(), 1);
        assert_eq!(create_examples[0].status_code, 201);
        let ex_body: Value = serde_json::from_str(&create_examples[0].body).unwrap();
        assert_eq!(ex_body["id"], json!(0));

        let health = specs.iter().find(|s| s.name == "GET /health").unwrap();
        assert!(health.folder_id.is_none());
        assert_eq!(health.body_type, "none");
        assert!(docs_c::list_response_examples(&conn, &health.id).unwrap().is_empty());

        // 再次 skip 导入：全部跳过，不重复创建目录/变量
        let r2 = import_data(&conn, "p1", "openapi", &content, "skip", 200).unwrap();
        assert_eq!(r2, ImportResult { imported: 0, updated: 0, skipped: 3, folders_created: 0 });
        assert_eq!(db::list_interfaces(&conn, "p1").unwrap().len(), 3);
        assert_eq!(db::list_folders(&conn, "p1").unwrap().len(), 1);
        assert_eq!(
            vars::list_variables(&conn, "p1").unwrap().iter().filter(|v| v.scope == "global").count(),
            1
        );
    }

    #[test]
    fn import_swagger2_and_apifox_and_errors() {
        let conn = setup();
        let swagger = json!({
            "swagger": "2.0",
            "info": {"title": "Petstore", "version": "1.0"},
            "host": "petstore.example.com",
            "basePath": "/api",
            "schemes": ["https"],
            "paths": {
                "/pets": {
                    "get": {
                        "summary": "listPets",
                        "parameters": [{"name": "limit", "in": "query", "type": "integer", "default": 10}],
                        "responses": {"200": {"description": "ok", "schema": {"type": "object", "properties": {"id": {"type": "string", "example": "p1"}}}}}
                    },
                    "post": {
                        "summary": "createPet",
                        "consumes": ["application/json"],
                        "parameters": [{"name": "body", "in": "body", "schema": {"type": "object", "properties": {"name": {"type": "string", "example": "dog"}, "age": {"type": "integer"}}}}],
                        "responses": {"201": {"description": "created", "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}}}
                    }
                },
                "/pets/{id}": {
                    "put": {
                        "summary": "updatePet",
                        "consumes": ["application/x-www-form-urlencoded"],
                        "parameters": [{"name": "name", "in": "formData", "type": "string", "default": "x"}],
                        "responses": {"200": {"description": "ok"}}
                    }
                }
            }
        });
        let content = swagger.to_string();
        let r = import_data(&conn, "p1", "openapi", &content, "skip", 100).unwrap();
        assert_eq!(r.imported, 3);
        assert_eq!(r.folders_created, 0);
        let base: String = conn
            .query_row("SELECT value FROM variables WHERE project_id = 'p1' AND scope = 'global' AND key = 'baseUrl'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(base, "https://petstore.example.com/api");
        let specs = db::list_interfaces(&conn, "p1").unwrap();
        let list_pets = specs.iter().find(|s| s.name == "listPets").unwrap();
        assert_eq!(list_pets.params[0].value, "10");
        let list_ex = docs_c::list_response_examples(&conn, &list_pets.id).unwrap();
        assert_eq!(list_ex.len(), 1);
        let ex_body: Value = serde_json::from_str(&list_ex[0].body).unwrap();
        assert_eq!(ex_body["id"], json!("p1"));

        let create_pet = specs.iter().find(|s| s.name == "createPet").unwrap();
        assert_eq!(create_pet.body_type, "raw");
        assert_eq!(create_pet.body_raw_lang, "json");
        let body: Value = serde_json::from_str(&create_pet.body).unwrap();
        assert_eq!(body["name"], json!("dog"));
        assert_eq!(body["age"], json!(0));
        let create_ex = docs_c::list_response_examples(&conn, &create_pet.id).unwrap();
        assert_eq!(create_ex[0].status_code, 201);
        assert_eq!(serde_json::from_str::<Value>(&create_ex[0].body).unwrap()["ok"], json!(false));

        let update_pet = specs.iter().find(|s| s.name == "updatePet").unwrap();
        assert_eq!(update_pet.body_type, "urlencoded");
        assert_eq!(update_pet.body_fields.len(), 1);
        assert_eq!(update_pet.body_fields[0].key, "name");
        assert_eq!(update_pet.body_fields[0].value, "x");

        // Apifox：含 openapi/swagger 字段时复用 OpenAPI 解析（重复按 skip 跳过）
        let r_apifox = import_data(&conn, "p1", "apifox", &content, "skip", 200).unwrap();
        assert_eq!(r_apifox.skipped, 3);
        let apifox_bad = import_data(&conn, "p1", "apifox", r#"{"foo":1}"#, "skip", 300);
        assert!(matches!(apifox_bad, Err(PulseError::BadInput(ref m)) if m.contains("仅支持 Apifox 导出的 OpenAPI/JSON 格式")));

        // 错误场景
        let unsupported = import_data(&conn, "p1", "foo", &content, "skip", 1);
        assert!(matches!(unsupported, Err(PulseError::BadInput(ref m)) if m == "不支持的导入格式：foo"));
        assert!(matches!(import_data(&conn, "p1", "openapi", "   ", "skip", 1), Err(PulseError::BadInput(_))));
        assert!(matches!(import_data(&conn, "p1", "openapi", "not json", "skip", 1), Err(PulseError::BadInput(_))));
        assert!(matches!(import_data(&conn, "p1", "openapi", "{\"a\":1}", "skip", 1), Err(PulseError::BadInput(_))));
        assert!(matches!(import_data(&conn, "ghost", "openapi", &content, "skip", 1), Err(PulseError::NotFound(_))));
    }

    #[test]
    fn import_yapi_array_and_wrapped() {
        let conn = setup();
        let yapi = json!([
            {
                "name": "用户管理",
                "list": [
                    {
                        "title": "获取用户",
                        "method": "GET",
                        "path": "/users/{id}",
                        "req_headers": [{"name": "X-Token", "value": "t", "desc": "令牌"}],
                        "req_query": [{"name": "page", "example": "1", "desc": "页码"}],
                        "res_body": "{\"ok\":true}"
                    },
                    {
                        "title": "创建",
                        "method": "POST",
                        "path": "/users",
                        "req_body_type": "json",
                        "req_body_other": "{\"name\":\"a\"}"
                    },
                    {
                        "title": "上传",
                        "method": "POST",
                        "path": "/upload",
                        "req_body_type": "form",
                        "req_body_form": [
                            {"name": "file", "type": "file", "example": "C:/a.png"},
                            {"name": "desc", "type": "text", "example": "hi"}
                        ]
                    }
                ]
            }
        ]);
        let r = import_data(&conn, "p1", "yapi", &yapi.to_string(), "skip", 100).unwrap();
        assert_eq!(r, ImportResult { imported: 3, updated: 0, skipped: 0, folders_created: 1 });
        let folders = db::list_folders(&conn, "p1").unwrap();
        assert_eq!(folders[0].name, "用户管理");
        let specs = db::list_interfaces(&conn, "p1").unwrap();
        assert_eq!(specs.len(), 3);
        let get_user = specs.iter().find(|s| s.name == "获取用户").unwrap();
        assert_eq!(get_user.url, "http://localhost/users/{id}");
        assert_eq!(get_user.folder_id.as_deref(), Some(folders[0].id.as_str()));
        assert_eq!(get_user.headers[0].key, "X-Token");
        assert_eq!(get_user.headers[0].value, "t");
        assert_eq!(get_user.params[0].key, "page");
        assert_eq!(get_user.params[0].value, "1");
        let examples = docs_c::list_response_examples(&conn, &get_user.id).unwrap();
        assert_eq!(examples.len(), 1);
        assert_eq!(examples[0].status_code, 200);
        assert_eq!(examples[0].content_type, "application/json");

        let create = specs.iter().find(|s| s.name == "创建").unwrap();
        assert_eq!(create.body_type, "raw");
        assert_eq!(create.body_raw_lang, "json");
        assert_eq!(create.body, r#"{"name":"a"}"#);

        let upload = specs.iter().find(|s| s.name == "上传").unwrap();
        assert_eq!(upload.body_type, "formData");
        let file = upload.body_fields.iter().find(|f| f.key == "file").unwrap();
        assert_eq!(file.kind, "file");
        assert_eq!(upload.body_fields.iter().find(|f| f.key == "desc").unwrap().value, "hi");

        // { data: [...] } 包装形式
        let wrapped = json!({"errcode": 0, "data": yapi});
        let r2 = import_data(&conn, "p1", "yapi", &wrapped.to_string(), "skip", 200).unwrap();
        assert_eq!(r2.skipped, 3);
        let bad = import_data(&conn, "p1", "yapi", r#"{"foo":1}"#, "skip", 300);
        assert!(matches!(bad, Err(PulseError::BadInput(_))));
    }

    // ---------------- 导出 ----------------

    fn seed_export_fixture(conn: &Connection) -> String {
        // 目录：用户
        let mut folder = Folder {
            id: "f-users".into(),
            project_id: "p1".into(),
            parent_id: None,
            name: "用户".into(),
            sort_order: 0,
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_folder(conn, &mut folder).unwrap();
        vars::set_global_var(conn, "p1", "baseUrl", "https://api.example.com", 10).unwrap();
        vars::set_global_var(conn, "p1", "token", "abc", 11).unwrap();

        let mut spec = new_spec("p1", 1);
        spec.id = "i-user".into();
        spec.name = "获取用户".into();
        spec.method = "GET".into();
        spec.url = "{{baseUrl}}/users/{id}?from=doc".into();
        spec.params = vec![
            KV { key: "verbose".into(), value: "true".into(), description: "详细".into(), enabled: true, secret: false },
            KV { key: "pipe".into(), value: "a|b".into(), description: "含|竖线\n换行".into(), enabled: true, secret: false },
            KV { key: "disabled".into(), value: "no".into(), description: String::new(), enabled: false, secret: false },
        ];
        spec.headers = vec![KV { key: "X-A".into(), value: "1".into(), description: "头".into(), enabled: true, secret: false }];
        spec.description = "获取用户说明\n\n<script>alert('xss')</script>".into();
        spec.status = "deprecated".into();
        spec.tags = vec!["users".into()];
        spec.owner = "alice".into();
        spec.folder_id = Some("f-users".into());
        spec.updated_at = 2;
        db::upsert_interface(conn, &mut spec).unwrap();
        docs_c::save_response_example(
            conn,
            ResponseExample {
                project_id: "p1".into(),
                interface_id: "i-user".into(),
                name: "成功".into(),
                status_code: 200,
                content_type: "application/json".into(),
                body: r#"{"id":1,"name":"张三"}"#.into(),
                ..Default::default()
            },
            20,
        )
        .unwrap();

        // 根接口：创建订单（raw json + bearer）
        let mut order = new_spec("p1", 1);
        order.id = "i-order".into();
        order.name = "创建订单".into();
        order.method = "POST".into();
        order.url = "https://api.example.com/orders".into();
        order.headers = vec![KV::pair("Content-Type", "application/json")];
        order.body_type = "raw".into();
        order.body_raw_lang = "json".into();
        order.body = "{\"item\":\"book\"}".into();
        order.auth = AuthConfig { kind: "bearer".into(), token: "tok".into(), ..Default::default() };
        order.updated_at = 3;
        db::upsert_interface(conn, &mut order).unwrap();

        // 表单接口
        let mut upload = new_spec("p1", 1);
        upload.id = "i-upload".into();
        upload.name = "上传文件".into();
        upload.method = "POST".into();
        upload.url = "{{baseUrl}}/upload".into();
        upload.body_type = "formData".into();
        upload.body_fields = vec![
            BodyField { key: "file".into(), value: String::new(), kind: "file".into(), files: vec!["C:/a.png".into()], enabled: true },
            BodyField { key: "note".into(), value: "hi".into(), kind: "text".into(), files: vec![], enabled: true },
        ];
        upload.updated_at = 4;
        db::upsert_interface(conn, &mut upload).unwrap();

        docs_c::save_data_model(
            conn,
            DataModel { project_id: "p1".into(), name: "User".into(), description: "用户模型".into(), schema_json: r#"{"type":"object","properties":{"id":{"type":"integer"}}}"#.into(), ..Default::default() },
            30,
        )
        .unwrap();
        docs_c::save_data_model(
            conn,
            DataModel { project_id: "p1".into(), name: "User".into(), description: String::new(), schema_json: r#"{"type":"object","properties":{"name":{"type":"string"}}}"#.into(), ..Default::default() },
            31,
        )
        .unwrap();
        docs_c::save_data_model(
            conn,
            DataModel { project_id: "p1".into(), name: "Broken".into(), schema_json: "not-json".into(), ..Default::default() },
            32,
        )
        .unwrap();
        docs_c::save_common_response(
            conn,
            CommonResponse { project_id: "p1".into(), name: "未授权".into(), status_code: 401, content_type: "application/json".into(), body: r#"{"error":"unauthorized"}"#.into(), ..Default::default() },
            40,
        )
        .unwrap();
        "p1".to_string()
    }

    #[test]
    fn export_openapi_and_postman_are_valid_and_contain_content() {
        let conn = setup();
        seed_export_fixture(&conn);

        // ---- OpenAPI ----
        let openapi_text = export_data(&conn, "p1", "openapi").unwrap();
        let doc: Value = serde_json::from_str(&openapi_text).unwrap();
        assert_eq!(doc["openapi"], json!("3.0.3"));
        assert_eq!(doc["info"]["title"], json!("项目 p1"));
        assert_eq!(doc["info"]["version"], json!("1.0.0"));
        assert_eq!(doc["servers"][0]["url"], json!("https://api.example.com"));
        assert_eq!(doc["tags"][0]["name"], json!("用户"));

        let get_op = &doc["paths"]["/users/{id}"]["get"];
        assert_eq!(get_op["summary"], json!("获取用户"));
        assert_eq!(get_op["deprecated"], json!(true));
        assert_eq!(get_op["x-pulse-owner"], json!("alice"));
        assert_eq!(get_op["tags"], json!(["users"]));
        let params = get_op["parameters"].as_array().unwrap();
        assert!(params.iter().any(|p| p["name"] == "verbose" && p["in"] == "query"));
        assert!(params.iter().any(|p| p["name"] == "id" && p["in"] == "path"));
        assert!(!params.iter().any(|p| p["name"] == "disabled"));
        let resp200 = &get_op["responses"]["200"];
        assert_eq!(resp200["description"], json!("成功"));
        assert_eq!(resp200["content"]["application/json"]["example"]["name"], json!("张三"));

        let post_op = &doc["paths"]["/orders"]["post"];
        assert_eq!(post_op["requestBody"]["content"]["application/json"]["example"]["item"], json!("book"));
        let upload_op = &doc["paths"]["/upload"]["post"];
        assert!(upload_op["requestBody"]["content"]["multipart/form-data"]["schema"]["properties"]["file"].is_object());
        assert!(upload_op["requestBody"]["content"]["multipart/form-data"]["schema"]["properties"]["note"].is_object());

        let schemas = &doc["components"]["schemas"];
        assert!(schemas.get("User").is_some());
        assert!(schemas.get("User_2").is_some());
        assert!(schemas.get("Broken").is_none());

        // ---- Postman ----
        let postman_text = export_data(&conn, "p1", "postman").unwrap();
        let coll: Value = serde_json::from_str(&postman_text).unwrap();
        assert!(coll["info"]["schema"].as_str().unwrap().contains("v2.1.0"));
        assert_eq!(coll["info"]["name"], json!("项目 p1"));
        let vars = coll["variable"].as_array().unwrap();
        assert!(vars.iter().any(|v| v["key"] == "baseUrl" && v["value"] == "https://api.example.com"));
        let items = coll["item"].as_array().unwrap();
        // 目录项（含嵌套接口）与根接口
        let folder_item = items.iter().find(|i| i["name"] == "用户").unwrap();
        let get_item = folder_item["item"].as_array().unwrap().iter().find(|i| i["name"] == "获取用户").unwrap();
        let req = &get_item["request"];
        assert_eq!(req["method"], json!("GET"));
        let raw = req["url"]["raw"].as_str().unwrap();
        assert!(raw.starts_with("{{baseUrl}}/users/{id}"), "raw={raw}");
        assert!(raw.contains("verbose=true"), "raw={raw}");
        assert_eq!(req["url"]["host"], json!(["{{baseUrl}}"]));
        assert_eq!(req["url"]["path"], json!(["users", "{id}"]));
        assert_eq!(get_item["response"][0]["code"], json!(200));
        assert_eq!(get_item["response"][0]["body"], json!(r#"{"id":1,"name":"张三"}"#));

        let order_item = items.iter().find(|i| i["name"] == "创建订单").unwrap();
        assert_eq!(order_item["request"]["auth"]["type"], json!("bearer"));
        assert_eq!(order_item["request"]["body"]["mode"], json!("raw"));
        assert_eq!(order_item["request"]["body"]["options"]["raw"]["language"], json!("json"));
        let upload_item = items.iter().find(|i| i["name"] == "上传文件").unwrap();
        assert_eq!(upload_item["request"]["body"]["mode"], json!("formdata"));

        // ---- Markdown ----
        let md = export_data(&conn, "p1", "markdown").unwrap();
        assert!(md.starts_with("# 项目 p1"));
        assert!(md.contains("## 用户"));
        assert!(md.contains("### GET 获取用户"));
        assert!(md.contains("{{baseUrl}}/users/{id}?from=doc"));
        assert!(md.contains("状态：已废弃"));
        assert!(md.contains("负责人：alice"));
        // 表格转义 | 与换行
        assert!(md.contains("a\\|b"), "md missing escaped pipe");
        assert!(md.contains("含\\|竖线<br>换行"));
        assert!(md.contains("## 全局变量"));
        assert!(md.contains("| baseUrl | https://api.example.com"));
        assert!(md.contains("## 数据模型"));
        assert!(md.contains("### User"));
        assert!(md.contains("## 公共响应"));
        assert!(md.contains("### 未授权（401）"));
        assert!(md.contains("```json"));
        assert!(md.contains("Bearer Token：tok"));

        // ---- HTML ----
        let html = export_data(&conn, "p1", "html").unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<title>项目 p1</title>"));
        assert!(html.contains("获取用户"));
        assert!(html.contains("{{baseUrl}}/users/{id}?from=doc"));
        // 原始 HTML/脚本必须被转义
        assert!(!html.contains("<script>"), "raw script tag leaked");
        assert!(html.contains("&lt;script&gt;alert(&#39;xss&#39;)&lt;/script&gt;"));
        assert!(html.contains("获取用户说明"));
        assert!(!html.contains("<script"));
        assert!(html.contains("User"));
        assert!(html.contains("未授权"));
        assert!(html.contains("<style>"));
        assert!(!html.contains("<link"));

        // 错误场景
        assert!(matches!(export_data(&conn, "p1", "pdf"), Err(PulseError::BadInput(ref m)) if m.contains("不支持的导出格式")));
        assert!(matches!(export_data(&conn, "ghost", "openapi"), Err(PulseError::NotFound(_))));
    }

    #[test]
    fn openapi_export_import_roundtrip_preserves_interface_count() {
        let conn = setup();
        seed_export_fixture(&conn);
        let count_p1 = db::list_interfaces(&conn, "p1").unwrap().len();
        assert_eq!(count_p1, 3);

        let openapi_text = export_data(&conn, "p1", "openapi").unwrap();
        let r = import_data(&conn, "p2", "openapi", &openapi_text, "skip", 500).unwrap();
        assert_eq!(r.imported, count_p1);
        assert_eq!(r.skipped, 0);
        assert_eq!(db::list_interfaces(&conn, "p2").unwrap().len(), count_p1);

        // p2 的 baseUrl 由导出文档 servers 提供
        let base: String = conn
            .query_row("SELECT value FROM variables WHERE project_id = 'p2' AND scope = 'global' AND key = 'baseUrl'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(base, "https://api.example.com");

        // 再导出再导入回 p1：按 skip 全部跳过（匹配键 method + 规范化 path）
        let openapi_p2 = export_data(&conn, "p2", "openapi").unwrap();
        let r2 = import_data(&conn, "p1", "openapi", &openapi_p2, "skip", 600).unwrap();
        assert_eq!(r2.skipped, count_p1);
        assert_eq!(r2.imported, 0);

        // Postman 导出→导入往返（duplicate）也不丢接口
        let postman_text = export_data(&conn, "p1", "postman").unwrap();
        let r3 = import_data(&conn, "p2", "postman", &postman_text, "duplicate", 700).unwrap();
        assert_eq!(r3.imported, count_p1);
        assert_eq!(db::list_interfaces(&conn, "p2").unwrap().len(), count_p1 * 2);
    }

    #[test]
    fn openapi_content_types_and_graphql_export_roundtrip() {
        let conn = setup();
        // urlencoded 与 graphql 接口
        let mut urlenc = new_spec("p1", 1);
        urlenc.id = "i-urlenc".into();
        urlenc.name = "表单登录".into();
        urlenc.method = "POST".into();
        urlenc.url = "{{baseUrl}}/login".into();
        urlenc.body_type = "urlencoded".into();
        urlenc.body_fields = vec![
            BodyField { key: "user".into(), value: "alice".into(), kind: "text".into(), files: vec![], enabled: true },
            BodyField { key: "off".into(), value: "x".into(), kind: "text".into(), files: vec![], enabled: false },
        ];
        db::upsert_interface(&conn, &mut urlenc).unwrap();

        let mut gql = new_spec("p1", 1);
        gql.id = "i-gql".into();
        gql.name = "查询".into();
        gql.method = "POST".into();
        gql.url = "{{baseUrl}}/graphql".into();
        gql.body_type = "graphql".into();
        gql.body = "query { me { id } }".into();
        gql.graphql_variables = r#"{"id":1}"#.into();
        db::upsert_interface(&conn, &mut gql).unwrap();

        let text = export_data(&conn, "p1", "openapi").unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert!(doc["paths"]["/login"]["post"]["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"]["properties"]["user"].is_object());
        assert!(doc["paths"]["/login"]["post"]["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"]["properties"].get("off").is_none());
        assert_eq!(doc["paths"]["/graphql"]["post"]["requestBody"]["content"]["application/json"]["example"]["variables"]["id"], json!(1));

        // 往返导入：urlencoded 字段与 graphql 保留
        let r = import_data(&conn, "p2", "openapi", &text, "skip", 100).unwrap();
        assert_eq!(r.imported, 2);
        let specs = db::list_interfaces(&conn, "p2").unwrap();
        let login = specs.iter().find(|s| s.name == "表单登录").unwrap();
        assert_eq!(login.body_type, "urlencoded");
        assert_eq!(login.body_fields.len(), 1);
        assert_eq!(login.body_fields[0].key, "user");
        assert_eq!(login.body_fields[0].value, "alice");
        let query = specs.iter().find(|s| s.name == "查询").unwrap();
        assert_eq!(query.body_type, "graphql");
        assert_eq!(query.body, "query { me { id } }");
        assert!(query.graphql_variables.contains("\"id\""));
    }

    #[test]
    fn openapi_yaml_import_and_fidelity_export() {
        let conn = setup();
        let yaml = r##"
openapi: 3.1.0
info:
  title: 订单服务
  version: 1.0.0
servers:
  - url: https://api.example.com
paths:
  /orders/{orderId}:
    get:
      summary: 查询订单
      parameters:
        - name: orderId
          in: path
          required: true
          schema: { type: string }
          description: 订单号
        - name: X-Trace
          in: header
          required: false
          schema: { type: string }
          example: trace-1
        - name: verbose
          in: query
          required: true
          schema: { type: boolean }
          example: "true"
      responses:
        "200":
          description: 成功
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/Order"
              example:
                id: "o-1"
                status: PAID
        "404":
          description: 不存在
          content:
            application/json:
              schema:
                type: object
                properties:
                  message: { type: string }
              example:
                message: not found
        "400":
          description: 参数错误
          content:
            application/json:
              example:
                message: bad request
components:
  schemas:
    Order:
      type: object
      properties:
        id:
          type: string
          description: 订单号
        status:
          type: string
          example: PAID
      required: [id, status]
"##;
        let res = import_data(&conn, "p1", "openapi", yaml, "skip", 100).unwrap();
        assert_eq!(res.imported, 1);
        let specs = db::list_interfaces(&conn, "p1").unwrap();
        let spec = &specs[0];
        assert_eq!(spec.method, "GET");
        assert_eq!(spec.url, "{{baseUrl}}/orders/{orderId}");
        assert!(header(&spec.headers, "X-Trace").is_some(), "{:?}", spec.headers);
        // 设计参数：query 类型/必填、path 描述
        let q = spec.design_params.query.iter().find(|p| p.key == "verbose").unwrap();
        assert_eq!(q.param_type, "boolean");
        assert!(q.required);
        let pth = spec.design_params.path.iter().find(|p| p.key == "orderId").unwrap();
        assert!(pth.required);
        assert_eq!(pth.description, "订单号");

        // 多状态码响应与响应结构 Schema（含 $ref 解析）
        let examples = docs_c::list_response_examples(&conn, &spec.id).unwrap();
        assert_eq!(examples.len(), 3, "{:?}", examples.iter().map(|e| e.status_code).collect::<Vec<_>>());
        let ok = examples.iter().find(|e| e.status_code == 200).unwrap();
        assert!(ok.schema_json.contains("\"id\"") && ok.schema_json.contains("\"status\""), "{}", ok.schema_json);
        let err404 = examples.iter().find(|e| e.status_code == 404).unwrap();
        assert!(err404.schema_json.contains("message"));

        // 导出 OpenAPI 3.0 JSON：请求头参数、多响应与响应 schema 均保留
        let json_text = export_data(&conn, "p1", "openapi").unwrap();
        let doc: Value = serde_json::from_str(&json_text).unwrap();
        let op = &doc["paths"]["/orders/{orderId}"]["get"];
        let params = op["parameters"].as_array().unwrap();
        assert!(params.iter().any(|p| p["in"] == "header" && p["name"] == "X-Trace"), "{params:?}");
        assert!(params.iter().any(|p| p["in"] == "query" && p["name"] == "verbose" && p["required"] == true));
        assert!(op["responses"]["200"].is_object());
        assert!(op["responses"]["404"].is_object());
        assert!(op["responses"]["400"].is_object());
        assert!(op["responses"]["404"]["content"]["application/json"]["schema"].is_object());

        // 导出 OpenAPI 3.1 YAML，并可再次被导入（往返）
        let yaml_text = export_data(&conn, "p1", "openapi-yaml").unwrap();
        assert!(yaml_text.contains("openapi: 3.1.0"), "{yaml_text}");
        assert!(yaml_text.contains("X-Trace"));
        let res2 = import_data(&conn, "p2", "openapi", &yaml_text, "skip", 200).unwrap();
        assert_eq!(res2.imported, 1);
        let p2_specs = db::list_interfaces(&conn, "p2").unwrap();
        let s2 = &p2_specs[0];
        let p2_examples = docs_c::list_response_examples(&conn, &s2.id).unwrap();
        assert_eq!(p2_examples.len(), 3, "多响应状态码往返保留");
        assert!(header(&s2.headers, "X-Trace").is_some());
    }

    #[test]
    fn export_scope_filters_and_model_refs_become_schema_refs() {
        let conn = setup();
        let model = docs_c::save_data_model(
            &conn,
            DataModel {
                id: "m1".into(),
                project_id: "p1".into(),
                name: "OrderReq".into(),
                schema_json: r#"{"type":"object","properties":{"sku":{"type":"string"}}}"#.into(),
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let mut f1 = Folder { id: "f1".into(), project_id: "p1".into(), parent_id: None, name: "订单".into(), sort_order: 0, created_at: 1, updated_at: 1 };
        db::upsert_folder(&conn, &mut f1).unwrap();
        let mut f2 = Folder { id: "f2".into(), project_id: "p1".into(), parent_id: Some("f1".into()), name: "子目录".into(), sort_order: 0, created_at: 1, updated_at: 1 };
        db::upsert_folder(&conn, &mut f2).unwrap();
        let mut a = new_spec("p1", 1);
        a.id = "i1".into();
        a.name = "创建订单".into();
        a.method = "POST".into();
        a.url = "{{baseUrl}}/order".into();
        a.folder_id = Some("f2".into());
        a.body_type = "raw".into();
        a.body_raw_lang = "json".into();
        a.body = r#"{"sku":"x"}"#.into();
        a.design_params.body_schema = format!(
            r#"{{"type":"object","x-pulse-model-ref":"{}","x-pulse-model-name":"OrderReq","properties":{{"sku":{{"type":"string"}}}}}}"#,
            model.id
        );
        db::upsert_interface(&conn, &mut a).unwrap();
        let mut b = new_spec("p1", 1);
        b.id = "i2".into();
        b.name = "其他".into();
        b.method = "GET".into();
        b.url = "{{baseUrl}}/other".into();
        db::upsert_interface(&conn, &mut b).unwrap();

        // 目录过滤（含子目录）
        let scoped = export_data_scoped(
            &conn,
            "p1",
            "openapi",
            &ExportScope { folder_id: Some("f1".into()), interface_ids: None },
        )
        .unwrap();
        let doc: Value = serde_json::from_str(&scoped).unwrap();
        assert!(doc["paths"]["/order"].is_object());
        assert!(doc["paths"]["/other"].is_null());
        // 模型引用转换为标准 $ref
        let body_ref = &doc["paths"]["/order"]["post"]["requestBody"]["content"]["application/json"]["schema"]["$ref"];
        assert_eq!(body_ref, "#/components/schemas/OrderReq");
        assert!(doc["components"]["schemas"]["OrderReq"]["properties"]["sku"].is_object());
        assert!(doc["components"]["schemas"]["OrderReq"].get("x-pulse-model-ref").is_none());

        // 接口 ID 过滤
        let scoped2 = export_data_scoped(
            &conn,
            "p1",
            "openapi",
            &ExportScope { folder_id: None, interface_ids: Some(vec!["i2".into()]) },
        )
        .unwrap();
        let doc2: Value = serde_json::from_str(&scoped2).unwrap();
        assert!(doc2["paths"]["/other"].is_object());
        assert!(doc2["paths"]["/order"].is_null());
    }
}
