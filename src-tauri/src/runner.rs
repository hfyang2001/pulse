//! Phase D: 用例执行、测试计划批量执行（并发/循环/间隔/失败即停）、断言与提取、报告持久化。
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use uuid::Uuid;

use crate::cases::{self, AssertionResult, ExtractResult, TestCase};
use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::http;
use crate::models::{ApiSpec, AppSettings, Folder, KV, RequestPayload};
use crate::script::{self, ScriptContext, ScriptRequest, ScriptResponse};
use crate::state::AppState;
use crate::testing::{self, ScenarioStep};
use crate::vars;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaseRunResult {
    pub case_id: String,
    pub interface_id: String,
    pub name: String,
    pub method: String,
    pub status: Option<u16>,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: usize,
    pub ok: bool,
    pub error: Option<String>,
    pub assertions: Vec<AssertionResult>,
    pub extracts: Vec<ExtractResult>,
    pub response_preview: String,
    pub response_headers: Vec<KV>,
    pub actual_url: String,
    pub script_logs: Vec<String>,
    pub response_body: String,
    pub request_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunPlanPayload {
    pub project_id: String,
    pub env_id: Option<String>,
    pub interface_ids: Vec<String>,
    pub case_ids: Vec<String>,
    pub folder_id: Option<String>,
    /// 选中接口时是否同时运行其下用例（否则只跑接口本身）
    pub include_cases: bool,
    /// 按标签过滤用例（为空不过滤；匹配用例 tags / channel 或变体 channel）
    #[serde(default)]
    pub channels: Vec<String>,
    /// 按用例分组/分类过滤（为空不过滤；匹配 category，空 category 视为默认「正向」）
    #[serde(default)]
    pub categories: Vec<String>,
    pub concurrency: u32,
    pub loops: u32,
    pub interval_ms: u64,
    pub stop_on_failure: bool,
    /// 可选：测试数据集 ID；提供后按数据行逐行迭代（列名作为临时变量）。
    pub dataset_id: Option<String>,
}

impl Default for RunPlanPayload {
    fn default() -> Self {
        Self {
            project_id: String::new(),
            env_id: None,
            interface_ids: Vec::new(),
            case_ids: Vec::new(),
            folder_id: None,
            include_cases: false,
            channels: Vec::new(),
            categories: Vec::new(),
            concurrency: 4,
            loops: 1,
            interval_ms: 0,
            stop_on_failure: false,
            dataset_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunItemDetail {
    pub id: String,
    pub seq: i64,
    pub interface_id: Option<String>,
    pub case_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: i64,
    pub ok: bool,
    pub error: Option<String>,
    pub assertions: Vec<AssertionResult>,
    pub extracts: Vec<ExtractResult>,
    pub request_json: String,
    pub response_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub env_id: Option<String>,
    pub config: String,
    pub total: i64,
    pub passed: i64,
    pub failed: i64,
    pub errors: i64,
    pub duration_ms: f64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReportDetail {
    pub run: RunSummary,
    pub items: Vec<RunItemDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunProgressEvent {
    pub done: usize,
    pub total: usize,
    pub item: RunItemDetail,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

// ===================== 单项执行 =====================

#[derive(Debug, Clone)]
struct ExecOutcome {
    interface_id: String,
    case_id: Option<String>,
    name: String,
    method: String,
    url: String,
    status: Option<u16>,
    ttfb_ms: f64,
    total_ms: f64,
    size_bytes: usize,
    ok: bool,
    error: Option<String>,
    assertions: Vec<AssertionResult>,
    extracts: Vec<ExtractResult>,
    response_preview: String,
    response_headers: Vec<KV>,
    actual_url: String,
    script_logs: Vec<String>,
    response_body: String,
    request_json: String,
}

impl ExecOutcome {
    fn new(interface_id: &str, case: Option<&TestCase>) -> Self {
        let ov = case.map(|c| &c.request_override);
        let name = case
            .map(|c| c.name.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        let method = ov
            .map(|o| o.method.trim().to_uppercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        let url = ov
            .map(|o| o.url.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        Self {
            interface_id: interface_id.to_string(),
            case_id: case.map(|c| c.id.clone()),
            name,
            method,
            url,
            status: None,
            ttfb_ms: 0.0,
            total_ms: 0.0,
            size_bytes: 0,
            ok: false,
            error: None,
            assertions: Vec::new(),
            extracts: Vec::new(),
            response_preview: String::new(),
            response_headers: Vec::new(),
            actual_url: String::new(),
            script_logs: Vec::new(),
            response_body: String::new(),
            request_json: String::new(),
        }
    }

    fn fail(mut self, message: impl Into<String>) -> Self {
        self.ok = false;
        self.error = Some(message.into());
        self
    }
}

fn build_payload(spec: &ApiSpec, case: Option<&TestCase>, name: &str, env_id: Option<&str>) -> RequestPayload {
    let mut payload = RequestPayload {
        request_id: Uuid::new_v4().to_string(),
        project_id: Some(spec.project_id.clone()),
        interface_id: Some(spec.id.clone()),
        name: name.to_string(),
        method: spec.method.clone(),
        url: spec.url.clone(),
        base_url_override: spec.design_params.base_url_override.clone(),
        headers: spec.headers.clone(),
        auth: spec.auth.clone(),
        body_type: spec.body_type.clone(),
        body: spec.body.clone(),
        body_raw_lang: spec.body_raw_lang.clone(),
        body_fields: spec.body_fields.clone(),
        body_file: spec.body_file.clone(),
        graphql_variables: spec.graphql_variables.clone(),
        env_id: env_id.map(|s| s.to_string()),
        timeout_ms: spec.req_timeout_ms.and_then(|v| if v < 0 { None } else { Some(v as u64) }),
        follow_redirects: spec.req_follow_redirects,
        ssl_verify: spec.req_ssl_verify,
        save_history: Some(false),
        temp_vars: Vec::new(),
    };
    if let Some(c) = case {
        let ov = &c.request_override;
        if !ov.base_url_override.trim().is_empty() {
            payload.base_url_override = ov.base_url_override.trim().to_string();
        }
        if !ov.method.trim().is_empty() {
            payload.method = ov.method.trim().to_string();
        }
        if !ov.url.trim().is_empty() {
            payload.url = ov.url.trim().to_string();
        }
        if !ov.headers.is_empty() {
            payload.headers = ov.headers.clone();
        }
        if ov.params.iter().any(|k| k.enabled && !k.key.trim().is_empty()) {
            let enabled_params: Vec<KV> = ov.params.iter().filter(|k| k.enabled && !k.key.trim().is_empty()).cloned().collect();
            payload.url = cases::merge_url_query_params(&payload.url, &enabled_params);
        }
        if !ov.body_type.trim().is_empty() {
            payload.body_type = ov.body_type.trim().to_string();
        }
        if !ov.body.is_empty() {
            payload.body = ov.body.clone();
        }
        if !ov.body_raw_lang.trim().is_empty() {
            payload.body_raw_lang = ov.body_raw_lang.trim().to_string();
        }
        if let Some(auth) = &ov.auth {
            payload.auth = auth.clone();
        }
    }
    payload
}

fn effective_headers(headers: &[KV]) -> Vec<KV> {
    headers
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .cloned()
        .collect()
}

fn inject_project_cookies(conn: &Connection, project_id: &str, built: &mut http::BuiltRequest) {
    let Ok(url) = url::Url::parse(&built.url) else {
        return;
    };
    let now = now_ms();
    let candidates = match db::cookie_candidates_for_url(
        conn,
        project_id,
        url.host_str().unwrap_or(""),
        url.path(),
        url.scheme().eq_ignore_ascii_case("https"),
        now,
    ) {
        Ok(c) => c,
        Err(_) => return,
    };
    if let Some(header) = crate::cookies::cookie_header_for(&url, &candidates, now) {
        http::append_cookie_header(built, Some(&header));
    }
}

fn apply_script_outcome(
    state: &AppState,
    outcome: script::ScriptOutcome,
    project_id: &str,
    env_id: Option<&str>,
    vars_map: &mut HashMap<String, String>,
    env_vars: &mut HashMap<String, String>,
    global_vars: &mut HashMap<String, String>,
    temp_shared: Option<&Arc<Mutex<HashMap<String, String>>>>,
    logs: &mut Vec<String>,
) {
    logs.extend(outcome.logs);
    // 脚本内 pm.variables.set 的临时变量同时写入计划/场景共享表，供后续步骤链式使用
    if !outcome.variables.is_empty() {
        if let Some(shared) = temp_shared {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            for (k, v) in &outcome.variables {
                guard.insert(k.clone(), v.clone());
            }
        }
        for (k, v) in outcome.variables {
            vars_map.insert(k, v);
        }
    }
    if !outcome.set_env.is_empty() {
        if let Some(eid) = env_id {
            if let Ok(conn) = lock_db(state) {
                for (k, v) in outcome.set_env {
                    if db::set_env_var(&conn, eid, &k, &v).is_ok() {
                        env_vars.insert(k, v);
                    }
                }
            }
        }
    }
    if !outcome.set_global.is_empty() {
        if let Ok(conn) = lock_db(state) {
            let now = now_ms();
            for (k, v) in outcome.set_global {
                if vars::set_global_var(&conn, project_id, &k, &v, now).is_ok() {
                    global_vars.insert(k, v);
                }
            }
        }
    }
}

/// 把项目公共脚本库拼接在接口脚本之前（接口脚本为空时不执行公共脚本）。
pub(crate) fn compose_script_source(common: &str, user: &str) -> String {
    if user.trim().is_empty() {
        return String::new();
    }
    if common.trim().is_empty() {
        user.to_string()
    } else {
        format!("{common}\n;\n{user}")
    }
}

/// 执行一次请求（接口基础请求或用例）：读取规格/脚本/变量 → 前置脚本 → 发送 → 后置脚本 → 断言/提取。
/// 所有运行时错误都记录在 outcome.error 中，不会返回 Err。
async fn execute_target(
    state: &AppState,
    interface_id: &str,
    case: Option<&TestCase>,
    variant: Option<&cases::CaseVariant>,
    env_id: Option<&str>,
    temp_shared: Option<Arc<Mutex<HashMap<String, String>>>>,
) -> ExecOutcome {
    let mut out = ExecOutcome::new(interface_id, case);
    let spec = match lock_db(state).and_then(|conn| db::get_interface(&conn, interface_id)) {
        Ok(s) => s,
        Err(e) => return out.fail(e.to_string()),
    };
    if out.name.is_empty() {
        out.name = if spec.name.trim().is_empty() { "未命名请求".to_string() } else { spec.name.clone() };
    }
    if out.method.is_empty() {
        out.method = spec.method.trim().to_uppercase();
    }
    if out.url.is_empty() {
        out.url = spec.url.clone();
    }
    let project_id = spec.project_id.clone();
    let mut payload = build_payload(&spec, case, &out.name, env_id);
    if let Some(v) = variant {
        cases::apply_variant_to_payload(v, &mut payload);
        let vname = v.name.trim();
        if !vname.is_empty() {
            out.name = format!("{} · {}", out.name, vname);
            payload.name = out.name.clone();
        }
    }

    // 计划级共享临时变量快照 + 变体变量（变体变量优先级最高）→ 本次请求 temp_vars
    let temp_snapshot: HashMap<String, String> = match &temp_shared {
        Some(m) => m.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        None => HashMap::new(),
    };
    let mut merged_temp: Vec<KV> = temp_snapshot.into_iter().map(|(k, v)| KV::pair(&k, &v)).collect();
    if let Some(v) = variant {
        for kv in v.vars.iter().filter(|k| k.enabled && !k.key.trim().is_empty()) {
            merged_temp.push(kv.clone());
        }
    }
    if !merged_temp.is_empty() {
        payload.temp_vars = merged_temp;
    }

    let (settings, (pre_source, post_source), mut env_vars, mut global_vars, mut vars_map) = {
        let conn = match lock_db(state) {
            Ok(c) => c,
            Err(e) => return out.fail(e.to_string()),
        };
        let settings: AppSettings = match db::get_settings(&conn) {
            Ok(s) => s,
            Err(e) => return out.fail(e.to_string()),
        };
        // 脚本继承：公共脚本库 → 目录脚本（根→当前目录）→ 接口自身脚本
        let (pre_source, post_source) = match script::effective_scripts(&conn, interface_id) {
            Ok(s) => s,
            Err(e) => return out.fail(format!("读取接口脚本失败：{e}")),
        };
        // 目录鉴权继承：Auth 为 inherit 时向上找最近目录配置的 Auth
        crate::folder_cfg::apply_folder_auth(&conn, spec.folder_id.as_deref(), &mut payload.auth);
        let env_vars: HashMap<String, String> = vars::merged_env_vars(&conn, Some(&project_id), env_id);
        let global_vars: HashMap<String, String> = match vars::list_variables(&conn, &project_id) {
            Ok(list) => list
                .into_iter()
                .filter(|v| v.scope == "global" && v.enabled && !v.key.trim().is_empty())
                .map(|v| (v.key.trim().to_string(), v.value))
                .collect(),
            Err(_) => HashMap::new(),
        };
        let temp_kvs: Vec<KV> = payload.temp_vars.clone();
        let vars_map: HashMap<String, String> = match vars::resolve_for_request(
            &conn,
            Some(&project_id),
            env_id,
            spec.folder_id.as_deref(),
            &temp_kvs,
        ) {
            Ok(v) => v,
            Err(e) => return out.fail(format!("变量解析失败：{e}")),
        };
        if let Err(e) = vars::apply_common_params(&conn, &project_id, &mut payload) {
            return out.fail(format!("合并项目公共参数失败：{e}"));
        }
        (settings, (pre_source, post_source), env_vars, global_vars, vars_map)
    };
    out.request_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());

    let resolved = http::resolve_request_options(&settings, &payload);
    let client = {
        let conn = match lock_db(state) {
            Ok(c) => c,
            Err(e) => return out.fail(e.to_string()),
        };
        let ext = match crate::netclient::load_ext_settings(&conn) {
            Ok(x) => x,
            Err(e) => return out.fail(format!("读取网络设置失败：{e}")),
        };
        drop(conn);
        match state.client_for_settings(&ext, resolved.follow_redirects, resolved.ssl_verify) {
            Ok(c) => c,
            Err(e) => return out.fail(format!("创建 HTTP 客户端失败：{e}")),
        }
    };

    // ---------- 前置/后置脚本（已包含公共脚本库 + 目录继承 + 接口自身脚本） ----------
    if !pre_source.trim().is_empty() {
        let ctx = ScriptContext {
            stage: "pre".into(),
            request: ScriptRequest {
                method: payload.method.trim().to_uppercase(),
                url: payload.url.clone(),
                headers: effective_headers(&payload.headers),
                body: payload.body.clone(),
            },
            response: None,
            variables: vars_map.clone(),
            env_vars: env_vars.clone(),
            global_vars: global_vars.clone(),
        };
        match script::execute_script(&pre_source, &ctx).await {
            Ok(outcome) => {
                script::apply_request_mutations(&outcome, &mut payload);
                apply_script_outcome(
                    state,
                    outcome,
                    &project_id,
                    env_id,
                    &mut vars_map,
                    &mut env_vars,
                    &mut global_vars,
                    temp_shared.as_ref(),
                    &mut out.script_logs,
                )
            }
            Err(e) => return out.fail(format!("前置脚本失败：{e}")),
        }
    }

    // ---------- 组装并发送请求 ----------
    let mut effective = payload.clone();
    effective.timeout_ms = Some(resolved.timeout_ms);
    effective.follow_redirects = Some(resolved.follow_redirects);
    effective.ssl_verify = Some(resolved.ssl_verify);
    // 兼容带注释的 JSON：测试计划 / 用例执行同样在发送前移除 JSON 注释
    http::apply_json_comment_compat(&mut effective, settings.json_comments);
    let mut extra_unresolved: Vec<String> = Vec::new();
    if effective.auth.kind == "oauth2" {
        match crate::auth::oauth2_access_token(&client, &state.oauth_tokens, &effective.auth, &vars_map, env_id)
            .await
        {
            Ok(tok) => {
                if effective.auth.write_back_env {
                    if let Some(eid) = env_id {
                        let name = effective.auth.env_var_name.trim().to_string();
                        if !name.is_empty() {
                            if let Ok(conn) = lock_db(state) {
                                if db::set_env_var(&conn, eid, &name, &tok.access_token).is_ok() {
                                    env_vars.insert(name, tok.access_token.clone());
                                }
                            }
                        }
                    }
                }
                effective.auth.kind = "bearer".into();
                effective.auth.token = tok.access_token;
                extra_unresolved = tok.unresolved;
            }
            Err(e) => return out.fail(format!("获取 OAuth2 令牌失败：{e}")),
        }
    }
    if let Ok(conn) = lock_db(state) {
        let mctx = vars::interface_match_ctx(&conn, Some(interface_id));
        vars::apply_channel_base_url_with_ctx(&conn, Some(&project_id), env_id, &effective.url, &mctx, &mut vars_map);
    }
    let mut built = match http::build_request(&effective, &vars_map) {
        Ok(b) => b,
        Err(e) => return out.fail(e.to_string()),
    };
    for name in extra_unresolved {
        if !built.unresolved.contains(&name) {
            built.unresolved.push(name);
        }
    }
    {
        let conn = match lock_db(state) {
            Ok(c) => c,
            Err(e) => return out.fail(e.to_string()),
        };
        inject_project_cookies(&conn, &project_id, &mut built);
    }
    out.method = built.method.as_str().to_string();
    out.url = built.url.clone();
    out.request_json = serde_json::to_string(&effective).unwrap_or_else(|_| out.request_json.clone());

    let raw = match http::execute(&client, &built).await {
        Ok(r) => r,
        Err(e) => return out.fail(e.to_string()),
    };

    // ---------- 响应整理 ----------
    let size = raw.bytes.len();
    let is_text = http::classify_text(&raw.content_type, &raw.bytes);
    // 断言 / 提取使用整段响应文本（最多 512KB 防卡）
    let text_limit = size.min(512 * 1024);
    let body_text = String::from_utf8_lossy(&raw.bytes[..text_limit]).into_owned();
    let preview = if is_text {
        body_text.chars().take(4000).collect::<String>()
    } else {
        format!("（二进制响应，{} 字节）", size)
    };
    out.status = Some(raw.status);
    out.ttfb_ms = raw.ttfb_ms;
    out.total_ms = raw.total_ms;
    out.size_bytes = size;
    out.actual_url = raw.final_url.clone();
    out.response_headers = raw.headers.clone();
    out.response_preview = preview.clone();
    out.response_body = if is_text {
        body_text.chars().take(200_000).collect::<String>()
    } else {
        preview.clone()
    };

    // ---------- 后置脚本 ----------
    let mut post_error: Option<String> = None;
    if !post_source.trim().is_empty() {
        let script_body = if is_text {
            let limit = size.min(200 * 1024);
            String::from_utf8_lossy(&raw.bytes[..limit]).into_owned()
        } else {
            String::new()
        };
        let ctx = ScriptContext {
            stage: "post".into(),
            request: ScriptRequest {
                method: built.method.as_str().to_string(),
                url: built.url.clone(),
                headers: built.headers.iter().map(|(k, v)| KV::pair(k, v)).collect(),
                body: built.body.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default(),
            },
            response: Some(ScriptResponse {
                status: raw.status,
                headers: raw.headers.clone(),
                body: script_body,
            }),
            variables: vars_map.clone(),
            env_vars: env_vars.clone(),
            global_vars: global_vars.clone(),
        };
        match script::execute_script(&post_source, &ctx).await {
            Ok(outcome) => apply_script_outcome(
                state,
                outcome,
                &project_id,
                env_id,
                &mut vars_map,
                &mut env_vars,
                &mut global_vars,
                temp_shared.as_ref(),
                &mut out.script_logs,
            ),
            Err(e) => post_error = Some(format!("后置脚本失败：{e}")),
        }
    }

    // ---------- 断言与变量提取 ----------
    if let Some(c) = case {
        let mut contract_specs: std::collections::HashMap<String, cases::ContractSpec> = std::collections::HashMap::new();
        let schema_asserts: Vec<&cases::Assertion> = c.assertions.iter().filter(|a| {
            a.enabled && matches!(a.kind.trim().to_ascii_lowercase().as_str(), "schema" | "contract")
        }).collect();
        if !schema_asserts.is_empty() {
            let examples = lock_db(state)
                .and_then(|conn| crate::docs_c::list_response_examples(&conn, &c.interface_id))
                .unwrap_or_default();
            for a in schema_asserts {
                let t = a.target.trim();
                let ex = if !t.is_empty() && t != "auto" {
                    examples.iter().find(|e| e.id == t)
                } else {
                    examples.iter().find(|e| e.status_code == raw.status as i64).or_else(|| examples.first())
                };
                if let Some(ex) = ex {
                    let schema_json = if !ex.schema_json.trim().is_empty() {
                        ex.schema_json.clone()
                    } else if let Ok(v) = serde_json::from_str::<serde_json::Value>(&ex.body) {
                        serde_json::to_string(&cases::infer_schema_value(&v)).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    contract_specs.insert(a.id.clone(), cases::ContractSpec {
                        schema_json,
                        label: if ex.name.trim().is_empty() { format!("HTTP {}", ex.status_code) } else { ex.name.clone() },
                        expected_status: ex.status_code,
                    });
                }
            }
        }
        out.assertions = cases::evaluate_assertions(
            &c.assertions,
            raw.status,
            &raw.headers,
            &body_text,
            &raw.content_type,
            raw.total_ms,
            &contract_specs,
        );
        let (mut extract_results, _successes) =
            cases::compute_extracts(&c.extracts, raw.status, &raw.headers, &body_text);
        let now = now_ms();
        for r in extract_results.iter_mut() {
            if !r.ok {
                continue;
            }
            match r.scope.as_str() {
                "env" => match env_id {
                    None => {
                        r.ok = false;
                        r.message = "未选择环境，无法写回环境变量".into();
                    }
                    Some(eid) => {
                        let res = lock_db(state).and_then(|conn| db::set_env_var(&conn, eid, &r.variable, &r.value));
                        match res {
                            Ok(()) => {
                                env_vars.insert(r.variable.clone(), r.value.clone());
                                r.message = format!("已写回环境变量 {}", r.variable);
                            }
                            Err(e) => {
                                r.ok = false;
                                r.message = format!("写回环境变量失败：{e}");
                            }
                        }
                    }
                },
                "global" => {
                    let res = lock_db(state)
                        .and_then(|conn| vars::set_global_var(&conn, &project_id, &r.variable, &r.value, now));
                    match res {
                        Ok(()) => {
                            global_vars.insert(r.variable.clone(), r.value.clone());
                            r.message = format!("已写回全局变量 {}", r.variable);
                        }
                        Err(e) => {
                            r.ok = false;
                            r.message = format!("写回全局变量失败：{e}");
                        }
                    }
                }
                _ => {
                    if let Some(shared) = &temp_shared {
                        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                        guard.insert(r.variable.clone(), r.value.clone());
                    }
                    vars_map.insert(r.variable.clone(), r.value.clone());
                    r.message = format!("已提取临时变量 {}", r.variable);
                }
            }
        }
        out.extracts = extract_results;
    }

    out.error = post_error;
    out.ok = out.error.is_none() && out.assertions.iter().all(|a| a.passed);
    out
}

pub async fn run_case_by_id(state: &AppState, case_id: &str, env_id: Option<&str>) -> PulseResult<CaseRunResult> {
    let case_id = case_id.trim();
    if case_id.is_empty() {
        return Err(PulseError::BadInput("用例 ID 不能为空".into()));
    }
    let case = {
        let conn = lock_db(state)?;
        cases::get_case(&conn, case_id)?
    };
    let env = env_id.filter(|s| !s.is_empty());
    let outcome = execute_target(state, &case.interface_id, Some(&case), None, env, None).await;
    Ok(CaseRunResult {
        case_id: case.id.clone(),
        interface_id: outcome.interface_id,
        name: outcome.name,
        method: outcome.method,
        status: outcome.status,
        ttfb_ms: outcome.ttfb_ms,
        total_ms: outcome.total_ms,
        size_bytes: outcome.size_bytes,
        ok: outcome.ok,
        error: outcome.error,
        assertions: outcome.assertions,
        extracts: outcome.extracts,
        response_preview: outcome.response_preview,
        response_headers: outcome.response_headers,
        actual_url: outcome.actual_url,
        script_logs: outcome.script_logs,
        response_body: outcome.response_body,
        request_json: outcome.request_json,
    })
}

// ===================== 测试计划 =====================

#[derive(Debug, Clone)]
struct PlanTarget {
    interface_id: String,
    case: Option<TestCase>,
    variant: Option<cases::CaseVariant>,
}

fn collect_descendant_folders(folders: &[Folder], root_id: &str) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    let mut queue: Vec<String> = vec![root_id.to_string()];
    out.insert(root_id.to_string());
    while let Some(current) = queue.pop() {
        for f in folders {
            if f.parent_id.as_deref() == Some(current.as_str()) && out.insert(f.id.clone()) {
                queue.push(f.id.clone());
            }
        }
    }
    out
}

fn case_category_matches(case: &TestCase, filter: &[String]) -> bool {
    if filter.is_empty() {
        return true;
    }
    let cat = case.category.trim();
    let effective = if cat.is_empty() { cases::DEFAULT_CASE_CATEGORY } else { cat };
    filter.iter().any(|c| c.trim() == effective)
}

fn case_tags_match(case: &TestCase, variant_ch: Option<&str>, filter: &[String]) -> bool {
    if filter.is_empty() {
        return true;
    }
    let any_hit = |cand: &str| {
        let c = cand.trim();
        !c.is_empty() && filter.iter().any(|f| f.trim() == c)
    };
    if any_hit(&case.channel) || case.tags.iter().any(|t| any_hit(t)) {
        return true;
    }
    if let Some(vc) = variant_ch {
        return any_hit(vc);
    }
    false
}

/// 将一个用例加入计划目标：先按 category 过滤，再按启用变体展开并按标签过滤。
fn push_case_plan_targets(targets: &mut Vec<PlanTarget>, case: &TestCase, channels: &[String], categories: &[String]) {
    if !case_category_matches(case, categories) {
        return;
    }
    let enabled_variants: Vec<&cases::CaseVariant> = case.variants.iter().filter(|v| v.enabled).collect();
    if !enabled_variants.is_empty() {
        for v in enabled_variants {
            let variant_ch = if v.channel.trim().is_empty() { None } else { Some(v.channel.as_str()) };
            let case_hit = case_tags_match(case, None, channels);
            if case_hit || case_tags_match(case, variant_ch, channels) {
                targets.push(PlanTarget {
                    interface_id: case.interface_id.clone(),
                    case: Some(case.clone()),
                    variant: Some(v.clone()),
                });
            }
        }
    } else if case_tags_match(case, None, channels) {
        targets.push(PlanTarget { interface_id: case.interface_id.clone(), case: Some(case.clone()), variant: None });
    }
}

/// 解析测试计划目标：显式用例 + 接口（可来自目录及其子孙目录，可选附带其下启用用例）。
fn resolve_targets(conn: &Connection, payload: &RunPlanPayload) -> PulseResult<Vec<PlanTarget>> {
    let project_id = payload.project_id.trim();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, project_id)?;
    let mut targets: Vec<PlanTarget> = Vec::new();

    // 1) 显式用例
    for raw_id in &payload.case_ids {
        let id = raw_id.trim();
        if id.is_empty() {
            continue;
        }
        let case = cases::get_case(conn, id)?;
        push_case_plan_targets(&mut targets, &case, &payload.channels, &payload.categories);
    }

    // 2) 接口 + 目录下的接口（去重并保持顺序）
    let mut interface_ids: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw_id in &payload.interface_ids {
        let id = raw_id.trim();
        if !id.is_empty() && seen.insert(id.to_string()) {
            interface_ids.push(id.to_string());
        }
    }
    if let Some(raw_folder) = payload.folder_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let folder = db::get_folder(conn, raw_folder)?;
        if folder.project_id != project_id {
            return Err(PulseError::BadInput("目录不属于当前项目".into()));
        }
        let tree = db::list_tree(conn, project_id)?;
        let scope = collect_descendant_folders(&tree.folders, raw_folder);
        for spec in &tree.interfaces {
            if let Some(fid) = spec.folder_id.as_deref() {
                if scope.contains(fid) && seen.insert(spec.id.clone()) {
                    interface_ids.push(spec.id.clone());
                }
            }
        }
    }
    for id in &interface_ids {
        let spec = db::get_interface(conn, id)?;
        if spec.project_id != project_id {
            return Err(PulseError::BadInput(format!("接口不属于当前项目：{id}")));
        }
        targets.push(PlanTarget { interface_id: spec.id.clone(), case: None, variant: None });
        if payload.include_cases {
            for case in cases::list_cases(conn, &spec.id)? {
                if case.enabled {
                    push_case_plan_targets(&mut targets, &case, &payload.channels, &payload.categories);
                }
            }
        }
    }

    if targets.is_empty() {
        return Err(PulseError::BadInput("未选择要运行的接口或用例".into()));
    }
    Ok(targets)
}

/// 间隔调度：每个任务开始前确保与上一个任务开始时间至少间隔 interval。
async fn wait_turn(next_start: &Mutex<Instant>, interval: Duration) {
    if interval.is_zero() {
        return;
    }
    let target = {
        let mut guard = next_start.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let base = if *guard > now { *guard } else { now };
        *guard = base + interval;
        base
    };
    let now = Instant::now();
    if target > now {
        tokio::time::sleep(target - now).await;
    }
}

struct PlanItem {
    seq: usize,
    target: PlanTarget,
    temp: Arc<Mutex<HashMap<String, String>>>,
}

/// 展开测试计划：无数据集时所有项共享一张临时变量表；有数据集时每行一片独立临时变量表（以行值初始化）。
fn build_plan_items(targets: &[PlanTarget], loops: usize, dataset_rows: Option<&[HashMap<String, String>]>) -> Vec<PlanItem> {
    let mut plans: Vec<PlanItem> = Vec::new();
    let mut seq = 0usize;
    match dataset_rows {
        Some(rows) => {
            for row in rows {
                let shared = Arc::new(Mutex::new(row.clone()));
                for _ in 0..loops {
                    for t in targets {
                        seq += 1;
                        plans.push(PlanItem { seq, target: t.clone(), temp: shared.clone() });
                    }
                }
            }
        }
        None => {
            let shared = Arc::new(Mutex::new(HashMap::new()));
            for _ in 0..loops {
                for t in targets {
                    seq += 1;
                    plans.push(PlanItem { seq, target: t.clone(), temp: shared.clone() });
                }
            }
        }
    }
    plans
}

fn outcome_to_detail(outcome: ExecOutcome, seq: i64) -> RunItemDetail {
    RunItemDetail {
        id: Uuid::new_v4().to_string(),
        seq,
        interface_id: if outcome.interface_id.is_empty() {
            None
        } else {
            Some(outcome.interface_id.clone())
        },
        case_id: outcome.case_id.clone(),
        name: outcome.name.clone(),
        method: outcome.method.clone(),
        url: outcome.url.clone(),
        status: outcome.status,
        ttfb_ms: outcome.ttfb_ms,
        total_ms: outcome.total_ms,
        size_bytes: outcome.size_bytes as i64,
        ok: outcome.ok,
        error: outcome.error.clone(),
        assertions: outcome.assertions.clone(),
        extracts: outcome.extracts.clone(),
        request_json: outcome.request_json.clone(),
        response_preview: outcome.response_preview.clone(),
    }
}

// ===================== P1-4 场景步骤解析与控制流 =====================

/// 解析场景步骤引用的目标：用例（支持步骤级绑定变体）或接口基础请求。
fn resolve_scenario_step_target(conn: &Connection, step: &ScenarioStep, project_id: &str) -> PulseResult<PlanTarget> {
    let ref_id = step.ref_id.trim();
    if step.kind == "case" {
        let c = cases::get_case(conn, ref_id)?;
        if c.project_id != project_id {
            return Err(PulseError::BadInput("场景步骤引用的用例不属于当前项目".into()));
        }
        let variant = if step.variant_id.trim().is_empty() {
            None
        } else {
            let vid = step.variant_id.trim();
            match c.variants.iter().find(|v| v.id == vid).cloned() {
                Some(v) => Some(v),
                None => {
                    return Err(PulseError::BadInput(format!(
                        "步骤「{}」引用的用例变体不存在（{vid}）",
                        step_display_name(step)
                    )))
                }
            }
        };
        Ok(PlanTarget { interface_id: c.interface_id.clone(), case: Some(c), variant })
    } else if step.kind == "interface" {
        let spec = db::get_interface(conn, ref_id)?;
        if spec.project_id != project_id {
            return Err(PulseError::BadInput("场景步骤引用的接口不属于当前项目".into()));
        }
        Ok(PlanTarget { interface_id: spec.id.clone(), case: None, variant: None })
    } else {
        Err(PulseError::BadInput(format!("场景步骤类型无效：{}", step.kind)))
    }
}

fn step_display_name(step: &ScenarioStep) -> String {
    if step.name.trim().is_empty() {
        step.ref_id.trim().to_string()
    } else {
        step.name.trim().to_string()
    }
}

/// 估算单个步骤在一次数据行中的执行次数（用于进度条总步数；动态 ForEach 长度未知时按 1 估）。
fn estimate_step_repeat(step: &ScenarioStep) -> usize {
    if !step.for_each.trim().is_empty() {
        let t = step.for_each.trim();
        if t.starts_with('[') {
            if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(t) {
                return arr.len().clamp(1, 500);
            }
        }
        1
    } else if step.loop_count > 1 {
        step.loop_count.min(100) as usize
    } else {
        1
    }
}

/// 把条件 / ForEach 表达式里的 `{{变量}}` 替换为临时变量（找不到时替换为空字符串）。
fn render_scenario_expr(expr: &str, vars: &HashMap<String, String>) -> String {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());
    RE.replace_all(expr, |caps: &regex::Captures| {
        let name = caps[1].trim();
        vars.get(name).cloned().unwrap_or_default()
    })
    .into_owned()
}

/// 顶层（忽略引号与括号内部）按 `sep` 切分逻辑表达式。
fn split_scenario_logical<'a>(text: &'a str, sep: &str) -> Vec<&'a str> {
    let bytes = text.as_bytes();
    let sep_b = sep.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut depth = 0i32;
    while i < bytes.len() {
        let c = bytes[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = Some(c);
            i += 1;
            continue;
        }
        if c == b'(' {
            depth += 1;
            i += 1;
            continue;
        }
        if c == b')' {
            depth -= 1;
            i += 1;
            continue;
        }
        if depth == 0 && i + sep_b.len() <= bytes.len() && &bytes[i..i + sep_b.len()] == sep_b {
            parts.push(&text[start..i]);
            i += sep_b.len();
            start = i;
            continue;
        }
        i += 1;
    }
    parts.push(&text[start..]);
    parts
}

/// 找到第一个比较运算符（忽略引号内部；>= <= == != 优先于 > <）。
fn find_scenario_compare(text: &str) -> Option<(usize, &'static str)> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let c = bytes[i];
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = Some(c);
            i += 1;
            continue;
        }
        let next = if i + 1 < bytes.len() { Some(bytes[i + 1]) } else { None };
        match (c, next) {
            (b'>', Some(b'=')) => return Some((i, ">=")),
            (b'<', Some(b'=')) => return Some((i, "<=")),
            (b'=', Some(b'=')) => return Some((i, "==")),
            (b'!', Some(b'=')) => return Some((i, "!=")),
            (b'>', _) => return Some((i, ">")),
            (b'<', _) => return Some((i, "<")),
            _ => {}
        }
        i += 1;
    }
    None
}

/// 求值操作数：带引号按字面量；否则若存在同名变量则取变量值；再否则按字面量。
fn scenario_operand(raw: &str, vars: &HashMap<String, String>) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        return t[1..t.len() - 1].to_string();
    }
    if let Some(v) = vars.get(t) {
        return v.clone();
    }
    t.to_string()
}

fn eval_scenario_atom(text: &str, vars: &HashMap<String, String>) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    if let Some(rest) = t.strip_prefix('!') {
        if !rest.trim_start().starts_with('=') {
            return !eval_scenario_atom(rest.trim(), vars);
        }
    }
    // 外层括号去壳（仅当整体被一对括号包住时）
    if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
        let inner = &t[1..t.len() - 1];
        let mut depth = 0i32;
        let mut wraps = true;
        for (idx, ch) in inner.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        wraps = false;
                        break;
                    }
                }
                _ => {}
            }
            let _ = idx;
        }
        if wraps && depth == 0 {
            return eval_scenario_or(inner.trim(), vars);
        }
    }
    if let Some((pos, op)) = find_scenario_compare(t) {
        let l = scenario_operand(&t[..pos], vars);
        let r = scenario_operand(&t[pos + op.len()..], vars);
        return match op {
            "==" => l == r,
            "!=" => l != r,
            ">" | "<" | ">=" | "<=" => {
                if let (Ok(a), Ok(b)) = (l.trim().parse::<f64>(), r.trim().parse::<f64>()) {
                    match op {
                        ">" => a > b,
                        "<" => a < b,
                        ">=" => a >= b,
                        _ => a <= b,
                    }
                } else {
                    match op {
                        ">" => l > r,
                        "<" => l < r,
                        ">=" => l >= r,
                        _ => l <= r,
                    }
                }
            }
            _ => false,
        };
    }
    if let Some(pos) = t.find(" contains ") {
        let l = scenario_operand(&t[..pos], vars);
        let r = scenario_operand(&t[pos + " contains ".len()..], vars);
        return l.contains(&r);
    }
    // 单值真值判断：空 / false / 0 / null / undefined 视为假
    let v = scenario_operand(t, vars);
    let lower = v.trim().to_ascii_lowercase();
    !(lower.is_empty() || lower == "false" || lower == "0" || lower == "null" || lower == "undefined")
}

fn eval_scenario_and(text: &str, vars: &HashMap<String, String>) -> bool {
    let parts = split_scenario_logical(text, "&&");
    if parts.len() > 1 {
        parts.iter().all(|p| eval_scenario_atom(p.trim(), vars))
    } else {
        eval_scenario_atom(text, vars)
    }
}

fn eval_scenario_or(text: &str, vars: &HashMap<String, String>) -> bool {
    let parts = split_scenario_logical(text, "||");
    if parts.len() > 1 {
        parts.iter().any(|p| eval_scenario_and(p.trim(), vars))
    } else {
        eval_scenario_and(text, vars)
    }
}

/// 求值场景步骤执行条件：空表达式视为成立；支持 `== != > < >= <= contains`、`&& || !` 与括号。
/// 变量既可用 `{{var}}` 也可直接写变量名；比较时两侧若都能解析为数字则按数值比较。
pub fn eval_scenario_condition(expr: &str, vars: &HashMap<String, String>) -> bool {
    let rendered = render_scenario_expr(expr.trim(), vars);
    let t = rendered.trim();
    if t.is_empty() {
        return true;
    }
    eval_scenario_or(t, vars)
}

/// 运行测试场景：按步骤顺序执行，步骤间共享临时变量（提取与脚本 pm.variables.set）。
/// 每个步骤支持条件执行（condition）、循环次数（loopCount）与 ForEach 遍历（for_each）。
/// env_id / dataset_id 为 Some（包括空串，表示显式不使用）时覆盖场景默认值；None 时回退场景默认值。
pub async fn run_scenario(
    state: &AppState,
    app: Option<&tauri::AppHandle>,
    scenario_id: &str,
    env_id: Option<&str>,
    dataset_id: Option<&str>,
) -> PulseResult<RunReportDetail> {
    let scenario_id = scenario_id.trim();
    if scenario_id.is_empty() {
        return Err(PulseError::BadInput("场景 ID 不能为空".into()));
    }
    let scenario = {
        let conn = lock_db(state)?;
        testing::get_scenario(&conn, scenario_id)?
    };
    let project_id = scenario.project_id.trim().to_string();
    let env: Option<String> = match env_id {
        Some(raw) => {
            let t = raw.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        None => scenario.env_id.clone().filter(|s| !s.trim().is_empty()),
    };
    let dataset: Option<String> = match dataset_id {
        Some(raw) => {
            let t = raw.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        None => scenario.dataset_id.clone().filter(|s| !s.trim().is_empty()),
    };

    let enabled_steps: Vec<&ScenarioStep> = scenario.steps.iter().filter(|s| s.enabled).collect();
    if enabled_steps.is_empty() {
        return Err(PulseError::BadInput("场景没有启用的步骤".into()));
    }
    // 先校验步骤引用与变体存在（在真正执行前尽早报错），并估算进度总数
    {
        let conn = lock_db(state)?;
        for step in &enabled_steps {
            resolve_scenario_step_target(&conn, step, &project_id)?;
        }
    }
    let per_row_estimate: usize = enabled_steps.iter().map(|s| estimate_step_repeat(s)).sum::<usize>().max(1);

    let dataset_rows: Option<Vec<HashMap<String, String>>> = match &dataset {
        Some(ds) => {
            let rows = {
                let conn = lock_db(state)?;
                testing::dataset_rows(&conn, &project_id, ds)?
            };
            if rows.is_empty() {
                return Err(PulseError::BadInput("数据集没有数据行".into()));
            }
            Some(rows)
        }
        None => None,
    };
    let iterations: Vec<HashMap<String, String>> = dataset_rows.unwrap_or_else(|| vec![HashMap::new()]);
    let planned_total = iterations.len() * per_row_estimate;
    let started_all = Instant::now();
    let done_count = Arc::new(AtomicUsize::new(0));
    let env_owned = env.clone();
    let mut items: Vec<RunItemDetail> = Vec::new();
    let mut seq = 0usize;

    'rows: for row in iterations {
        let shared: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(row));
        for step in &enabled_steps {
            // 1) 条件执行：条件不满足则跳过本步骤
            if !step.condition.trim().is_empty() {
                let snapshot = shared.lock().map(|g| g.clone()).unwrap_or_default();
                if !eval_scenario_condition(&step.condition, &snapshot) {
                    continue;
                }
            }
            // 2) 构造重复上下文：ForEach 优先，其次 loopCount；都没有则执行一次
            let contexts: Vec<HashMap<String, String>> = if !step.for_each.trim().is_empty() {
                let snapshot = shared.lock().map(|g| g.clone()).unwrap_or_default();
                let rendered = render_scenario_expr(step.for_each.trim(), &snapshot);
                let parsed: serde_json::Value = serde_json::from_str(rendered.trim()).map_err(|_| {
                    PulseError::BadInput(format!(
                        "步骤「{}」的 ForEach 数据不是合法 JSON 数组",
                        step_display_name(step)
                    ))
                })?;
                let arr = parsed.as_array().ok_or_else(|| {
                    PulseError::BadInput(format!(
                        "步骤「{}」的 ForEach 数据必须是 JSON 数组",
                        step_display_name(step)
                    ))
                })?;
                if arr.len() > 500 {
                    return Err(PulseError::BadInput("ForEach 数组最多支持 500 个元素".into()));
                }
                let item_key = if step.item_var.trim().is_empty() { "item".to_string() } else { step.item_var.trim().to_string() };
                let index_key = if step.index_var.trim().is_empty() { "index".to_string() } else { step.index_var.trim().to_string() };
                arr.iter()
                    .enumerate()
                    .map(|(idx, item)| {
                        let mut ctx = HashMap::new();
                        ctx.insert(
                            item_key.clone(),
                            match item {
                                serde_json::Value::String(s) => s.clone(),
                                other => other.to_string(),
                            },
                        );
                        ctx.insert(index_key.clone(), idx.to_string());
                        ctx
                    })
                    .collect()
            } else if step.loop_count > 1 {
                let index_key = if step.index_var.trim().is_empty() { "index".to_string() } else { step.index_var.trim().to_string() };
                let count = step.loop_count.min(100) as usize;
                (0..count)
                    .map(|idx| {
                        let mut ctx = HashMap::new();
                        ctx.insert(index_key.clone(), idx.to_string());
                        ctx
                    })
                    .collect()
            } else {
                vec![HashMap::new()]
            };
            for ctx in contexts {
                // 3) 注入本步骤上下文变量（记录旧值，执行后恢复，避免污染后续步骤）
                let saved: Vec<(String, Option<String>)> = if ctx.is_empty() {
                    Vec::new()
                } else {
                    let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
                    ctx.iter().map(|(k, v)| (k.clone(), g.insert(k.clone(), v.clone()))).collect()
                };
                let target = {
                    let conn = lock_db(state)?;
                    resolve_scenario_step_target(&conn, step, &project_id)?
                };
                seq += 1;
                let outcome = execute_target(
                    state,
                    &target.interface_id,
                    target.case.as_ref(),
                    target.variant.as_ref(),
                    env_owned.as_deref(),
                    Some(shared.clone()),
                )
                .await;
                let detail = outcome_to_detail(outcome, seq as i64);
                let failed = !detail.ok;
                if !saved.is_empty() {
                    let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
                    for (k, old) in saved {
                        match old {
                            Some(v) => {
                                g.insert(k, v);
                            }
                            None => {
                                g.remove(&k);
                            }
                        }
                    }
                }
                let done = done_count.fetch_add(1, Ordering::SeqCst) + 1;
                if let Some(handle) = app {
                    let _ = handle.emit(
                        "pulse://run-progress",
                        RunProgressEvent { done, total: planned_total.max(done), item: detail.clone() },
                    );
                }
                items.push(detail);
                if failed && scenario.stop_on_failure {
                    // 失败即停：中止当前数据行剩余步骤；若还有下一行数据则继续下一行
                    continue 'rows;
                }
            }
        }
    }

    let duration_ms = started_all.elapsed().as_secs_f64() * 1000.0;
    let config = serde_json::json!({
        "kind": "scenario",
        "scenarioId": scenario.id,
        "envId": env,
        "datasetId": dataset,
        "stopOnFailure": scenario.stop_on_failure,
    })
    .to_string();
    let name = format!("场景：{}", scenario.name);
    let conn = lock_db(state)?;
    save_report(&conn, &project_id, &name, env.as_deref(), &config, &items, duration_ms, now_ms())
}

pub async fn run_plan(
    state: &AppState,
    app: Option<&tauri::AppHandle>,
    payload: &RunPlanPayload,
) -> PulseResult<RunReportDetail> {
    let project_id = payload.project_id.trim().to_string();
    let env_id: Option<String> = payload
        .env_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let targets = {
        let conn = lock_db(state)?;
        resolve_targets(&conn, payload)?
    };
    let concurrency = if payload.concurrency == 0 { 4 } else { payload.concurrency.clamp(1, 32) } as usize;
    let loops = if payload.loops == 0 { 1 } else { payload.loops.clamp(1, 100) } as usize;
    let interval = Duration::from_millis(payload.interval_ms.min(60_000));
    let stop_on_failure = payload.stop_on_failure;

    // 可选数据集：每行数据是一轮独立迭代（列名作为临时变量，优先级最高）
    let dataset_id = payload
        .dataset_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let dataset_rows: Option<Vec<HashMap<String, String>>> = match &dataset_id {
        Some(ds) => {
            let rows = {
                let conn = lock_db(state)?;
                testing::dataset_rows(&conn, &project_id, ds)?
            };
            if rows.is_empty() {
                return Err(PulseError::BadInput("数据集没有数据行".into()));
            }
            Some(rows)
        }
        None => None,
    };

    // 循环（与数据集行）展开为待执行项，保持稳定序号 seq
    let plans = build_plan_items(&targets, loops, dataset_rows.as_deref());
    let planned_total = plans.len();
    let started_all = Instant::now();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let done_count = Arc::new(AtomicUsize::new(0));
    let next_start: Arc<Mutex<Instant>> = Arc::new(Mutex::new(Instant::now()));
    let env_owned = env_id.clone();

    let work_stream = stream::iter(plans.into_iter().map(|item| {
        let stop_for_item = stop_flag.clone();
        let done_for_item = done_count.clone();
        let next_for_item = next_start.clone();
        let env_for_item = env_owned.clone();
        async move {
            if stop_for_item.load(Ordering::SeqCst) {
                return None;
            }
            wait_turn(&next_for_item, interval).await;
            if stop_for_item.load(Ordering::SeqCst) {
                return None;
            }
            let outcome = execute_target(
                state,
                &item.target.interface_id,
                item.target.case.as_ref(),
                item.target.variant.as_ref(),
                env_for_item.as_deref(),
                Some(item.temp),
            )
            .await;
            if !outcome.ok && stop_on_failure {
                stop_for_item.store(true, Ordering::SeqCst);
            }
            let detail = outcome_to_detail(outcome, item.seq as i64);
            let done = done_for_item.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(handle) = app {
                let _ = handle.emit(
                    "pulse://run-progress",
                    RunProgressEvent { done, total: planned_total, item: detail.clone() },
                );
            }
            Some(detail)
        }
    }));

    let mut items: Vec<RunItemDetail> = work_stream
        .buffer_unordered(concurrency)
        .filter_map(|x| futures_util::future::ready(x))
        .collect()
        .await;
    items.sort_by_key(|i| i.seq);

    let duration_ms = started_all.elapsed().as_secs_f64() * 1000.0;
    let config = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
    let name = format!("测试计划（{} 项）", items.len());
    let conn = lock_db(state)?;
    save_report(&conn, &project_id, &name, env_id.as_deref(), &config, &items, duration_ms, now_ms())
}

// ===================== 报告持久化 =====================

const RUN_COLUMNS: &str = "id, project_id, name, env_id, config, total, passed, failed, errors, duration_ms, created_at";

fn row_to_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<RunSummary> {
    Ok(RunSummary {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        env_id: row.get(3)?,
        config: row.get(4)?,
        total: row.get(5)?,
        passed: row.get(6)?,
        failed: row.get(7)?,
        errors: row.get(8)?,
        duration_ms: row.get(9)?,
        created_at: row.get(10)?,
    })
}

/// 写入一份运行报告（runs + run_items）并返回完整明细；供 run_plan 与单测复用。
fn save_report(
    conn: &Connection,
    project_id: &str,
    name: &str,
    env_id: Option<&str>,
    config: &str,
    items: &[RunItemDetail],
    duration_ms: f64,
    created_at: i64,
) -> PulseResult<RunReportDetail> {
    let run_id = Uuid::new_v4().to_string();
    let total = items.len() as i64;
    let passed = items.iter().filter(|i| i.ok).count() as i64;
    let errors = items.iter().filter(|i| i.error.is_some()).count() as i64;
    let failed = items.iter().filter(|i| !i.ok && i.error.is_none()).count() as i64;
    conn.execute(
        "INSERT INTO runs (id, project_id, name, env_id, config, total, passed, failed, errors, duration_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![run_id, project_id, name, env_id, config, total, passed, failed, errors, duration_ms, created_at],
    )?;
    // 为每条明细生成独立主键，避免跨报告复用同一 id 时冲突
    let mut stored_items = items.to_vec();
    for item in stored_items.iter_mut() {
        item.id = Uuid::new_v4().to_string();
    }
    let tx = conn.unchecked_transaction()?;
    for item in &stored_items {
        let assertions_json = serde_json::to_string(&item.assertions).unwrap_or_else(|_| "[]".into());
        let extracts_json = serde_json::to_string(&item.extracts).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO run_items (id, run_id, seq, interface_id, case_id, name, method, url, status, ttfb_ms, total_ms, size_bytes, ok, error, assertions_json, extracts_json, request_json, response_preview)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                item.id,
                run_id,
                item.seq,
                item.interface_id,
                item.case_id,
                item.name,
                item.method,
                item.url,
                item.status.map(|s| s as i64),
                item.ttfb_ms,
                item.total_ms,
                item.size_bytes,
                if item.ok { 1i64 } else { 0i64 },
                item.error,
                assertions_json,
                extracts_json,
                item.request_json,
                item.response_preview
            ],
        )?;
    }
    tx.commit()?;
    let summary = RunSummary {
        id: run_id,
        project_id: project_id.to_string(),
        name: name.to_string(),
        env_id: env_id.map(|s| s.to_string()),
        config: config.to_string(),
        total,
        passed,
        failed,
        errors,
        duration_ms,
        created_at,
    };
    Ok(RunReportDetail { run: summary, items: stored_items })
}

pub fn list_runs(conn: &Connection, project_id: &str, limit: u32) -> PulseResult<Vec<RunSummary>> {
    let limit = limit.clamp(1, 200) as i64;
    let sql = format!(
        "SELECT {RUN_COLUMNS} FROM runs WHERE project_id = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id, limit], row_to_run)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_run(conn: &Connection, run_id: &str) -> PulseResult<RunReportDetail> {
    let sql = format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = ?1");
    let run = conn
        .query_row(&sql, params![run_id], row_to_run)
        .map_err(|_| PulseError::NotFound(format!("测试报告 {run_id}")))?;
    let mut stmt = conn.prepare(
        "SELECT id, seq, interface_id, case_id, name, method, url, status, ttfb_ms, total_ms, size_bytes, ok, error, assertions_json, extracts_json, request_json, response_preview
         FROM run_items WHERE run_id = ?1 ORDER BY seq ASC, id ASC",
    )?;
    let rows = stmt.query_map(params![run_id], |row| {
        let assertions_raw: String = row.get(13)?;
        let extracts_raw: String = row.get(14)?;
        let ok: i64 = row.get(11)?;
        Ok(RunItemDetail {
            id: row.get(0)?,
            seq: row.get(1)?,
            interface_id: row.get(2)?,
            case_id: row.get(3)?,
            name: row.get(4)?,
            method: row.get(5)?,
            url: row.get(6)?,
            status: row.get::<_, Option<i64>>(7)?.map(|v| v as u16),
            ttfb_ms: row.get(8)?,
            total_ms: row.get(9)?,
            size_bytes: row.get(10)?,
            ok: ok != 0,
            error: row.get(12)?,
            assertions: serde_json::from_str(&assertions_raw).unwrap_or_default(),
            extracts: serde_json::from_str(&extracts_raw).unwrap_or_default(),
            request_json: row.get(15)?,
            response_preview: row.get(16)?,
        })
    })?;
    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }
    Ok(RunReportDetail { run, items })
}

pub fn delete_run(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM runs WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn export_run_json(conn: &Connection, run_id: &str, path: &str) -> PulseResult<String> {
    let path = path.trim();
    if path.is_empty() {
        return Err(PulseError::BadInput("导出路径不能为空".into()));
    }
    let detail = get_run(conn, run_id)?;
    let json = serde_json::to_string_pretty(&detail).map_err(|e| PulseError::Json(e.to_string()))?;
    let target = PathBuf::from(path);
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&target, json.as_bytes())?;
    Ok(path.to_string())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// 把运行报告转为 JUnit XML（供 CI 平台解析）。
pub fn build_junit_xml(detail: &RunReportDetail) -> String {
    let run = &detail.run;
    let failures = run.failed.max(0);
    let errors = run.errors.max(0);
    let time_s = run.duration_ms / 1000.0;
    let timestamp = chrono::DateTime::from_timestamp_millis(run.created_at)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default();
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str(&format!(
        "<testsuites name=\"Pulse\" tests=\"{}\" failures=\"{}\" errors=\"{}\" time=\"{:.3}\">\n",
        run.total, failures, errors, time_s
    ));
    xml.push_str(&format!(
        "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"{}\" skipped=\"0\" time=\"{:.3}\" timestamp=\"{}\">\n",
        xml_escape(&run.name),
        run.total,
        failures,
        errors,
        time_s,
        xml_escape(&timestamp)
    ));
    for item in &detail.items {
        let name = format!("{:02}. {} {} {}", item.seq, item.method, item.url, item.name);
        let classname = format!("Pulse.{}", item.interface_id.clone().unwrap_or_else(|| "run".into()));
        xml.push_str(&format!(
            "    <testcase name=\"{}\" classname=\"{}\" time=\"{:.3}\">",
            xml_escape(name.trim()),
            xml_escape(&classname),
            item.total_ms / 1000.0
        ));
        if item.ok {
            xml.push_str("</testcase>\n");
        } else if let Some(err) = item.error.as_deref().filter(|s| !s.trim().is_empty()) {
            xml.push_str(&format!(
                "\n      <error message=\"{}\">{}</error>\n    </testcase>\n",
                xml_escape(err),
                xml_escape(&format!("{err}\n{}", item.response_preview))
            ));
        } else {
            let failed_assertions: Vec<&crate::cases::AssertionResult> =
                item.assertions.iter().filter(|a| !a.passed).collect();
            let message = if failed_assertions.is_empty() {
                format!(
                    "状态码 {} 未通过断言",
                    item.status.map(|s| s.to_string()).unwrap_or_else(|| "-".into())
                )
            } else {
                failed_assertions.iter().map(|a| a.message.clone()).collect::<Vec<_>>().join("；")
            };
            let body = if failed_assertions.is_empty() {
                message.clone()
            } else {
                failed_assertions
                    .iter()
                    .map(|a| format!("{}（实际：{}，期望：{}）", a.message, a.actual, a.expected))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            xml.push_str(&format!(
                "\n      <failure message=\"{}\">{}</failure>\n    </testcase>\n",
                xml_escape(&message),
                xml_escape(&body)
            ));
        }
    }
    xml.push_str("  </testsuite>\n</testsuites>\n");
    xml
}

pub fn export_run_junit(conn: &Connection, run_id: &str, path: &str) -> PulseResult<String> {
    let path = path.trim();
    if path.is_empty() {
        return Err(PulseError::BadInput("导出路径不能为空".into()));
    }
    let detail = get_run(conn, run_id)?;
    let xml = build_junit_xml(&detail);
    let target = PathBuf::from(path);
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&target, xml.as_bytes())?;
    Ok(path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::{Assertion, ExtractRule, RequestOverride};
    use crate::models::{AuthConfig, Folder, Project};

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        let p = Project {
            id: "p1".into(),
            name: "演示项目".into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &p).unwrap();
        conn
    }

    fn insert_folder(conn: &Connection, id: &str, parent: Option<&str>, name: &str) {
        let mut f = Folder {
            id: id.into(),
            project_id: "p1".into(),
            parent_id: parent.map(|s| s.to_string()),
            name: name.into(),
            sort_order: 0,
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_folder(conn, &mut f).unwrap();
    }

    fn insert_interface(conn: &Connection, id: &str, folder: Option<&str>, name: &str) {
        let mut spec = ApiSpec {
            design_params: Default::default(),
            id: id.into(),
            project_id: "p1".into(),
            folder_id: folder.map(|s| s.to_string()),
            name: name.into(),
            method: "GET".into(),
            url: "https://example.com/api".into(),
            params: vec![],
            headers: vec![],
            auth: AuthConfig::default(),
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            description: String::new(),
            req_timeout_ms: None,
            req_follow_redirects: None,
            req_ssl_verify: None,
            status: String::new(),
            tags: vec![],
            owner: String::new(),
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_interface(conn, &mut spec).unwrap();
    }

    fn make_case(conn: &Connection, id: &str, interface_id: &str, name: &str, enabled: bool) -> TestCase {
        let case = TestCase {
            id: id.into(),
            interface_id: interface_id.into(),
            name: name.into(),
            enabled,
            ..Default::default()
        };
        cases::save_case(conn, case, 1).unwrap()
    }

    fn sample_item(seq: i64, ok: bool, error: Option<&str>, assertion_failed: bool) -> RunItemDetail {
        RunItemDetail {
            id: format!("item-{seq}"),
            seq,
            interface_id: Some("i1".into()),
            case_id: if seq % 2 == 0 { Some("c1".into()) } else { None },
            name: format!("项 {seq}"),
            method: "GET".into(),
            url: format!("https://example.com/{seq}"),
            status: Some(200),
            ttfb_ms: 1.5,
            total_ms: 12.25,
            size_bytes: 128,
            ok,
            error: error.map(|s| s.to_string()),
            assertions: if assertion_failed {
                vec![AssertionResult {
                    assertion_id: "a1".into(),
                    kind: "status".into(),
                    passed: false,
                    message: "状态码应等于 201，实际为 200".into(),
                    actual: "200".into(),
                    expected: "201".into(),
                }]
            } else {
                vec![AssertionResult {
                    assertion_id: "a1".into(),
                    kind: "status".into(),
                    passed: true,
                    message: "状态码等于 200".into(),
                    actual: "200".into(),
                    expected: "200".into(),
                }]
            },
            extracts: vec![ExtractResult {
                variable: "uid".into(),
                value: "42".into(),
                scope: "env".into(),
                ok: true,
                message: "已提取变量 uid".into(),
            }],
            request_json: r#"{"method":"GET"}"#.into(),
            response_preview: "{\"ok\":true} 中文".into(),
        }
    }

    #[test]
    fn report_crud_export_and_cascade_delete() {
        let conn = setup_db();
        let items = vec![
            sample_item(1, true, None, false),
            sample_item(2, false, None, true), // 断言失败
            sample_item(3, false, Some("请求失败：超时"), false), // 执行错误
        ];
        let saved = save_report(&conn, "p1", "测试计划（3 项）", Some("env1"), r#"{"loops":1}"#, &items, 123.5, 1_000).unwrap();
        let run_id = saved.run.id.clone();
        assert!(!run_id.is_empty());
        assert_eq!(saved.run.project_id, "p1");
        assert_eq!(saved.run.name, "测试计划（3 项）");
        assert_eq!(saved.run.env_id.as_deref(), Some("env1"));
        assert_eq!(saved.run.config, r#"{"loops":1}"#);
        assert_eq!(saved.run.total, 3);
        assert_eq!(saved.run.passed, 1);
        assert_eq!(saved.run.failed, 1);
        assert_eq!(saved.run.errors, 1);
        assert_eq!(saved.run.duration_ms, 123.5);
        assert_eq!(saved.run.created_at, 1_000);
        assert_eq!(saved.items.len(), 3);

        // 第二份报告时间更新，用于验证排序
        let saved2 = save_report(&conn, "p1", "第二份", None, "{}", &items[..1], 10.0, 2_000).unwrap();
        let runs = list_runs(&conn, "p1", 50).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].id, saved2.run.id);
        assert_eq!(runs[1].id, run_id);
        // limit clamp：0 至少返回 1 条
        assert_eq!(list_runs(&conn, "p1", 0).unwrap().len(), 1);
        assert_eq!(list_runs(&conn, "p1", 1).unwrap()[0].id, saved2.run.id);
        assert!(list_runs(&conn, "other-project", 50).unwrap().is_empty());

        // 读取明细：顺序、字段、断言/提取还原
        let detail = get_run(&conn, &run_id).unwrap();
        assert_eq!(detail.run.id, run_id);
        assert_eq!(detail.items.len(), 3);
        let seqs: Vec<i64> = detail.items.iter().map(|i| i.seq).collect();
        assert_eq!(seqs, vec![1, 2, 3]);
        let second = &detail.items[1];
        assert!(!second.ok);
        assert_eq!(second.error, None);
        assert_eq!(second.case_id.as_deref(), Some("c1"));
        assert_eq!(second.assertions.len(), 1);
        assert!(!second.assertions[0].passed);
        assert_eq!(second.assertions[0].actual, "200");
        assert_eq!(second.extracts[0].variable, "uid");
        assert_eq!(second.extracts[0].value, "42");
        assert_eq!(second.request_json, r#"{"method":"GET"}"#);
        assert_eq!(second.response_preview, "{\"ok\":true} 中文");
        assert_eq!(second.size_bytes, 128);
        assert_eq!(second.ttfb_ms, 1.5);
        assert_eq!(second.total_ms, 12.25);
        let third = &detail.items[2];
        assert_eq!(third.error.as_deref(), Some("请求失败：超时"));
        assert_eq!(detail.items[0].assertions[0].passed, true);
        assert_eq!(detail.items[0].status, Some(200));

        // 不存在的报告
        let err = get_run(&conn, "missing").unwrap_err();
        assert!(matches!(err, PulseError::NotFound(_)), "{err}");

        // 导出 JSON（自动创建父目录）
        let dir = std::env::temp_dir().join(format!("pulse-run-export-{}", Uuid::new_v4()));
        let file = dir.join("nested").join("report.json");
        let path_str = file.to_string_lossy().into_owned();
        let returned = export_run_json(&conn, &run_id, &path_str).unwrap();
        assert_eq!(returned, path_str);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains(&run_id), "{text}");
        assert!(text.contains("测试计划（3 项）"), "{text}");
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["run"]["total"], 3);
        assert_eq!(parsed["items"].as_array().unwrap().len(), 3);
        assert_eq!(parsed["items"][0]["seq"], 1);
        let _ = fs::remove_dir_all(&dir);
        assert!(export_run_json(&conn, &run_id, "  ").is_err());
        assert!(matches!(export_run_json(&conn, "missing", &path_str).unwrap_err(), PulseError::NotFound(_)));

        // 删除报告：run_items 级联删除
        delete_run(&conn, &run_id).unwrap();
        delete_run(&conn, &run_id).unwrap(); // 幂等
        assert!(matches!(get_run(&conn, &run_id).unwrap_err(), PulseError::NotFound(_)));
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM run_items WHERE run_id = ?1", params![run_id], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        assert_eq!(list_runs(&conn, "p1", 50).unwrap().len(), 1);
    }

    #[test]
    fn resolve_targets_handles_interfaces_cases_folders_and_validation() {
        let conn = setup_db();
        insert_folder(&conn, "f1", None, "一级");
        insert_folder(&conn, "f2", Some("f1"), "二级");
        insert_folder(&conn, "f3", None, "另一目录");
        insert_interface(&conn, "i1", Some("f1"), "接口1");
        insert_interface(&conn, "i2", Some("f2"), "接口2");
        insert_interface(&conn, "i3", None, "无目录接口");
        insert_interface(&conn, "i4", Some("f3"), "接口4");
        make_case(&conn, "c1", "i1", "用例1", true);
        make_case(&conn, "c2", "i1", "禁用用例", false);
        make_case(&conn, "c3", "i2", "用例3", true);

        // 单个接口（不含用例）
        let p = RunPlanPayload { project_id: "p1".into(), interface_ids: vec!["i1".into()], ..Default::default() };
        let t = resolve_targets(&conn, &p).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].interface_id, "i1");
        assert!(t[0].case.is_none());

        // 接口 + 其下启用的用例（禁用用例不跑）
        let p = RunPlanPayload { project_id: "p1".into(), interface_ids: vec!["i1".into()], include_cases: true, ..Default::default() };
        let t = resolve_targets(&conn, &p).unwrap();
        let ids: Vec<String> = t.iter().map(|x| x.case.as_ref().map(|c| c.id.clone()).unwrap_or_else(|| "base".into())).collect();
        assert_eq!(ids, vec!["base", "c1"]);

        // 目录（含子孙目录）下的接口，与显式接口合并去重
        let p = RunPlanPayload {
            project_id: "p1".into(),
            interface_ids: vec!["i1".into()],
            folder_id: Some("f1".into()),
            ..Default::default()
        };
        let t = resolve_targets(&conn, &p).unwrap();
        let ifs: Vec<&str> = t.iter().map(|x| x.interface_id.as_str()).collect();
        assert_eq!(ifs, vec!["i1", "i2"]);

        // 目录 + include_cases
        let p = RunPlanPayload { project_id: "p1".into(), folder_id: Some("f1".into()), include_cases: true, ..Default::default() };
        let t = resolve_targets(&conn, &p).unwrap();
        let combo: Vec<String> = t.iter().map(|x| format!("{}:{}", x.interface_id, x.case.as_ref().map(|c| c.id.clone()).unwrap_or_else(|| "-".into()))).collect();
        assert_eq!(combo, vec!["i1:-", "i1:c1", "i2:-", "i2:c3"]);

        // 显式用例
        let p = RunPlanPayload { project_id: "p1".into(), case_ids: vec!["c3".into()], ..Default::default() };
        let t = resolve_targets(&conn, &p).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].interface_id, "i2");
        assert_eq!(t[0].case.as_ref().unwrap().id, "c3");

        // 没有目标
        let p = RunPlanPayload { project_id: "p1".into(), ..Default::default() };
        let err = resolve_targets(&conn, &p).unwrap_err();
        assert!(err.to_string().contains("未选择要运行的接口或用例"), "{err}");

        // 校验错误
        let p = RunPlanPayload { project_id: "ghost".into(), interface_ids: vec!["i1".into()], ..Default::default() };
        assert!(matches!(resolve_targets(&conn, &p).unwrap_err(), PulseError::NotFound(_)));
        let p = RunPlanPayload { project_id: "p1".into(), case_ids: vec!["ghost".into()], ..Default::default() };
        assert!(matches!(resolve_targets(&conn, &p).unwrap_err(), PulseError::NotFound(_)));
        let p = RunPlanPayload { project_id: "p1".into(), interface_ids: vec!["i1".into()], folder_id: Some("ghost".into()), ..Default::default() };
        assert!(matches!(resolve_targets(&conn, &p).unwrap_err(), PulseError::NotFound(_)));
    }

    #[test]
    fn case_override_params_merge_without_duplicates() {
        let url = cases::merge_url_query_params("https://example.com/api?q=1&flag", &[
            KV::pair("q", "2"),
            KV::pair("v", "{{token}}"),
        ]);
        assert_eq!(url, "https://example.com/api?q=2&flag&v={{token}}");
    }

    fn base_spec() -> ApiSpec {
        ApiSpec {
            design_params: Default::default(),
            id: "i1".into(),
            project_id: "p1".into(),
            folder_id: None,
            name: "基础接口".into(),
            method: "GET".into(),
            url: "https://example.com/base".into(),
            params: vec![],
            headers: vec![KV::pair("X-Base", "1")],
            auth: AuthConfig { kind: "bearer".into(), token: "base-tok".into(), ..Default::default() },
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            description: String::new(),
            req_timeout_ms: Some(0),
            req_follow_redirects: Some(false),
            req_ssl_verify: None,
            status: String::new(),
            tags: vec![],
            owner: String::new(),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn build_payload_applies_case_override_only_when_non_empty() {
        let spec = base_spec();
        let payload = build_payload(&spec, None, "基础接口", Some("env1"));
        assert_eq!(payload.method, "GET");
        assert_eq!(payload.url, "https://example.com/base");
        assert_eq!(payload.headers.len(), 1);
        assert_eq!(payload.auth.kind, "bearer");
        assert_eq!(payload.timeout_ms, Some(0));
        assert_eq!(payload.follow_redirects, Some(false));
        assert_eq!(payload.ssl_verify, None);
        assert_eq!(payload.save_history, Some(false));
        assert_eq!(payload.project_id.as_deref(), Some("p1"));
        assert_eq!(payload.interface_id.as_deref(), Some("i1"));
        assert_eq!(payload.env_id.as_deref(), Some("env1"));
        assert!(payload.temp_vars.is_empty());

        // 空覆盖片段不生效
        let empty_case = TestCase { interface_id: "i1".into(), name: "空覆盖".into(), ..Default::default() };
        let p2 = build_payload(&spec, Some(&empty_case), "空覆盖", None);
        assert_eq!(p2.method, "GET");
        assert_eq!(p2.url, "https://example.com/base");
        assert_eq!(p2.headers.len(), 1);
        assert_eq!(p2.auth.kind, "bearer");
        assert_eq!(p2.env_id, None);

        // 非空覆盖生效
        let full_case = TestCase {
            interface_id: "i1".into(),
            name: "全量覆盖".into(),
            request_override: RequestOverride {
                method: "post".into(),
                url: "https://example.com/override".into(),
                base_url_override: String::new(),
                headers: vec![KV::pair("X-New", "2")],
                params: vec![KV::pair("q", "1")],
                body_type: "json".into(),
                body: r#"{"a":1}"#.into(),
                body_raw_lang: "json".into(),
                auth: Some(AuthConfig { kind: "basic".into(), username: "u".into(), password: "p".into(), ..Default::default() }),
            },
            ..Default::default()
        };
        let p3 = build_payload(&spec, Some(&full_case), "全量覆盖", None);
        assert_eq!(p3.method, "post");
        assert_eq!(p3.url, "https://example.com/override?q=1");
        assert_eq!(p3.headers.len(), 1);
        assert_eq!(p3.headers[0].key, "X-New");
        assert_eq!(p3.body_type, "json");
        assert_eq!(p3.body, r#"{"a":1}"#);
        assert_eq!(p3.body_raw_lang, "json");
        assert_eq!(p3.auth.kind, "basic");
        assert_eq!(p3.auth.username, "u");
        assert_eq!(p3.name, "全量覆盖");
    }

    #[test]
    fn wait_turn_spacing_is_non_blocking_logic() {
        // 纯逻辑检查：interval 为 0 时不等待；非 0 时推进下一个开始时间点
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let next = Mutex::new(Instant::now());
            wait_turn(&next, Duration::from_millis(0)).await;
            let t0 = Instant::now();
            let scheduled0 = *next.lock().unwrap();
            assert!(scheduled0 <= t0); // 0 间隔不推进时间点
            wait_turn(&next, Duration::from_millis(20)).await;
            let t1 = Instant::now();
            let scheduled1 = *next.lock().unwrap();
            assert!(scheduled1 >= t1 + Duration::from_millis(19), "scheduled1 应至少晚于当前 20ms");
            // 第二次调用会等待到上一个时间点之后再推进
            wait_turn(&next, Duration::from_millis(20)).await;
            let t2 = Instant::now();
            assert!(t2 >= t1 + Duration::from_millis(18), "第二次开始应等待间隔：{:?}", t2 - t1);
        });
    }

    #[test]
    fn unused_test_imports_are_referenced() {
        // 保持导入的最小引用，避免 Assertion/ExtractRule 在部分 cfg 下未使用告警
        let _ = Assertion { id: "a".into(), ..Default::default() };
        let _ = ExtractRule { id: "e".into(), ..Default::default() };
    }

    #[test]
    fn compose_script_prepends_common_only_when_user_script_exists() {
        assert_eq!(compose_script_source("", "console.log(1)"), "console.log(1)");
        assert_eq!(compose_script_source("function f(){}", "   "), "");
        assert_eq!(compose_script_source("function f(){}", "f();"), "function f(){}\n;\nf();");
    }

    #[test]
    fn build_plan_items_handles_dataset_rows_and_shared_temp_maps() {
        let conn = setup_db();
        insert_interface(&conn, "i1", None, "接口1");
        let c = make_case(&conn, "c1", "i1", "用例1", true);
        let targets = vec![
            PlanTarget { interface_id: "i1".into(), case: None, variant: None },
            PlanTarget { interface_id: "i1".into(), case: Some(c), variant: None },
        ];

        // 无数据集：所有项共享同一张临时变量表
        let plans = build_plan_items(&targets, 2, None);
        assert_eq!(plans.len(), 4);
        assert_eq!(plans.iter().map(|p| p.seq).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert!(Arc::ptr_eq(&plans[0].temp, &plans[3].temp));
        assert!(plans[0].target.case.is_none());
        assert!(plans[1].target.case.is_some());

        // 有数据集：每行一片独立临时变量表，以行值初始化；同行内共享
        let mut row1 = HashMap::new();
        row1.insert("user".to_string(), "alice".to_string());
        let mut row2 = HashMap::new();
        row2.insert("user".to_string(), "bob".to_string());
        let rows = vec![row1, row2];
        let plans = build_plan_items(&targets, 1, Some(&rows));
        assert_eq!(plans.len(), 4);
        assert_eq!(plans.iter().map(|p| p.seq).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert!(Arc::ptr_eq(&plans[0].temp, &plans[1].temp));
        assert!(Arc::ptr_eq(&plans[2].temp, &plans[3].temp));
        assert!(!Arc::ptr_eq(&plans[0].temp, &plans[2].temp));
        assert_eq!(plans[0].temp.lock().unwrap().get("user").map(String::as_str), Some("alice"));
        assert_eq!(plans[2].temp.lock().unwrap().get("user").map(String::as_str), Some("bob"));
        plans[0].temp.lock().unwrap().insert("token".into(), "t-1".into());
        assert_eq!(plans[1].temp.lock().unwrap().get("token").map(String::as_str), Some("t-1"));
        assert!(plans[2].temp.lock().unwrap().get("token").is_none());
    }

    #[test]
    fn junit_export_includes_failures_errors_and_escapes_xml() {
        let conn = setup_db();
        let mut ok = sample_item(1, true, None, false);
        ok.name = "成功 <&>".into();
        let items = vec![
            ok,
            sample_item(2, false, None, true),
            sample_item(3, false, Some("请求失败：超时"), false),
        ];
        let saved = save_report(&conn, "p1", "计划 & <演示>", Some("env1"), "{}", &items, 250.0, 1_700_000_000_000).unwrap();
        let xml = build_junit_xml(&saved);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("tests=\"3\" failures=\"1\" errors=\"1\""), "{xml}");
        assert!(xml.contains("name=\"计划 &amp; &lt;演示&gt;\""), "{xml}");
        assert!(xml.contains("成功 &lt;&amp;&gt;"), "{xml}");
        assert!(xml.contains("<failure message=\"状态码应等于 201，实际为 200\""), "{xml}");
        assert!(xml.contains("<error message=\"请求失败：超时\""), "{xml}");
        assert_eq!(xml.matches("<testcase ").count(), 3);
        // 通过项为空 testcase，失败/错误项带闭合标签
        assert_eq!(xml.matches("</testcase>").count(), 3);

        let dir = std::env::temp_dir().join(format!("pulse-junit-export-{}", Uuid::new_v4()));
        let file = dir.join("nested").join("report.xml");
        let path_str = file.to_string_lossy().into_owned();
        let returned = export_run_junit(&conn, &saved.run.id, &path_str).unwrap();
        assert_eq!(returned, path_str);
        assert_eq!(fs::read_to_string(&file).unwrap(), xml);
        let _ = fs::remove_dir_all(&dir);
        assert!(export_run_junit(&conn, &saved.run.id, "  ").is_err());
        assert!(matches!(export_run_junit(&conn, "missing", &path_str).unwrap_err(), PulseError::NotFound(_)));
    }

    #[test]
    fn plan_targets_expand_variants_and_filter_by_channel() {
        let conn = setup_db();
        insert_interface(&conn, "i1", None, "接口1");
        let mut c = make_case(&conn, "c1", "i1", "下单", true);
        c.channel = "all".into();
        c.variants = vec![
            cases::CaseVariant { name: "微信-正常".into(), channel: "wechat".into(), enabled: true, ..Default::default() },
            cases::CaseVariant { name: "App-正常".into(), channel: "app".into(), enabled: true, ..Default::default() },
            cases::CaseVariant { name: "停用组".into(), channel: "app".into(), enabled: false, ..Default::default() },
        ];
        cases::save_case(&conn, c.clone(), 100).unwrap();

        // 不筛选渠道：展开 2 个启用变体，跳过基础用例
        let mut p = RunPlanPayload { project_id: "p1".into(), case_ids: vec!["c1".into()], ..Default::default() };
        let t1 = resolve_targets(&conn, &p).unwrap();
        assert_eq!(t1.len(), 2);
        assert_eq!(t1[0].variant.as_ref().unwrap().name, "微信-正常");
        assert_eq!(t1[1].variant.as_ref().unwrap().name, "App-正常");

        // 按渠道 app 过滤：只跑 App-正常
        p.channels = vec!["app".into()];
        let t2 = resolve_targets(&conn, &p).unwrap();
        assert_eq!(t2.len(), 1);
        assert_eq!(t2[0].variant.as_ref().unwrap().name, "App-正常");

        // 无变体用例按 case.channel 过滤
        let mut c2 = make_case(&conn, "c2", "i1", "渠道专属", true);
        c2.channel = "h5".into();
        cases::save_case(&conn, c2, 101).unwrap();
        p.case_ids = vec!["c2".into()];
        p.channels = vec!["app".into()];
        assert!(resolve_targets(&conn, &p).is_err());
    }

    #[test]
    fn case_params_override_replaces_same_key_in_url_query() {
        let mut spec = base_spec();
        spec.url = "https://example.com/api?q=1&keep=yes".into();
        let c = TestCase {
            interface_id: spec.id.clone(),
            name: "query覆盖".into(),
            request_override: RequestOverride {
                params: vec![KV::pair("q", "2"), KV { key: "off".into(), value: "x".into(), enabled: false, description: String::new(), secret: false }],
                ..Default::default()
            },
            ..Default::default()
        };
        let p = build_payload(&spec, Some(&c), "query覆盖", None);
        assert_eq!(p.url, "https://example.com/api?q=2&keep=yes");
    }

    #[test]
    fn plan_targets_filter_by_multi_tags_and_categories() {
        let c1 = TestCase {
            interface_id: "i1".into(), name: "比亚迪成功".into(),
            tags: vec!["比亚迪".into(), "重点".into()], category: "正向".into(),
            ..Default::default()
        };
        let c2 = TestCase {
            interface_id: "i1".into(), name: "吉利失败".into(),
            tags: vec!["吉利".into()], category: "负向".into(),
            ..Default::default()
        };
        let all_cases = vec![c1, c2];
        let mut targets = Vec::new();
        for c in &all_cases {
            push_case_plan_targets(&mut targets, c, &[], &[]);
        }
        assert_eq!(targets.len(), 2);

        let mut by_tag = Vec::new();
        push_case_plan_targets(&mut by_tag, &all_cases[0], &["比亚迪".to_string()], &[]);
        assert_eq!(by_tag.len(), 1);
        assert_eq!(by_tag[0].case.as_ref().unwrap().name, "比亚迪成功");

        let mut both = Vec::new();
        push_case_plan_targets(&mut both, &all_cases[1], &["吉利".to_string()], &["负向".to_string()]);
        assert_eq!(both.len(), 1);
        push_case_plan_targets(&mut both, &all_cases[0], &["比亚迪".to_string()], &["负向".to_string()]);
        assert_eq!(both.len(), 1, "category mismatch must be excluded");
    }

    #[test]
    fn scenario_condition_expression_supports_vars_compare_logic() {
        let mut vars = HashMap::new();
        vars.insert("status".into(), "200".into());
        vars.insert("code".into(), "0".into());
        vars.insert("msg".into(), "order created ok".into());
        vars.insert("items".into(), r#"[{"id":1},{"id":2}]"#.into());
        vars.insert("flag".into(), "true".into());
        vars.insert("empty".into(), "".into());
        assert!(eval_scenario_condition("", &vars));
        assert!(eval_scenario_condition("{{status}} == 200", &vars));
        assert!(eval_scenario_condition("status == 200", &vars));
        assert!(!eval_scenario_condition("status != 200", &vars));
        assert!(eval_scenario_condition("status >= 200 && code == 0", &vars));
        assert!(eval_scenario_condition("status == 500 || status == 200", &vars));
        assert!(!eval_scenario_condition("status == 500 || code == 1", &vars));
        assert!(eval_scenario_condition("msg contains created", &vars));
        assert!(eval_scenario_condition("!(status == 500) && flag", &vars));
        assert!(!eval_scenario_condition("empty", &vars));
        assert!(!eval_scenario_condition("!flag", &vars));
        assert!(eval_scenario_condition("{{code}} == 0", &vars));
        let rendered = render_scenario_expr("{{items}}", &vars);
        let arr: serde_json::Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 2);
        assert!(estimate_step_repeat(&ScenarioStep { for_each: "[1,2,3]".into(), ..Default::default() }) == 3);
        assert!(estimate_step_repeat(&ScenarioStep { loop_count: 5, ..Default::default() }) == 5);
    }
}
