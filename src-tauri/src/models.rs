use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}
fn default_method() -> String {
    "GET".into()
}
fn default_body_type() -> String {
    "none".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KV {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 敏感值标记（环境变量 / 公共参数）：界面掩码、导出时可剔除
    #[serde(default)]
    pub secret: bool,
}

impl Default for KV {
    fn default() -> Self {
        Self { key: String::new(), value: String::new(), description: String::new(), enabled: true, secret: false }
    }
}

impl KV {
    pub fn pair(key: &str, value: &str) -> Self {
        Self { key: key.into(), value: value.into(), description: String::new(), enabled: true, secret: false }
    }
}

/// One row of the structured body editors (urlencoded / form-data).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BodyField {
    pub key: String,
    /// Text value used when `kind == "text"`.
    pub value: String,
    /// `"text"` (default) or `"file"`.
    pub kind: String,
    /// File paths when `kind == "file"` (several files can share one key).
    pub files: Vec<String>,
    pub enabled: bool,
}

impl Default for BodyField {
    fn default() -> Self {
        Self {
            key: String::new(),
            value: String::new(),
            kind: "text".into(),
            files: Vec::new(),
            enabled: true,
        }
    }
}

/// A cookie stored per project (managed by the app, not by reqwest's in-memory jar).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cookie {
    pub id: String,
    pub project_id: String,
    pub domain: String,
    pub name: String,
    pub value: String,
    /// Defaults to `"/"`.
    pub path: String,
    /// Unix milliseconds; `None` means a session cookie.
    pub expires_at: Option<i64>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: String,
    pub enabled: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for Cookie {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            domain: String::new(),
            name: String::new(),
            value: String::new(),
            path: "/".into(),
            expires_at: None,
            http_only: false,
            secure: false,
            same_site: String::new(),
            enabled: true,
            created_at: 0,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthConfig {
    pub kind: String,
    pub token: String,
    pub username: String,
    pub password: String,
    // API Key
    pub api_key: String,
    pub api_key_value: String,
    pub api_key_in: String,
    // OAuth 2.0
    pub grant_type: String,
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: String,
    pub scope: String,
    pub refresh_token: String,
    pub pkce: bool,
    pub write_back_env: bool,
    pub env_var_name: String,
    // HMAC
    pub hmac_algorithm: String,
    pub hmac_secret: String,
    pub hmac_template: String,
    pub hmac_header: String,
    pub hmac_header_value: String,
    pub hmac_encoding: String,
    // JWT 自动签发（HS256 / HS384 / HS512）
    pub jwt_algorithm: String,
    pub jwt_secret: String,
    /// 额外声明（JSON 对象文本），如 {"sub":"user-1","role":"admin"}
    pub jwt_claims: String,
    /// 过期秒数（默认 3600；<=0 不写入 exp）
    pub jwt_exp_seconds: i64,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            kind: "none".into(),
            token: String::new(),
            username: String::new(),
            password: String::new(),
            api_key: String::new(),
            api_key_value: String::new(),
            api_key_in: "header".into(),
            grant_type: "client_credentials".into(),
            auth_url: String::new(),
            token_url: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            scope: String::new(),
            refresh_token: String::new(),
            pkce: true,
            write_back_env: false,
            env_var_name: "accessToken".into(),
            hmac_algorithm: "sha256".into(),
            hmac_secret: String::new(),
            hmac_template: "{{method}}\n{{path}}\n{{timestamp}}".into(),
            hmac_header: "Authorization".into(),
            hmac_header_value: "HMAC-SHA256 {signature}".into(),
            hmac_encoding: "hex".into(),
            jwt_algorithm: "HS256".into(),
            jwt_secret: String::new(),
            jwt_claims: "{}".into(),
            jwt_exp_seconds: 3600,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub interface_count: i64,
    #[serde(default)]
    pub environment_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiDesignParam {
    pub key: String,
    /// "string" | "integer" | "number" | "boolean" | "array" | "object"
    pub param_type: String,
    pub required: bool,
    pub example: String,
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for ApiDesignParam {
    fn default() -> Self {
        Self {
            key: String::new(),
            param_type: "string".into(),
            required: false,
            example: String::new(),
            description: String::new(),
            enabled: true,
        }
    }
}

/// Apifox 风格接口设计中的请求参数结构与 JSON Body Schema（存于 interfaces.design_params JSON 列）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiDesignParams {
    pub query: Vec<ApiDesignParam>,
    pub headers: Vec<ApiDesignParam>,
    pub path: Vec<ApiDesignParam>,
    /// JSON Body 的 JSON Schema 文本（可视化字段树或 Schema 源码编辑）
    pub body_schema: String,
    /// 当前接口显式指定的前置 URL 覆盖（非空时优先于环境 baseUrl / 通道路由拼接结果）
    pub base_url_override: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiSpec {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub params: Vec<KV>,
    #[serde(default)]
    pub headers: Vec<KV>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default = "default_body_type")]
    pub body_type: String,
    #[serde(default)]
    pub body: String,
    /// Raw body language: "json" | "xml" | "html" | "plain" | "javascript".
    #[serde(default)]
    pub body_raw_lang: String,
    /// Structured fields for the urlencoded and formData body types.
    #[serde(default)]
    pub body_fields: Vec<BodyField>,
    /// Path of the file used by the binary body type.
    #[serde(default)]
    pub body_file: String,
    /// Variables JSON text for the graphql body type.
    #[serde(default)]
    pub graphql_variables: String,
    #[serde(default)]
    pub description: String,
    /// Per-request timeout override (ms): None = follow global, 0 = unlimited.
    #[serde(default)]
    pub req_timeout_ms: Option<i64>,
    /// Per-request redirect override (None = follow global).
    #[serde(default)]
    pub req_follow_redirects: Option<bool>,
    /// Per-request TLS verification override (None = follow global).
    #[serde(default)]
    pub req_ssl_verify: Option<bool>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub design_params: ApiDesignParams,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

/// Global request settings persisted in the `settings` table.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub request_timeout_ms: i64,
    pub follow_redirects: bool,
    pub ssl_verify: bool,
    /// 自定义 node.exe 可执行文件路径（为空则依次看 PULSE_NODE_PATH 与系统 PATH）
    pub node_path: String,
    /// 兼容带注释的 JSON（JSONC）：开启后发送 JSON 请求体前自动移除 `//` 与 `/* */` 注释
    pub json_comments: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            request_timeout_ms: 30_000,
            follow_redirects: true,
            ssl_verify: true,
            node_path: String::new(),
            json_comments: false,
        }
    }
}

/// Arbitrary-depth API folder (adjacency list). `parent_id = None` means the project root.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

/// Everything the sidebar needs to render the project tree in one round trip.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTree {
    pub folders: Vec<Folder>,
    pub interfaces: Vec<ApiSpec>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDeleteResult {
    pub folders_deleted: usize,
    pub interfaces_moved: usize,
    pub interfaces_deleted: usize,
}

/// One matched field of an interface returned by the global search command.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub interface_id: String,
    pub name: String,
    pub method: String,
    pub url: String,
    pub folder_id: Option<String>,
    /// 命中的字段："name" | "url" | "method" | "description" | "param" | "header"
    pub field: String,
    /// 命中的片段：name/url 为原文；description 为匹配位置前后约 30 字符并带 … 省略号；param/header 为第一个命中的 `key` 或 `key=value`；method 为方法名
    pub snippet: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdate {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    /// "base"（主环境/阶段）或 "overlay"（叠加变量层，如 SIT 节点差异层）
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub variables: Vec<KV>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestPayload {
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub interface_id: Option<String>,
    #[serde(default)]
    pub name: String,
    pub method: String,
    pub url: String,
    /// 前置 URL 覆盖（非空时替换相对路径的前缀与写死完整 URL 的 origin，优先于环境 baseUrl 与组合通道路由）
    #[serde(default)]
    pub base_url_override: String,
    #[serde(default)]
    pub headers: Vec<KV>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub body_type: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub body_raw_lang: String,
    #[serde(default)]
    pub body_fields: Vec<BodyField>,
    #[serde(default)]
    pub body_file: String,
    #[serde(default)]
    pub graphql_variables: String,
    #[serde(default)]
    pub env_id: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub follow_redirects: Option<bool>,
    #[serde(default)]
    pub ssl_verify: Option<bool>,
    #[serde(default)]
    pub save_history: Option<bool>,
    /// 临时变量（仅本次请求有效，优先级最高：临时 > 目录 > 环境 > 全局）
    #[serde(default)]
    pub temp_vars: Vec<KV>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponsePayload {
    pub request_id: String,
    pub status: u16,
    pub status_text: String,
    pub version: String,
    pub headers: Vec<KV>,
    pub content_type: String,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: usize,
    pub body_preview: String,
    pub truncated: bool,
    pub body_ref: Option<String>,
    pub is_json: bool,
    pub json_doc_id: Option<String>,
    pub json_note: Option<String>,
    pub is_text: bool,
    pub received_at: i64,
    pub history_id: Option<String>,
    pub final_url: String,
    pub request_headers: Vec<KV>,
    pub unresolved: Vec<String>,
    /// 实际发出的请求地址（初始地址，未跟随重定向；动态变量已解析为本次的值）。
    pub request_url: String,
    /// 实际发出的请求体文本（动态变量已解析；超过 64 KB 截断，二进制体为空并置 request_body_binary）。
    pub request_body: String,
    pub request_body_truncated: bool,
    pub request_body_size: usize,
    pub request_body_binary: bool,
    /// Number of `Set-Cookie` cookies stored into the project's cookie jar for this response.
    pub cookies_saved: usize,
    /// Approximate size in bytes of the outgoing request (headers + body).
    pub request_size_bytes: usize,
    /// Standard base64 of the full binary body when it is not text and fits the inline limit.
    pub body_b64: Option<String>,
    /// Parsed `Set-Cookie` headers of this response with their storage outcome.
    pub response_cookies: Vec<ResponseCookie>,
    /// 前后置脚本的 console 输出（按执行顺序）。
    pub console_logs: Vec<String>,
    /// 连接预探测的分阶段耗时（仅在未使用代理且目标为 http/https 时提供）。
    pub timing: Option<TimingBreakdown>,
}

/// 连接预探测得到的分阶段耗时（毫秒）；未测到的阶段为 None。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingBreakdown {
    pub dns_ms: Option<f64>,
    pub tcp_ms: Option<f64>,
    pub tls_ms: Option<f64>,
}

/// One parsed `Set-Cookie` header of a response and whether it was stored / expired.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires_at: Option<i64>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: String,
    pub stored: bool,
    pub expired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRequest {
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub headers: Vec<KV>,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub body_type: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub body_raw_lang: String,
    #[serde(default)]
    pub body_fields: Vec<BodyField>,
    #[serde(default)]
    pub body_file: String,
    #[serde(default)]
    pub graphql_variables: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: String,
    pub project_id: Option<String>,
    pub interface_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: i64,
    pub error: Option<String>,
    pub created_at: i64,
    pub request: HistoryRequest,
    /// 本次实际发出的请求快照（动态变量已解析、敏感请求头已脱敏）；旧记录没有该字段。
    pub resolved: Option<HistoryResolved>,
}

/// 一次请求实际发出内容的快照：发送瞬间解析后的 URL / 请求头（敏感头脱敏）/ 请求体文本。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryResolved {
    #[serde(default)]
    pub url: String,
    /// 跟随重定向后的最终地址（未重定向时与 url 相同）。
    #[serde(default)]
    pub final_url: String,
    /// 实际发送的请求头（Authorization / Cookie / Token 等敏感头已脱敏为 ***）。
    #[serde(default)]
    pub headers: Vec<KV>,
    /// 实际发送的请求体文本（动态变量已解析；超过 64 KB 截断；二进制体为空）。
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub body_truncated: bool,
    #[serde(default)]
    pub body_size: usize,
    #[serde(default)]
    pub body_binary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonNode {
    pub id: u32,
    pub key: String,
    pub kind: String,
    pub preview: String,
    pub children_start: u32,
    pub children_count: u32,
    pub total_children: u32,
    pub truncated: bool,
    pub depth: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonSearchHit {
    pub node_id: u32,
    pub path: String,
    pub preview: String,
    pub match_kind: String,
    pub ancestors: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobChunk {
    pub data: String,
    pub next_offset: usize,
    pub eof: bool,
    pub total: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunCollectionPayload {
    pub project_id: String,
    #[serde(default)]
    pub env_id: Option<String>,
    #[serde(default)]
    pub interface_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunItemResult {
    pub interface_id: String,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: usize,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunProgress {
    pub done: usize,
    pub total: usize,
    pub item: RunItemResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PulsePackage {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    pub project: Project,
    /// Version 2+: folder tree. Version 1 packages have no folders and parse as empty.
    #[serde(default)]
    pub folders: Vec<Folder>,
    pub interfaces: Vec<ApiSpec>,
    pub environments: Vec<Environment>,
    /// Version 3+（完整项目包）：以下字段全部可选，旧 v1/v2 包缺失时按空处理。
    #[serde(default)]
    pub variables: Vec<crate::vars::Variable>,
    #[serde(default)]
    pub project_common: Option<crate::vars::ProjectCommon>,
    #[serde(default)]
    pub data_models: Vec<crate::docs_c::DataModel>,
    #[serde(default)]
    pub common_responses: Vec<crate::docs_c::CommonResponse>,
    #[serde(default)]
    pub response_examples: Vec<crate::docs_c::ResponseExample>,
    #[serde(default)]
    pub interface_scripts: Vec<crate::script::InterfaceScripts>,
    #[serde(default)]
    pub cases: Vec<crate::cases::TestCase>,
    #[serde(default)]
    pub mock_rules: Vec<crate::mock::MockRule>,
    #[serde(default)]
    pub test_datasets: Vec<crate::testing::TestDataset>,
    #[serde(default)]
    pub scenarios: Vec<crate::testing::Scenario>,
    #[serde(default)]
    pub schedules: Vec<crate::testing::Schedule>,
    #[serde(default)]
    pub common_scripts: Vec<crate::testing::CommonScript>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_config_legacy_json_defaults_and_camel_case_output() {
        // 旧数据只有 kind/token/username/password，新字段必须回落到默认值
        let legacy = r#"{"kind":"bearer","token":"t","username":"","password":""}"#;
        let cfg: AuthConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(cfg.kind, "bearer");
        assert_eq!(cfg.token, "t");
        assert_eq!(cfg.api_key, "");
        assert_eq!(cfg.api_key_value, "");
        assert_eq!(cfg.api_key_in, "header");
        assert_eq!(cfg.grant_type, "client_credentials");
        assert_eq!(cfg.auth_url, "");
        assert_eq!(cfg.token_url, "");
        assert_eq!(cfg.client_id, "");
        assert_eq!(cfg.client_secret, "");
        assert_eq!(cfg.scope, "");
        assert_eq!(cfg.refresh_token, "");
        assert!(cfg.pkce);
        assert!(!cfg.write_back_env);
        assert_eq!(cfg.env_var_name, "accessToken");
        assert_eq!(cfg.hmac_algorithm, "sha256");
        assert_eq!(cfg.hmac_secret, "");
        assert_eq!(cfg.hmac_template, "{{method}}\n{{path}}\n{{timestamp}}");
        assert_eq!(cfg.hmac_header, "Authorization");
        assert_eq!(cfg.hmac_header_value, "HMAC-SHA256 {signature}");
        assert_eq!(cfg.hmac_encoding, "hex");

        // 空对象也得到完整默认值
        let empty: AuthConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.kind, "none");
        assert_eq!(empty.api_key_in, "header");
        assert_eq!(empty.grant_type, "client_credentials");
        assert!(empty.pkce);
        assert_eq!(empty.hmac_algorithm, "sha256");

        // 序列化输出包含全部 camelCase 新字段，且可往返
        let json = serde_json::to_string(&AuthConfig::default()).unwrap();
        for key in [
            "kind",
            "token",
            "username",
            "password",
            "apiKey",
            "apiKeyValue",
            "apiKeyIn",
            "grantType",
            "authUrl",
            "tokenUrl",
            "clientId",
            "clientSecret",
            "scope",
            "refreshToken",
            "pkce",
            "writeBackEnv",
            "envVarName",
            "hmacAlgorithm",
            "hmacSecret",
            "hmacTemplate",
            "hmacHeader",
            "hmacHeaderValue",
            "hmacEncoding",
        ] {
            assert!(json.contains(&format!(r#""{key}":"#)), "missing {key} in {json}");
        }
        let round: AuthConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(round.kind, "none");
        assert!(round.pkce);
        assert_eq!(round.hmac_template, "{{method}}\n{{path}}\n{{timestamp}}");

        // 新字段 camelCase 能正确反序列化
        let modern = r#"{"kind":"apiKey","apiKey":"X-Key","apiKeyValue":"v","apiKeyIn":"query","grantType":"authorization_code","authUrl":"https://a/auth","tokenUrl":"https://a/token","clientId":"cid","clientSecret":"sec","scope":"s","refreshToken":"r","pkce":false,"writeBackEnv":true,"envVarName":"tok","hmacAlgorithm":"sha512","hmacSecret":"k","hmacTemplate":"t","hmacHeader":"X-Sig","hmacHeaderValue":"v{signature}","hmacEncoding":"base64"}"#;
        let cfg2: AuthConfig = serde_json::from_str(modern).unwrap();
        assert_eq!(cfg2.kind, "apiKey");
        assert_eq!(cfg2.api_key, "X-Key");
        assert_eq!(cfg2.api_key_in, "query");
        assert!(!cfg2.pkce);
        assert!(cfg2.write_back_env);
        assert_eq!(cfg2.env_var_name, "tok");
        assert_eq!(cfg2.hmac_algorithm, "sha512");
        assert_eq!(cfg2.hmac_encoding, "base64");
    }

    #[test]
    fn body_field_cookie_and_payload_extensions_camel_case_with_legacy_defaults() {
        // KV: 旧 JSON 没有 description 时回落为空串，camelCase 往返
        let kv: KV = serde_json::from_str(r#"{"key":"k","value":"v","enabled":true}"#).unwrap();
        assert_eq!(kv.description, "");
        assert_eq!(KV::pair("a", "b").description, "");
        assert_eq!(KV::default().description, "");
        let kv_out =
            serde_json::to_string(&KV { key: "k".into(), value: "v".into(), description: "说明".into(), enabled: true, secret: false })
                .unwrap();
        assert!(kv_out.contains(r#""description":"说明""#), "missing description in {kv_out}");
        let kv_round: KV = serde_json::from_str(&kv_out).unwrap();
        assert_eq!(kv_round.description, "说明");

        // BodyField: 空对象得到 text + enabled 默认值；camelCase 往返
        let field: BodyField = serde_json::from_str("{}").unwrap();
        assert_eq!(field.kind, "text");
        assert!(field.enabled);
        assert!(field.files.is_empty());
        let field_json = r#"{"key":"avatar","value":"","kind":"file","files":["C:/a.png","C:/b.png"],"enabled":false}"#;
        let field2: BodyField = serde_json::from_str(field_json).unwrap();
        assert_eq!(field2.kind, "file");
        assert_eq!(field2.files.len(), 2);
        assert!(!field2.enabled);
        let round: BodyField = serde_json::from_str(&serde_json::to_string(&field2).unwrap()).unwrap();
        assert_eq!(round.key, "avatar");

        // Cookie: 旧数据/空对象回落到默认值（path "/"、enabled true、会话 Cookie）
        let cookie: Cookie = serde_json::from_str("{}").unwrap();
        assert_eq!(cookie.path, "/");
        assert!(cookie.enabled);
        assert_eq!(cookie.expires_at, None);
        assert!(!cookie.http_only && !cookie.secure);
        let cookie_json = r#"{"id":"c1","projectId":"p1","domain":"example.com","name":"sid","value":"v","path":"/api","expiresAt":123,"httpOnly":true,"secure":true,"sameSite":"Lax","enabled":false,"createdAt":1,"updatedAt":2}"#;
        let c2: Cookie = serde_json::from_str(cookie_json).unwrap();
        assert_eq!(c2.project_id, "p1");
        assert_eq!(c2.expires_at, Some(123));
        assert!(c2.http_only && c2.secure);
        assert_eq!(c2.same_site, "Lax");
        let out = serde_json::to_string(&c2).unwrap();
        for key in ["projectId", "expiresAt", "httpOnly", "sameSite", "createdAt", "updatedAt"] {
            assert!(out.contains(&format!(r#""{key}":"#)), "missing {key} in {out}");
        }

        // 旧 ApiSpec / RequestPayload / HistoryRequest JSON（没有新字段）能反序列化并取默认值
        let legacy_spec = r#"{"id":"i1","projectId":"p1","name":"旧接口","method":"GET","url":"https://example.com","bodyType":"raw","body":"{}"}"#;
        let spec: ApiSpec = serde_json::from_str(legacy_spec).unwrap();
        assert_eq!(spec.body_raw_lang, "");
        assert!(spec.body_fields.is_empty());
        assert_eq!(spec.body_file, "");
        assert_eq!(spec.graphql_variables, "");
        assert_eq!(spec.req_timeout_ms, None);
        assert_eq!(spec.req_follow_redirects, None);
        assert_eq!(spec.req_ssl_verify, None);
        assert_eq!(spec.status, "");
        assert!(spec.tags.is_empty());
        assert_eq!(spec.owner, "");
        let spec_out = serde_json::to_string(&spec).unwrap();
        for key in [
            "bodyRawLang",
            "bodyFields",
            "bodyFile",
            "graphqlVariables",
            "reqTimeoutMs",
            "reqFollowRedirects",
            "reqSslVerify",
            "status",
            "tags",
            "owner",
        ] {
            assert!(spec_out.contains(&format!(r#""{key}":"#)), "missing {key} in {spec_out}");
        }
        let legacy_req = r#"{"method":"POST","url":"https://example.com","bodyType":"graphql","body":"{ me }"}"#;
        let req: RequestPayload = serde_json::from_str(legacy_req).unwrap();
        assert_eq!(req.body_raw_lang, "");
        assert!(req.body_fields.is_empty());
        assert_eq!(req.body_file, "");
        assert_eq!(req.graphql_variables, "");
        assert_eq!(req.timeout_ms, None);
        assert_eq!(req.follow_redirects, None);
        assert_eq!(req.ssl_verify, None);
        let req_out = serde_json::to_string(&RequestPayload {
            body_raw_lang: "xml".into(),
            graphql_variables: "{}".into(),
            ..req
        })
        .unwrap();
        assert!(req_out.contains(r#""bodyRawLang":"xml""#));
        assert!(req_out.contains(r#""graphqlVariables":"{}""#));
        assert!(req_out.contains(r#""followRedirects":null"#));
        assert!(req_out.contains(r#""sslVerify":null"#));
        assert!(req_out.contains(r#""timeoutMs":null"#));
        let hist: HistoryRequest = serde_json::from_str(r#"{"method":"GET","url":"https://example.com"}"#).unwrap();
        assert!(hist.body_fields.is_empty());
        assert_eq!(hist.graphql_variables, "");

        // ResponsePayload 序列化包含 cookiesSaved
        let resp = ResponsePayload {
            request_id: "r".into(),
            status: 200,
            status_text: "OK".into(),
            version: "HTTP/1.1".into(),
            headers: vec![],
            content_type: String::new(),
            ttfb_ms: 0.0,
            total_ms: 0.0,
            size_bytes: 0,
            body_preview: String::new(),
            truncated: false,
            body_ref: None,
            is_json: false,
            json_doc_id: None,
            json_note: None,
            is_text: true,
            received_at: 0,
            history_id: None,
            final_url: String::new(),
            request_headers: vec![],
            unresolved: vec![],
            request_url: "https://example.com/api".into(),
            request_body: r#"{"id":"u-1"}"#.into(),
            request_body_truncated: false,
            request_body_size: 12,
            request_body_binary: false,
            cookies_saved: 3,
            request_size_bytes: 42,
            body_b64: Some("AAEC".into()),
            response_cookies: vec![ResponseCookie {
                name: "sid".into(),
                value: "v".into(),
                domain: "example.com".into(),
                path: "/".into(),
                expires_at: Some(123),
                http_only: true,
                secure: false,
                same_site: "Lax".into(),
                stored: true,
                expired: false,
            }],
            console_logs: vec![],
            timing: None,
        };
        let resp_out = serde_json::to_string(&resp).unwrap();
        assert!(resp_out.contains(r#""cookiesSaved":3"#));
        assert!(resp_out.contains(r#""requestSizeBytes":42"#));
        assert!(resp_out.contains(r#""requestUrl":"https://example.com/api""#));
        assert!(resp_out.contains(r#""requestBody":"{\"id\":\"u-1\"}""#));
        assert!(resp_out.contains(r#""requestBodySize":12"#));
        assert!(resp_out.contains(r#""requestBodyTruncated":false"#));
        assert!(resp_out.contains(r#""requestBodyBinary":false"#));
        // 历史实际请求快照序列化为 camelCase
        let resolved = HistoryResolved {
            url: "https://example.com/api".into(),
            final_url: "https://example.com/api/v2".into(),
            headers: vec![KV::pair("Authorization", "Bearer ***")],
            body: r#"{"id":"u-1"}"#.into(),
            body_truncated: true,
            body_size: 70000,
            body_binary: false,
        };
        let resolved_out = serde_json::to_string(&resolved).unwrap();
        for key in ["url", "finalUrl", "headers", "body", "bodyTruncated", "bodySize", "bodyBinary"] {
            assert!(resolved_out.contains(&format!(r#""{key}":"#)), "missing {key} in {resolved_out}");
        }
        let back: HistoryResolved = serde_json::from_str(&resolved_out).unwrap();
        assert_eq!(back, resolved);
        assert!(resp_out.contains(r#""bodyB64":"AAEC""#));
        assert!(resp_out.contains(r#""responseCookies":"#));
        for key in ["name", "value", "domain", "path", "expiresAt", "httpOnly", "secure", "sameSite", "stored", "expired"] {
            assert!(resp_out.contains(&format!(r#""{key}":"#)), "missing {key} in {resp_out}");
        }
    }

    #[test]
    fn app_settings_defaults_and_camel_case_roundtrip() {
        let d = AppSettings::default();
        assert_eq!(d.request_timeout_ms, 30_000);
        assert!(d.follow_redirects);
        assert!(d.ssl_verify);
        let from_empty: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, d);
        let json = serde_json::to_string(&d).unwrap();
        for key in ["requestTimeoutMs", "followRedirects", "sslVerify"] {
            assert!(json.contains(&format!(r#""{key}":"#)), "missing {key} in {json}");
        }
        let custom: AppSettings =
            serde_json::from_str(r#"{"requestTimeoutMs":0,"followRedirects":false,"sslVerify":false}"#).unwrap();
        assert_eq!(custom.request_timeout_ms, 0);
        assert!(!custom.follow_redirects);
        assert!(!custom.ssl_verify);
        let round: AppSettings = serde_json::from_str(&serde_json::to_string(&custom).unwrap()).unwrap();
        assert_eq!(round, custom);
    }
}
