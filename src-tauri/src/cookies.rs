use std::collections::HashSet;

use crate::models::Cookie;

/// Result of parsing one \`Set-Cookie\` response header (before it is stored in a project).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSetCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    /// Unix milliseconds; \`None\` means a session cookie.
    pub expires_at: Option<i64>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: String,
}

/// RFC 6265 default-path: the request path up to (excluding) its right-most \`/\`, at least \`/\`.
fn default_cookie_path(request_path: &str) -> String {
    if !request_path.starts_with('/') {
        return "/".into();
    }
    match request_path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(idx) => request_path[..idx].to_string(),
    }
}

fn is_valid_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > 253 {
        return false;
    }
    let mut has_alnum = false;
    for c in domain.chars() {
        if c.is_ascii_alphanumeric() {
            has_alnum = true;
        } else if c != '-' && c != '.' {
            return false;
        }
    }
    has_alnum && !domain.contains("..")
}

/// Parse an HTTP date (RFC 7231 IMF-fixdate, RFC 850, asctime and numeric offsets) into unix ms.
fn parse_http_date(value: &str) -> Option<i64> {
    let s = value.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(s) {
        return Some(dt.timestamp_millis());
    }
    for fmt in ["%a, %d %b %Y %H:%M:%S %z", "%a, %d-%b-%Y %H:%M:%S %z"] {
        if let Ok(dt) = chrono::DateTime::parse_from_str(s, fmt) {
            return Some(dt.timestamp_millis());
        }
    }
    const NAIVE_FORMATS: [&str; 4] = [
        "%a, %d %b %Y %H:%M:%S GMT",
        "%a, %d-%b-%Y %H:%M:%S GMT",
        "%A, %d-%b-%y %H:%M:%S GMT",
        "%a %b %e %H:%M:%S %Y",
    ];
    for fmt in NAIVE_FORMATS {
        if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            return Some(ndt.and_utc().timestamp_millis());
        }
    }
    None
}

/// Parse a \`Set-Cookie\` header value against the request URL that produced it.
///
/// Name/attribute names are case-insensitive; the first \`name=value\` segment is required.
/// \`Max-Age\` takes precedence over \`Expires\`; a non-positive \`Max-Age\` yields an already
/// expired timestamp (\`now_ms - 1\`). Missing Domain/Path fall back to the request host and the
/// RFC 6265 default path.
pub fn parse_set_cookie(header: &str, request_url: &url::Url, now_ms: i64) -> Option<ParsedSetCookie> {
    let mut parts = header.split(';');
    let first = parts.next()?.trim();
    let (raw_name, raw_value) = first.split_once('=')?;
    let name = raw_name.trim();
    if name.is_empty() {
        return None;
    }
    let value = raw_value.trim().to_string();

    let host = request_url
        .host_str()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let mut domain = host;
    let mut path = default_cookie_path(request_url.path());
    let mut max_age_ms: Option<i64> = None;
    let mut expires_ms: Option<i64> = None;
    let mut http_only = false;
    let mut secure = false;
    let mut same_site = String::new();

    for raw_attr in parts {
        let attr = raw_attr.trim();
        if attr.is_empty() {
            continue;
        }
        let (key, val) = match attr.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim()),
            None => (attr.to_ascii_lowercase(), ""),
        };
        match key.as_str() {
            "domain" => {
                let d = val.trim_matches('.').trim().to_ascii_lowercase();
                if is_valid_domain(&d) {
                    domain = d;
                }
            }
            "path" => {
                if val.starts_with('/') {
                    path = val.to_string();
                }
            }
            "max-age" => {
                if let Ok(secs) = val.parse::<i64>() {
                    if secs <= 0 {
                        max_age_ms = Some(now_ms.saturating_sub(1));
                    } else {
                        max_age_ms = Some(now_ms.saturating_add(secs.saturating_mul(1000)));
                    }
                }
            }
            "expires" => {
                if let Some(ms) = parse_http_date(val) {
                    expires_ms = Some(ms);
                }
            }
            "httponly" => http_only = true,
            "secure" => secure = true,
            "samesite" => {
                same_site = match val.to_ascii_lowercase().as_str() {
                    "lax" => "Lax".to_string(),
                    "strict" => "Strict".to_string(),
                    "none" => "None".to_string(),
                    _ => val.to_string(),
                };
            }
            _ => {}
        }
    }

    Some(ParsedSetCookie {
        name: name.to_string(),
        value,
        domain,
        path,
        expires_at: max_age_ms.or(expires_ms),
        http_only,
        secure,
        same_site,
    })
}

/// Case-insensitive RFC 6265 domain match: exact host or a subdomain of \`domain\`.
pub(crate) fn domain_matches(host: &str, domain: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let domain = domain.trim().trim_matches('.').to_ascii_lowercase();
    if host.is_empty() || domain.is_empty() {
        return false;
    }
    if host == domain {
        return true;
    }
    let host_bytes = host.as_bytes();
    host.len() > domain.len()
        && host.ends_with(&domain)
        && host_bytes[host.len() - domain.len() - 1] == b'.'
}

/// RFC 6265 path match: \`cookie_path\` is a prefix of \`request_path\` on a segment boundary
/// (equal, ends with \`/\`, or the request's next byte is \`/\`).
pub(crate) fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    let request_path = if request_path.is_empty() { "/" } else { request_path };
    let cookie_path = if cookie_path.is_empty() { "/" } else { cookie_path };
    if !cookie_path.starts_with('/') {
        return false;
    }
    if request_path == cookie_path {
        return true;
    }
    if !request_path.starts_with(cookie_path) {
        return false;
    }
    if cookie_path.ends_with('/') {
        return true;
    }
    request_path.as_bytes().get(cookie_path.len()) == Some(&b'/')
}

/// Build the \`Cookie\` request header value for \`url\` from candidate cookies.
///
/// Enabled, unexpired cookies whose domain/path match and whose \`secure\` flag is compatible
/// with the URL scheme are sent, most specific path first; duplicate names keep the first
/// (most specific) value.
pub fn cookie_header_for(url: &url::Url, cookies: &[Cookie], now_ms: i64) -> Option<String> {
    let host = url.host_str()?;
    let is_https = url.scheme().eq_ignore_ascii_case("https");
    let request_path = if url.path().is_empty() { "/" } else { url.path() };
    let mut matched: Vec<&Cookie> = cookies
        .iter()
        .filter(|c| c.enabled)
        .filter(|c| c.expires_at.map(|e| e > now_ms).unwrap_or(true))
        .filter(|c| !c.secure || is_https)
        .filter(|c| domain_matches(host, &c.domain))
        .filter(|c| path_matches(request_path, &c.path))
        .collect();
    matched.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
    let mut seen: HashSet<&str> = HashSet::new();
    let mut parts: Vec<String> = Vec::new();
    for c in matched {
        let name = c.name.trim();
        if name.is_empty() || !seen.insert(name) {
            continue;
        }
        parts.push(format!("{}={}", name, c.value));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

/// Best-effort Content-Type from a filename extension (used for binary/multipart file parts).
pub fn guess_content_type(filename: &str) -> &'static str {
    let ext = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("html") | Some("htm") => "text/html",
        Some("txt") => "text/plain",
        Some("js") | Some("mjs") => "application/javascript",
        Some("css") => "text/css",
        Some("csv") => "text/csv",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Convert a parsed \`Set-Cookie\` into a project cookie row (id left empty for the DB layer).
pub fn cookie_from_set_cookie(parsed: ParsedSetCookie, project_id: &str, now_ms: i64) -> Cookie {
    Cookie {
        id: String::new(),
        project_id: project_id.to_string(),
        domain: parsed.domain,
        name: parsed.name,
        value: parsed.value,
        path: if parsed.path.is_empty() { "/".into() } else { parsed.path },
        expires_at: parsed.expires_at,
        http_only: parsed.http_only,
        secure: parsed.secure,
        same_site: parsed.same_site,
        enabled: true,
        created_at: now_ms,
        updated_at: now_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str, domain: &str, path: &str) -> Cookie {
        Cookie {
            id: format!("id-{name}"),
            project_id: "p1".into(),
            domain: domain.into(),
            name: name.into(),
            value: value.into(),
            path: path.into(),
            expires_at: None,
            http_only: false,
            secure: false,
            same_site: String::new(),
            enabled: true,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn parse_set_cookie_attributes_and_defaults() {
        let url = url::Url::parse("https://api.example.com/v1/items?x=1").unwrap();
        let now = 1_000_000i64;
        let parsed = parse_set_cookie(
            "sid=abc 123; Domain=.Example.COM; Path=/v1; HttpOnly; Secure; SameSite=lax; Max-Age=3600",
            &url,
            now,
        )
        .unwrap();
        assert_eq!(parsed.name, "sid");
        assert_eq!(parsed.value, "abc 123");
        assert_eq!(parsed.domain, "example.com");
        assert_eq!(parsed.path, "/v1");
        assert_eq!(parsed.expires_at, Some(now + 3_600_000));
        assert!(parsed.http_only);
        assert!(parsed.secure);
        assert_eq!(parsed.same_site, "Lax");

        // 缺省 Domain/Path 回退到请求 host 与 RFC 6265 默认路径（去掉最后一个 '/' 及之后部分）
        let deepl = url::Url::parse("https://sub.example.com/a/b/c?q=1").unwrap();
        let p2 = parse_set_cookie("token=xyz", &deepl, now).unwrap();
        assert_eq!(p2.domain, "sub.example.com");
        assert_eq!(p2.path, "/a/b");
        assert_eq!(p2.expires_at, None);
        assert!(!p2.http_only && !p2.secure);
        assert_eq!(p2.same_site, "");

        // 只有一段路径时默认路径为 "/"
        let short = url::Url::parse("http://example.com/only").unwrap();
        let p3 = parse_set_cookie("a=1", &short, now).unwrap();
        assert_eq!(p3.path, "/");
        assert_eq!(p3.domain, "example.com");

        // 非 '/' 开头的 Path 被忽略（保持默认路径）；非法/空 Domain 被忽略（回退 host）
        let p4 = parse_set_cookie("a=1; Path=relative; Domain=bad domain!; Secure", &deepl, now).unwrap();
        assert_eq!(p4.path, "/a/b");
        assert_eq!(p4.domain, "sub.example.com");
        assert!(p4.secure);

        // 带引号的值原样保留；属性名大小写不敏感
        let p5 = parse_set_cookie(r#"q="hello world"; sAmEsItE=STRICT; HTTPONLY"#, &url, now).unwrap();
        assert_eq!(p5.value, r#""hello world""#);
        assert_eq!(p5.same_site, "Strict");
        assert!(p5.http_only);

        // SameSite=None 规范化；未知值保持原样
        assert_eq!(parse_set_cookie("a=1; SameSite=NONE", &url, now).unwrap().same_site, "None");
        assert_eq!(parse_set_cookie("a=1; SameSite=weird", &url, now).unwrap().same_site, "weird");
        assert_eq!(parse_set_cookie("a=1; SameSite", &url, now).unwrap().same_site, "");

        // 缺少 name 或缺少 '=' 的头部无效
        assert!(parse_set_cookie("=v; Path=/", &url, now).is_none());
        assert!(parse_set_cookie("; Path=/", &url, now).is_none());
        assert!(parse_set_cookie("novalue", &url, now).is_none());
        assert!(parse_set_cookie("", &url, now).is_none());
    }

    #[test]
    fn parse_set_cookie_expires_and_max_age_precedence() {
        let url = url::Url::parse("https://example.com/").unwrap();
        let now = 5_000i64;
        let utc_2099 = chrono::NaiveDate::from_ymd_opt(2099, 10, 21)
            .unwrap()
            .and_hms_opt(7, 28, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis();

        // 常见 HTTP 日期格式都能解析
        let p1 = parse_set_cookie("a=1; Expires=Wed, 21 Oct 2099 07:28:00 GMT", &url, now).unwrap();
        assert_eq!(p1.expires_at, Some(utc_2099));
        let p2 = parse_set_cookie("a=1; Expires=Wed, 21-Oct-2099 07:28:00 GMT", &url, now).unwrap();
        assert_eq!(p2.expires_at, Some(utc_2099));
        let utc_1999 = chrono::NaiveDate::from_ymd_opt(1999, 10, 21)
            .unwrap()
            .and_hms_opt(7, 28, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis();
        let p3 = parse_set_cookie("a=1; Expires=Thursday, 21-Oct-99 07:28:00 GMT", &url, now).unwrap();
        assert_eq!(p3.expires_at, Some(utc_1999));
        let p4 = parse_set_cookie("a=1; Expires=Thu Oct 21 07:28:00 1999", &url, now).unwrap();
        assert_eq!(p4.expires_at, Some(utc_1999));

        // 解析失败忽略 Expires → 会话 Cookie
        assert_eq!(parse_set_cookie("a=1; Expires=not a date", &url, now).unwrap().expires_at, None);

        // Max-Age 优先级高于 Expires（与出现顺序无关）
        let p5 = parse_set_cookie("a=1; Expires=Wed, 21 Oct 2099 07:28:00 GMT; Max-Age=60", &url, now).unwrap();
        assert_eq!(p5.expires_at, Some(now + 60_000));
        let p6 = parse_set_cookie("a=1; Max-Age=60; Expires=Wed, 21 Oct 2099 07:28:00 GMT", &url, now).unwrap();
        assert_eq!(p6.expires_at, Some(now + 60_000));

        // Max-Age <= 0 视为已过期（now - 1），即使同时带一个未来的 Expires
        let p7 = parse_set_cookie("a=1; Expires=Wed, 21 Oct 2099 07:28:00 GMT; Max-Age=0", &url, now).unwrap();
        assert_eq!(p7.expires_at, Some(now - 1));
        let p8 = parse_set_cookie("a=1; Max-Age=-5", &url, now).unwrap();
        assert_eq!(p8.expires_at, Some(now - 1));

        // 非法 Max-Age 被忽略，回退到 Expires
        let p9 = parse_set_cookie("a=1; Max-Age=abc; Expires=Wed, 21 Oct 2099 07:28:00 GMT", &url, now).unwrap();
        assert_eq!(p9.expires_at, Some(utc_2099));
    }

    #[test]
    fn cookie_header_matching_boundaries_secure_expiry_and_order() {
        let now = 10_000i64;
        let url = url::Url::parse("https://api.example.com/api/users").unwrap();

        let root = cookie("root", "1", "example.com", "/");
        let api = cookie("api", "2", "api.example.com", "/api");
        let deep = cookie("deep", "3", "api.example.com", "/api/users");
        let sibling = cookie("sibling", "4", "api.example.com", "/apix");
        let other = cookie("other", "5", "notexample.com", "/");
        let wildcard = cookie("wild", "6", "%", "/");
        let secure = Cookie { secure: true, ..cookie("sec", "7", "example.com", "/") };
        let mut expired = cookie("expired", "8", "example.com", "/");
        expired.expires_at = Some(now - 1);
        let mut invalid_now = cookie("edge", "9", "example.com", "/");
        invalid_now.expires_at = Some(now); // expires_at must be strictly greater than now
        let future = Cookie { expires_at: Some(now + 1000), ..cookie("future", "10", "example.com", "/") };
        let disabled = Cookie { enabled: false, ..cookie("disabled", "11", "example.com", "/") };
        let all = vec![
            root.clone(),
            api.clone(),
            sibling.clone(),
            other.clone(),
            wildcard.clone(),
            secure.clone(),
            expired.clone(),
            invalid_now.clone(),
            deep.clone(),
            future.clone(),
            disabled.clone(),
        ];

        // 精确域/子域匹配、路径边界（/api 不匹配 /apix）、secure 在 https 下发送、过期/禁用跳过；
        // 按 path 长度降序
        let header = cookie_header_for(&url, &all, now).unwrap();
        assert_eq!(header, "deep=3; api=2; root=1; sec=7; future=10");

        // http 下 secure Cookie 不发送
        let http_url = url::Url::parse("http://api.example.com/api/users").unwrap();
        let http_header = cookie_header_for(&http_url, &all, now).unwrap();
        assert_eq!(http_header, "deep=3; api=2; root=1; future=10");

        // 主机大小写不敏感
        let upper = url::Url::parse("https://API.Example.COM/api/users").unwrap();
        assert_eq!(cookie_header_for(&upper, &all, now).unwrap(), header);

        // 同名保留最具体路径（先出现）的值
        let dup_short = cookie("dup", "short", "api.example.com", "/api");
        let dup_long = cookie("dup", "long", "api.example.com", "/api/users");
        let dup_header = cookie_header_for(&url, &[dup_short.clone(), dup_long.clone()], now).unwrap();
        assert_eq!(dup_header, "dup=long");
        let dup_header2 = cookie_header_for(&url, &[dup_long, dup_short], now).unwrap();
        assert_eq!(dup_header2, "dup=long");

        // 全部不匹配/被过滤时返回 None
        assert_eq!(cookie_header_for(&url, &[sibling, other, wildcard, expired, invalid_now, disabled], now), None);
        assert_eq!(cookie_header_for(&url, &[], now), None);

        // 根路径 Cookie 匹配任意路径；/api 边界包含 /api 与 /api/ 但不包含 /apix
        assert!(path_matches("/api", "/api"));
        assert!(path_matches("/api/", "/api"));
        assert!(path_matches("/api/users", "/api"));
        assert!(!path_matches("/apix", "/api"));
        assert!(path_matches("/anything", "/"));
        assert!(!path_matches("/api", "api"));
    }

    #[test]
    fn guess_content_type_maps_extensions_and_falls_back_to_octet_stream() {
        for (file, expected) in [
            ("a.json", "application/json"),
            ("A.JSON", "application/json"),
            ("config.xml", "application/xml"),
            ("index.html", "text/html"),
            ("index.htm", "text/html"),
            ("readme.txt", "text/plain"),
            ("app.js", "application/javascript"),
            ("mod.mjs", "application/javascript"),
            ("style.css", "text/css"),
            ("data.csv", "text/csv"),
            ("logo.png", "image/png"),
            ("photo.jpg", "image/jpeg"),
            ("photo.JPEG", "image/jpeg"),
            ("anim.gif", "image/gif"),
            ("pic.webp", "image/webp"),
            ("icon.svg", "image/svg+xml"),
            ("doc.pdf", "application/pdf"),
            ("bundle.zip", "application/zip"),
            ("blob.bin", "application/octet-stream"),
            ("noext", "application/octet-stream"),
            ("archive.tar.gz", "application/octet-stream"),
        ] {
            assert_eq!(guess_content_type(file), expected, "{file}");
        }
    }

    #[test]
    fn cookie_from_set_cookie_fills_defaults() {
        let url = url::Url::parse("https://example.com/a/b").unwrap();
        let parsed = parse_set_cookie("sid=v; HttpOnly", &url, 123).unwrap();
        let c = cookie_from_set_cookie(parsed, "p1", 123);
        assert!(c.id.is_empty());
        assert_eq!(c.project_id, "p1");
        assert_eq!(c.domain, "example.com");
        assert_eq!(c.name, "sid");
        assert_eq!(c.value, "v");
        assert_eq!(c.path, "/a");
        assert_eq!(c.expires_at, None);
        assert!(c.http_only);
        assert!(!c.secure);
        assert_eq!(c.same_site, "");
        assert!(c.enabled);
        assert_eq!(c.created_at, 123);
        assert_eq!(c.updated_at, 123);
    }
}
