//! 由已构建的请求生成等价代码：cURL / fetch / axios / Python requests。
//!
//! 生成结果与实际发送的请求一致（已完成变量替换、公共参数与 Cookie 注入），但不会执行前后置脚本。

use std::collections::HashMap;

use crate::error::{PulseError, PulseResult};
use crate::http::{self, BuiltRequest};
use crate::models::RequestPayload;

/// 支持的代码语言（用于前端页签与校验）。
pub const LANGS: [&str; 4] = ["curl", "fetch", "axios", "python"];

pub fn render(
    lang: &str,
    built: &BuiltRequest,
    payload: &RequestPayload,
    vars: &HashMap<String, String>,
    follow_redirects: bool,
    ssl_verify: bool,
) -> PulseResult<String> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "curl" => http::curl_from(built, payload, vars, follow_redirects, ssl_verify),
        "fetch" => Ok(render_fetch(built)),
        "axios" => Ok(render_axios(built)),
        "python" | "requests" => Ok(render_python(built)),
        other => Err(PulseError::BadInput(format!(
            "不支持的代码语言：{other}（可选：{}）",
            LANGS.join(" / ")
        ))),
    }
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn timeout_ms(built: &BuiltRequest) -> u64 {
    built.timeout.map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn body_text(built: &BuiltRequest) -> Option<String> {
    let bytes = built.body.as_ref()?;
    String::from_utf8(bytes.clone()).ok()
}

fn header_lines(built: &BuiltRequest, indent: &str, quote: fn(&str) -> String) -> Vec<String> {
    built
        .headers
        .iter()
        .map(|(k, v)| format!("{indent}{}: {}", quote(k), quote(v)))
        .collect()
}

fn render_fetch(built: &BuiltRequest) -> String {
    let mut out = String::new();
    out.push_str(&format!("const response = await fetch({}, {{\n", js_str(&built.url)));
    out.push_str(&format!("  method: {},\n", js_str(built.method.as_str())));
    if !built.headers.is_empty() {
        out.push_str("  headers: {\n");
        for line in header_lines(built, "    ", js_str) {
            out.push_str(&line);
            out.push_str(",\n");
        }
        out.push_str("  },\n");
    }
    match body_text(built) {
        Some(text) => out.push_str(&format!("  body: {},\n", js_str(&text))),
        None if built.body.is_some() => {
            out.push_str("  // 请求体为二进制内容，代码生成未包含\n")
        }
        None => {}
    }
    let ms = timeout_ms(built);
    if ms > 0 {
        out.push_str(&format!("  signal: AbortSignal.timeout({ms}),\n"));
    }
    out.push_str("});\n\n");
    out.push_str("console.log(response.status);\n");
    out.push_str("console.log(await response.text());\n");
    out
}

fn render_axios(built: &BuiltRequest) -> String {
    let mut out = String::new();
    out.push_str("import axios from \"axios\";\n\n");
    out.push_str("const { data, status } = await axios({\n");
    out.push_str(&format!(
        "  method: {},\n",
        js_str(&built.method.as_str().to_ascii_lowercase())
    ));
    out.push_str(&format!("  url: {},\n", js_str(&built.url)));
    if !built.headers.is_empty() {
        out.push_str("  headers: {\n");
        for line in header_lines(built, "    ", js_str) {
            out.push_str(&line);
            out.push_str(",\n");
        }
        out.push_str("  },\n");
    }
    match body_text(built) {
        Some(text) => {
            let is_json = built
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("json"));
            if is_json && serde_json::from_str::<serde_json::Value>(&text).is_ok() {
                out.push_str(&format!("  data: {},\n", text.trim()));
            } else {
                out.push_str(&format!("  data: {},\n", js_str(&text)));
            }
        }
        None if built.body.is_some() => {
            out.push_str("  // 请求体为二进制内容，代码生成未包含\n")
        }
        None => {}
    }
    let ms = timeout_ms(built);
    if ms > 0 {
        out.push_str(&format!("  timeout: {ms},\n"));
    }
    out.push_str("});\n\n");
    out.push_str("console.log(status, data);\n");
    out
}

fn render_python(built: &BuiltRequest) -> String {
    let mut out = String::new();
    out.push_str("import requests\n\n");
    out.push_str(&format!("url = {}\n", js_str(&built.url)));
    if !built.headers.is_empty() {
        out.push_str("headers = {\n");
        for line in header_lines(built, "    ", js_str) {
            out.push_str(&line);
            out.push_str(",\n");
        }
        out.push_str("}\n");
    }
    let ms = timeout_ms(built);
    let timeout = if ms > 0 {
        format!(", timeout={}", ((ms as f64) / 1000.0).ceil().max(1.0) as u64)
    } else {
        String::new()
    };
    let has_headers = !built.headers.is_empty();
    match body_text(built) {
        Some(text) => {
            out.push_str(&format!("payload = {}\n\n", js_str(&text)));
            out.push_str(&format!(
                "response = requests.request({}{}{}{})\n",
                js_str(built.method.as_str()),
                ", url",
                if has_headers { ", headers=headers" } else { "" },
                format!(", data=payload{timeout}")
            ));
        }
        None if built.body.is_some() => {
            out.push_str("# 请求体为二进制内容，代码生成未包含\n\n");
            out.push_str(&format!(
                "response = requests.request({}{}{})\n",
                js_str(built.method.as_str()),
                ", url",
                if has_headers { ", headers=headers" } else { "" }
            ));
        }
        None => {
            out.push('\n');
            out.push_str(&format!(
                "response = requests.request({}{}{}{})\n",
                js_str(built.method.as_str()),
                ", url",
                if has_headers { ", headers=headers" } else { "" },
                timeout
            ));
        }
    }
    out.push_str("\nprint(response.status_code)\n");
    out.push_str("print(response.text)\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::Method;

    fn built(body: Option<&str>) -> BuiltRequest {
        BuiltRequest {
            method: Method::POST,
            url: "https://api.example.com/v1/users?x=1".into(),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Trace".into(), "t\"1".into()),
            ],
            body: body.map(|b| b.as_bytes().to_vec()),
            timeout: Some(std::time::Duration::from_secs(30)),
            unresolved: vec![],
            digest: None,
        }
    }

    fn payload() -> RequestPayload {
        RequestPayload {
            base_url_override: String::new(),
            request_id: "r1".into(),
            project_id: None,
            interface_id: None,
            name: "t".into(),
            method: "POST".into(),
            url: "https://api.example.com/v1/users?x=1".into(),
            headers: vec![],
            auth: Default::default(),
            body_type: "raw".into(),
            body_raw_lang: "json".into(),
            body: "{}".into(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            env_id: None,
            timeout_ms: None,
            follow_redirects: None,
            ssl_verify: None,
            save_history: None,
            temp_vars: vec![],
        }
    }

    #[test]
    fn fetch_and_axios_include_method_url_headers_and_body() {
        let b = built(Some(r#"{"a":1}"#));
        let f = render("fetch", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(f.contains("await fetch(\"https://api.example.com/v1/users?x=1\""));
        assert!(f.contains("method: \"POST\""));
        assert!(f.contains("\"X-Trace\": \"t\\\"1\""));
        assert!(f.contains("body: \"{\\\"a\\\":1}\""));
        assert!(f.contains("AbortSignal.timeout(30000)"));

        let a = render("axios", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(a.contains("import axios"));
        assert!(a.contains("method: \"post\""));
        assert!(a.contains("data: {\"a\":1}"));
        assert!(a.contains("timeout: 30000"));
    }

    #[test]
    fn python_uses_raw_string_body_and_timeout() {
        let b = built(Some(r#"{"a":1}"#));
        let p = render("python", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(p.contains("import requests"));
        assert!(p.contains("payload = \"{\\\"a\\\":1}\""));
        assert!(p.contains("requests.request(\"POST\", url, headers=headers, data=payload, timeout=30)"));
    }

    #[test]
    fn get_without_body_omits_body_fields() {
        let mut b = built(None);
        b.method = Method::GET;
        b.headers.clear();
        let f = render("fetch", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(!f.contains("body:"));
        assert!(!f.contains("headers:"));
        let p = render("python", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(p.contains("requests.request(\"GET\", url, timeout=30)"));
    }

    #[test]
    fn curl_is_delegated_and_unknown_language_errors() {
        let b = built(None);
        let c = render("curl", &b, &payload(), &HashMap::new(), true, true).unwrap();
        assert!(c.contains("curl -X 'POST'"));
        let err = render("ruby", &b, &payload(), &HashMap::new(), true, true).unwrap_err();
        assert!(err.to_string().contains("不支持的代码语言"));
    }
}
