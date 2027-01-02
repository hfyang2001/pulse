use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use base64::Engine as _;
use rusqlite::Connection;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::changelog;
use crate::cookies;
use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::http;
use crate::json_engine;
use crate::models::*;
use crate::package;
use crate::state::AppState;

/// Responses larger than this are kept inline only as a preview; the full body is written to a local blob file.
const INLINE_LIMIT: usize = 256 * 1024;
/// Bodies larger than this skip SIMD JSON tree parsing and fall back to raw text view.
const JSON_PARSE_LIMIT: usize = 16 * 1024 * 1024;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

fn lock_docs(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, crate::state::JsonDocStore>> {
    state.json_docs.lock().map_err(|_| PulseError::Other("JSON 缓存锁异常".into()))
}

/// Persist an OAuth2 access token into the active environment's variables (best effort).
fn write_back_env_var(state: &AppState, env_id: Option<&str>, var_name: &str, token: &str) {
    let env_id = match env_id {
        Some(e) if !e.is_empty() => e,
        _ => return,
    };
    let name = var_name.trim();
    if name.is_empty() {
        return;
    }
    if let Ok(conn) = lock_db(state) {
        let _ = db::set_env_var(&conn, env_id, name, token);
    }
}

// ===================== projects =====================

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> PulseResult<Vec<Project>> {
    let conn = lock_db(&state)?;
    db::list_projects(&conn)
}

#[tauri::command]
pub fn create_project(state: State<'_, AppState>, name: String) -> PulseResult<Project> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(PulseError::BadInput("项目名称不能为空".into()));
    }
    let now = now_ms();
    let project = Project {
        id: Uuid::new_v4().to_string(),
        name,
        description: String::new(),
        icon: String::new(),
        created_at: now,
        updated_at: now,
        interface_count: 0,
        environment_count: 0,
    };
    let result = {
        let conn = lock_db(&state)?;
        db::insert_project(&conn, &project)
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result?;
    Ok(project)
}

#[tauri::command]
pub fn update_project(state: State<'_, AppState>, update: ProjectUpdate) -> PulseResult<Project> {
    let now = now_ms();
    let icon: String = update.icon.trim().chars().take(8).collect();
    let next = ProjectUpdate {
        id: update.id.trim().to_string(),
        name: update.name.trim().to_string(),
        description: update.description.trim().chars().take(500).collect(),
        icon,
    };
    let result = {
        let conn = lock_db(&state)?;
        db::update_project(&conn, &next, now)
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let result = {
        let conn = lock_db(&state)?;
        db::delete_project(&conn, &id)
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

// ===================== folders & project tree =====================

/// Folders + interfaces of a project in one round trip (the sidebar builds its tree from this).
#[tauri::command]
pub fn list_tree(state: State<'_, AppState>, project_id: String) -> PulseResult<ProjectTree> {
    let conn = lock_db(&state)?;
    db::list_tree(&conn, &project_id)
}

#[tauri::command]
pub fn save_folder(state: State<'_, AppState>, mut folder: Folder) -> PulseResult<Folder> {
    let now = now_ms();
    if folder.project_id.trim().is_empty() {
        return Err(PulseError::BadInput("目录必须归属于某个项目".into()));
    }
    if folder.id.trim().is_empty() {
        folder.id = Uuid::new_v4().to_string();
    }
    folder.project_id = folder.project_id.trim().to_string();
    folder.parent_id = folder
        .parent_id
        .take()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let name: String = folder.name.trim().chars().take(80).collect();
    folder.name = if name.is_empty() { "新建目录".into() } else { name };
    if folder.created_at == 0 {
        folder.created_at = now;
    }
    folder.updated_at = now;
    let result = {
        let conn = lock_db(&state)?;
        db::upsert_folder(&conn, &mut folder)
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result?;
    Ok(folder)
}

/// Delete a folder with its whole subtree. Interfaces inside are moved back to the project root
/// unless `delete_interfaces` is true, in which case they are removed too.
#[tauri::command]
pub fn delete_folder(state: State<'_, AppState>, id: String, delete_interfaces: Option<bool>) -> PulseResult<FolderDeleteResult> {
    let result = {
        let conn = lock_db(&state)?;
        db::delete_folder(&conn, &id, delete_interfaces.unwrap_or(false), now_ms())
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

/// Rewrite the children of `parent_id` (folders first, then interfaces) to match the given order.
/// Nodes listed here are also re-parented to `parent_id`; cycles are rejected.
#[tauri::command]
pub fn reorder_nodes(
    state: State<'_, AppState>,
    project_id: String,
    parent_id: Option<String>,
    folders: Vec<String>,
    interfaces: Vec<String>,
) -> PulseResult<()> {
    let result = {
        let conn = lock_db(&state)?;
        db::reorder_nodes(&conn, &project_id, parent_id.as_deref(), &folders, &interfaces, now_ms())
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

#[tauri::command]
pub fn move_interface(state: State<'_, AppState>, id: String, folder_id: Option<String>) -> PulseResult<()> {
    let result = (|| -> PulseResult<()> {
        let now = now_ms();
        let conn = lock_db(&state)?;
        // 先取移动前的快照，用于写入「所属目录」变更记录
        let before = db::get_interface(&conn, &id)?;
        db::with_tx(&conn, |c| {
            db::move_interface(c, &id, folder_id.as_deref(), now)?;
            changelog::record_interface_moved(c, &before, folder_id.as_deref(), now)
        })
    })();
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

#[tauri::command]
pub fn duplicate_interface(state: State<'_, AppState>, id: String) -> PulseResult<ApiSpec> {
    let result = (|| -> PulseResult<ApiSpec> {
        let now = now_ms();
        let conn = lock_db(&state)?;
        let copy = db::duplicate_interface(&conn, &id, &Uuid::new_v4().to_string(), now)?;
        // 副本已创建，变更记录失败不阻断主流程
        let _ = changelog::record_interface_saved(&conn, None, &copy, now);
        Ok(copy)
    })();
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

// ===================== interfaces =====================

#[tauri::command]
pub fn list_interfaces(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<ApiSpec>> {
    let conn = lock_db(&state)?;
    db::list_interfaces(&conn, &project_id)
}

#[tauri::command]
pub fn save_interface(state: State<'_, AppState>, mut spec: ApiSpec) -> PulseResult<ApiSpec> {
    let now = now_ms();
    if spec.id.is_empty() {
        spec.id = Uuid::new_v4().to_string();
    }
    if spec.project_id.is_empty() {
        return Err(PulseError::BadInput("接口必须归属于某个项目".into()));
    }
    if spec.created_at == 0 {
        spec.created_at = now;
    }
    spec.updated_at = now;
    spec.method = spec.method.trim().to_uppercase();
    spec.folder_id = spec.folder_id.take().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if spec.name.trim().is_empty() {
        spec.name = "未命名接口".into();
    }
    spec.status = spec.status.trim().chars().take(40).collect();
    spec.owner = spec.owner.trim().chars().take(80).collect();
    let mut tags: Vec<String> = Vec::new();
    for raw in &spec.tags {
        let tag = raw.trim();
        if tag.is_empty() || tags.iter().any(|t| t.as_str() == tag) {
            continue;
        }
        tags.push(tag.to_string());
        if tags.len() >= 20 {
            break;
        }
    }
    spec.tags = tags;
    let result = (|| -> PulseResult<()> {
        let conn = lock_db(&state)?;
        // 保存前读取旧接口，按字段差异写入接口变更记录（新建时 before 为 None）
        let before = db::get_interface(&conn, &spec.id).ok();
        db::with_tx(&conn, |c| {
            db::upsert_interface(c, &mut spec)?;
            changelog::record_interface_saved(c, before.as_ref(), &spec, now)
        })
    })();
    if result.is_ok() {
        state.invalidate_search();
    }
    result?;
    Ok(spec)
}

#[tauri::command]
pub fn delete_interface(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let result = (|| -> PulseResult<()> {
        let now = now_ms();
        let conn = lock_db(&state)?;
        let before = db::get_interface(&conn, &id).ok();
        db::with_tx(&conn, |c| {
            db::delete_interface(c, &id)?;
            if let Some(b) = before.as_ref() {
                changelog::record_interface_deleted(c, b, now)?;
            }
            Ok(())
        })
    })();
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}

// ===================== global search =====================

/// Case-insensitive search across a project's interfaces (in-memory index, invalidated on writes).
#[tauri::command]
pub fn search_interfaces(
    state: State<'_, AppState>,
    project_id: String,
    query: String,
    limit: Option<u32>,
) -> PulseResult<Vec<SearchHit>> {
    if project_id.trim().is_empty() || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let conn = lock_db(&state)?;
    let mut index = state
        .search
        .lock()
        .map_err(|_| PulseError::Other("搜索索引锁异常".into()))?;
    index.search(&conn, &project_id, &query, limit)
}

// ===================== environments =====================

#[tauri::command]
pub fn list_environments(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Environment>> {
    let conn = lock_db(&state)?;
    db::list_environments(&conn, &project_id)
}

#[tauri::command]
pub fn save_environment(state: State<'_, AppState>, mut env: Environment) -> PulseResult<Environment> {
    let now = now_ms();
    if env.id.is_empty() {
        env.id = Uuid::new_v4().to_string();
    }
    if env.project_id.is_empty() {
        return Err(PulseError::BadInput("环境必须归属于某个项目".into()));
    }
    if env.created_at == 0 {
        env.created_at = now;
    }
    env.updated_at = now;
    if env.name.trim().is_empty() {
        env.name = "未命名环境".into();
    }
    let conn = lock_db(&state)?;
    db::upsert_environment(&conn, &mut env)?;
    Ok(env)
}

#[tauri::command]
pub fn resolve_request_url(
    state: State<'_, AppState>,
    url: String,
    project_id: Option<String>,
    env_id: Option<String>,
    interface_id: Option<String>,
    base_url_override: Option<String>,
) -> PulseResult<String> {
    let conn = lock_db(&state)?;
    let spec = interface_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|iid| db::get_interface(&conn, iid).ok());
    let pid = project_id
        .filter(|p| !p.trim().is_empty())
        .or_else(|| spec.as_ref().map(|s| s.project_id.clone()));
    let folder_id = spec.as_ref().and_then(|s| s.folder_id.as_deref());
    let mut vars = crate::vars::resolve_for_request(&conn, pid.as_deref(), env_id.as_deref(), folder_id, &[])?;
    let mctx = crate::vars::interface_match_ctx(&conn, interface_id.as_deref());
    crate::vars::apply_channel_base_url_with_ctx(&conn, pid.as_deref(), env_id.as_deref(), &url, &mctx, &mut vars);
    if let Some(ov) = base_url_override.as_deref() {
        crate::vars::apply_explicit_base_url_override(ov, &mut vars);
    } else if let Some(s) = spec.as_ref() {
        crate::vars::apply_explicit_base_url_override(&s.design_params.base_url_override, &mut vars);
    }
    let (resolved, _) = crate::http::resolve_url_with_vars(&url, &vars)?;
    Ok(resolved)
}

#[tauri::command]
pub fn get_env_stack(state: State<'_, AppState>, project_id: String) -> PulseResult<crate::vars::EnvStack> {
    let conn = lock_db(&state)?;
    Ok(crate::vars::load_env_stack(&conn, project_id.trim()))
}

#[tauri::command]
pub fn save_env_stack(
    state: State<'_, AppState>,
    project_id: String,
    stack: crate::vars::EnvStack,
) -> PulseResult<crate::vars::EnvStack> {
    let conn = lock_db(&state)?;
    crate::vars::save_env_stack(&conn, project_id.trim(), stack)
}

#[tauri::command]
pub fn preview_env_stack(
    state: State<'_, AppState>,
    project_id: String,
    env_id: Option<String>,
    stack: crate::vars::EnvStack,
) -> PulseResult<Vec<crate::vars::EnvVarPreviewRow>> {
    let conn = lock_db(&state)?;
    crate::vars::preview_env_stack(&conn, project_id.trim(), env_id.as_deref(), &stack)
}

#[tauri::command]
pub fn delete_environment(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    db::delete_environment(&conn, &id)
}

// ===================== settings =====================

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> PulseResult<AppSettings> {
    let conn = lock_db(&state)?;
    db::get_settings(&conn)
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> PulseResult<AppSettings> {
    let conn = lock_db(&state)?;
    db::save_settings(&conn, &settings)?;
    crate::script::set_custom_node_path(&settings.node_path);
    db::get_settings(&conn)
}

// ===================== sending requests =====================

#[tauri::command]
pub async fn send_request(state: State<'_, AppState>, payload: RequestPayload) -> PulseResult<ResponsePayload> {
    let request_id = if payload.request_id.trim().is_empty() {
        Uuid::new_v4().to_string()
    } else {
        payload.request_id.clone()
    };
    let token = CancellationToken::new();
    {
        let mut cancels = state.cancels.lock().map_err(|_| PulseError::Other("取消表锁异常".into()))?;
        cancels.insert(request_id.clone(), token.clone());
    }
    let result = run_request(&state, &payload, &request_id, &token).await;
    if let Ok(mut cancels) = state.cancels.lock() {
        cancels.remove(&request_id);
    }
    result
}

#[tauri::command]
pub fn cancel_request(state: State<'_, AppState>, request_id: String) -> bool {
    if let Ok(cancels) = state.cancels.lock() {
        if let Some(token) = cancels.get(&request_id) {
            token.cancel();
            return true;
        }
    }
    false
}

/// 清除内存中的 OAuth2 令牌缓存：env_id 为空清全部，否则只清该环境的条目；返回清除数量。
#[tauri::command]
pub fn clear_oauth_tokens(state: State<'_, AppState>, env_id: Option<String>) -> PulseResult<usize> {
    let env = env_id.as_deref().filter(|s| !s.is_empty());
    match state.oauth_tokens.lock() {
        Ok(mut cache) => Ok(cache.clear(env)),
        Err(poisoned) => Ok(poisoned.into_inner().clear(env)),
    }
}

/// 已完成变量替换、公共参数、Cookie 注入与 OAuth2 解析的请求（不实际发送）。
struct PreparedRequest {
    built: http::BuiltRequest,
    effective: RequestPayload,
    vars: std::collections::HashMap<String, String>,
    follow_redirects: bool,
    ssl_verify: bool,
}

async fn prepare_request(state: &AppState, payload: RequestPayload) -> PulseResult<PreparedRequest> {
    let project_id = payload.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let interface_id = payload.interface_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let env_id = payload.env_id.as_deref().filter(|s| !s.is_empty());
    let (vars, settings, ext_settings, mut effective) = {
        let conn = lock_db(state)?;
        let folder_id = match interface_id {
            Some(iid) => db::get_interface(&conn, iid).ok().and_then(|s| s.folder_id),
            None => None,
        };
        let vars = crate::vars::resolve_for_request(&conn, project_id, env_id, folder_id.as_deref(), &payload.temp_vars)?;
        let settings = db::get_settings(&conn)?;
        let ext_settings = crate::netclient::load_ext_settings(&conn).unwrap_or_default();
        let mut effective = payload.clone();
        if let Some(pid) = project_id {
            crate::vars::apply_common_params(&conn, pid, &mut effective)?;
        }
        // P1-3：接口 Auth 为 inherit 时继承目录鉴权（找不到回退 none）
        if interface_id.is_some() {
            crate::folder_cfg::apply_folder_auth(&conn, folder_id.as_deref(), &mut effective.auth);
        }
        (vars, settings, ext_settings, effective)
    };
    let resolved = http::resolve_request_options(&settings, &effective);
    let client = state.client_for_settings(&ext_settings, resolved.follow_redirects, resolved.ssl_verify)?;

    // OAuth2: resolve an access token through the shared cache, then assemble as bearer.
    // Unlike run_request this never writes the token back into environment variables.
    let mut extra_unresolved: Vec<String> = Vec::new();
    if effective.auth.kind == "oauth2" {
        let outcome = crate::auth::oauth2_access_token(
            &client,
            &state.oauth_tokens,
            &effective.auth,
            &vars,
            env_id,
        )
        .await?;
        extra_unresolved = outcome.unresolved;
        effective.auth.kind = "bearer".into();
        effective.auth.token = outcome.access_token;
    }
    effective.timeout_ms = Some(resolved.timeout_ms);
    effective.follow_redirects = Some(resolved.follow_redirects);
    effective.ssl_verify = Some(resolved.ssl_verify);
    // 兼容带注释的 JSON：发送 / 生成 cURL / 生成代码前自动去除 JSON 注释
    http::apply_json_comment_compat(&mut effective, settings.json_comments);

    let mut vars = vars;
    if let Ok(conn) = lock_db(state) {
        let mctx = crate::vars::interface_match_ctx(&conn, interface_id);
        crate::vars::apply_channel_base_url_with_ctx(&conn, project_id, env_id, &effective.url, &mctx, &mut vars);
    }
    let mut built = http::build_request(&effective, &vars)?;
    for name in extra_unresolved {
        if !built.unresolved.iter().any(|u| u == &name) {
            built.unresolved.push(name);
        }
    }
    if let Some(pid) = project_id {
        inject_project_cookies(state, pid, &mut built);
    }
    Ok(PreparedRequest {
        built,
        effective,
        vars,
        follow_redirects: resolved.follow_redirects,
        ssl_verify: resolved.ssl_verify,
    })
}

/// 生成与当前请求等价的 bash cURL 命令（不实际发送请求）。
#[tauri::command]
pub async fn build_curl(state: State<'_, AppState>, payload: RequestPayload) -> PulseResult<String> {
    let p = prepare_request(&state, payload).await?;
    http::curl_from(&p.built, &p.effective, &p.vars, p.follow_redirects, p.ssl_verify)
}

/// 生成与当前请求等价的代码（curl / fetch / axios / python），不实际发送请求。
#[tauri::command]
pub async fn build_code(state: State<'_, AppState>, payload: RequestPayload, lang: String) -> PulseResult<String> {
    let p = prepare_request(&state, payload).await?;
    crate::codegen::render(&lang, &p.built, &p.effective, &p.vars, p.follow_redirects, p.ssl_verify)
}

// ===================== cookies =====================

#[tauri::command]
pub fn list_cookies(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Cookie>> {
    let conn = lock_db(&state)?;
    db::list_cookies(&conn, &project_id)
}

#[tauri::command]
pub fn save_cookie(state: State<'_, AppState>, mut cookie: Cookie) -> PulseResult<Cookie> {
    cookie.project_id = cookie.project_id.trim().to_string();
    if cookie.project_id.is_empty() {
        return Err(PulseError::BadInput("Cookie 必须归属于某个项目".into()));
    }
    let domain = cookie.domain.trim().trim_start_matches('.').to_ascii_lowercase();
    if domain.is_empty() {
        return Err(PulseError::BadInput("Cookie 域不能为空".into()));
    }
    let name = cookie.name.trim().to_string();
    if name.is_empty() {
        return Err(PulseError::BadInput("Cookie 名称不能为空".into()));
    }
    let path = cookie.path.trim();
    let path = if path.starts_with('/') { path.to_string() } else { "/".to_string() };
    cookie.domain = domain;
    cookie.name = name;
    cookie.path = path;
    let conn = lock_db(&state)?;
    db::upsert_cookie(&conn, &cookie, now_ms())
}

#[tauri::command]
pub fn delete_cookie(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    db::delete_cookie(&conn, &id)
}

#[tauri::command]
pub fn clear_cookies(state: State<'_, AppState>, project_id: String) -> PulseResult<usize> {
    let conn = lock_db(&state)?;
    db::clear_cookies(&conn, &project_id)
}

/// 按项目 Cookie 库给请求注入 Cookie 头（手动 Cookie 头保留并追加）；URL 解析失败时跳过。
fn inject_project_cookies(state: &AppState, project_id: &str, built: &mut http::BuiltRequest) {
    let Ok(url) = url::Url::parse(&built.url) else {
        return;
    };
    let now = now_ms();
    let candidates = match lock_db(state) {
        Ok(conn) => db::cookie_candidates_for_url(
            &conn,
            project_id,
            url.host_str().unwrap_or(""),
            url.path(),
            url.scheme().eq_ignore_ascii_case("https"),
            now,
        )
        .unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    if let Some(header) = cookies::cookie_header_for(&url, &candidates, now) {
        http::append_cookie_header(built, Some(&header));
    }
}

/// 把响应里的 Set-Cookie 写入项目 Cookie 库：已过期的按自然键删除，其余 upsert。
/// 返回 (保存（新增/更新）的 Cookie 数量, 每个已解析 Set-Cookie 的明细)；
/// 所有存储错误都吞掉，不影响请求结果。
fn save_response_cookies(
    state: &AppState,
    project_id: &str,
    raw: &http::RawResponse,
    request_url: &str,
) -> (usize, Vec<ResponseCookie>) {
    let now = now_ms();
    let Some(final_url) = url::Url::parse(&raw.final_url)
        .or_else(|_| url::Url::parse(request_url))
        .ok()
    else {
        return (0, Vec::new());
    };
    let mut saved = 0usize;
    let mut out: Vec<ResponseCookie> = Vec::new();
    for h in raw.headers.iter().filter(|h| h.key.eq_ignore_ascii_case("set-cookie")) {
        let Some(parsed) = cookies::parse_set_cookie(&h.value, &final_url, now) else {
            continue;
        };
        let expired = parsed.expires_at.map(|e| e <= now).unwrap_or(false);
        let mut report = ResponseCookie {
            name: parsed.name.clone(),
            value: parsed.value.clone(),
            domain: parsed.domain.clone(),
            path: parsed.path.clone(),
            expires_at: parsed.expires_at,
            http_only: parsed.http_only,
            secure: parsed.secure,
            same_site: parsed.same_site.clone(),
            stored: false,
            expired,
        };
        if expired {
            if let Ok(conn) = lock_db(state) {
                let _ = db::delete_cookie_by_key(&conn, project_id, &parsed.domain, &parsed.name, &parsed.path);
            }
            out.push(report);
            continue;
        }
        let cookie = cookies::cookie_from_set_cookie(parsed, project_id, now);
        if let Ok(conn) = lock_db(state) {
            if db::upsert_cookie(&conn, &cookie, now).is_ok() {
                saved += 1;
                report.stored = true;
            }
        }
        out.push(report);
    }
    (saved, out)
}

fn load_env_vars(state: &AppState, env_id: &str) -> HashMap<String, String> {
    match lock_db(state) {
        Ok(conn) => db::env_vars(&conn, env_id),
        Err(_) => HashMap::new(),
    }
}

fn load_global_vars(state: &AppState, project_id: Option<&str>) -> HashMap<String, String> {
    let Some(pid) = project_id else { return HashMap::new(); };
    match lock_db(state) {
        Ok(conn) => match crate::vars::list_variables(&conn, pid) {
            Ok(list) => list
                .into_iter()
                .filter(|v| v.enabled && v.scope == "global" && !v.key.trim().is_empty())
                .map(|v| (v.key, v.value))
                .collect(),
            Err(_) => HashMap::new(),
        },
        Err(_) => HashMap::new(),
    }
}

fn apply_script_writes(
    state: &AppState,
    env_id: Option<&str>,
    project_id: Option<&str>,
    set_env: &HashMap<String, String>,
    set_global: &HashMap<String, String>,
) {
    if set_env.is_empty() && set_global.is_empty() {
        return;
    }
    let now = now_ms();
    if let Ok(conn) = lock_db(state) {
        if let Some(eid) = env_id {
            for (k, v) in set_env {
                let _ = db::set_env_var(&conn, eid, k, v);
            }
        }
        if let Some(pid) = project_id {
            for (k, v) in set_global {
                let _ = crate::vars::set_global_var(&conn, pid, k, v, now);
            }
        }
    }
}

async fn run_request(
    state: &AppState,
    payload: &RequestPayload,
    request_id: &str,
    token: &CancellationToken,
) -> PulseResult<ResponsePayload> {
    let project_id = payload.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let interface_id = payload.interface_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let env_id = payload.env_id.as_deref().filter(|s| !s.is_empty());
    let (mut vars, settings, ext_settings, mut effective) = {
        let conn = lock_db(state)?;
        let folder_id = match interface_id {
            Some(iid) => db::get_interface(&conn, iid).ok().and_then(|s| s.folder_id),
            None => None,
        };
        let vars = crate::vars::resolve_for_request(&conn, project_id, env_id, folder_id.as_deref(), &payload.temp_vars)?;
        let settings = db::get_settings(&conn)?;
        let ext_settings = crate::netclient::load_ext_settings(&conn).unwrap_or_default();
        let mut effective = payload.clone();
        if let Some(pid) = project_id {
            crate::vars::apply_common_params(&conn, pid, &mut effective)?;
        }
        // P1-3：接口 Auth 为 inherit 时继承目录鉴权（找不到回退 none）
        if interface_id.is_some() {
            crate::folder_cfg::apply_folder_auth(&conn, folder_id.as_deref(), &mut effective.auth);
        }
        (vars, settings, ext_settings, effective)
    };
    let resolved = http::resolve_request_options(&settings, &effective);
    let client = state.client_for_settings(&ext_settings, resolved.follow_redirects, resolved.ssl_verify)?;

    // 前置脚本：在请求构建与变量替换前执行（公共脚本库 → 目录继承 → 接口脚本）
    let mut console_logs: Vec<String> = Vec::new();
    let (pre_full, post_full) = match interface_id {
        Some(iid) => match lock_db(state) {
            Ok(conn) => match crate::script::effective_scripts(&conn, iid) {
                Ok(pair) => pair,
                Err(_) => (String::new(), String::new()),
            },
            Err(_) => (String::new(), String::new()),
        },
        None => (String::new(), String::new()),
    };
    if !pre_full.trim().is_empty() {
        let merged_env = match lock_db(state) {
            Ok(conn) => crate::vars::merged_env_vars(&conn, project_id, env_id),
            Err(_) => env_id.map(|e| load_env_vars(state, e)).unwrap_or_default(),
        };
        let ctx = crate::script::ScriptContext {
            stage: "pre".into(),
            request: crate::script::ScriptRequest {
                method: effective.method.clone(),
                url: effective.url.clone(),
                headers: effective.headers.iter().filter(|k| k.enabled).map(|k| KV::pair(&k.key, &k.value)).collect(),
                body: effective.body.clone(),
            },
            response: None,
            variables: vars.clone(),
            env_vars: merged_env,
            global_vars: load_global_vars(state, project_id),
        };
        let outcome = tokio::select! {
            biased;
            _ = token.cancelled() => return Err(PulseError::Cancelled),
            res = crate::script::execute_script(&pre_full, &ctx) => res,
        }
        .map_err(|e| PulseError::BadInput(format!("前置脚本失败：{e}")))?;
        crate::script::apply_request_mutations(&outcome, &mut effective);
        for (k, v) in outcome.variables {
            vars.insert(k, v);
        }
        apply_script_writes(state, env_id, project_id, &outcome.set_env, &outcome.set_global);
        console_logs.extend(outcome.logs);
    }

    // oauth2：先取 access token（内存缓存），再以 bearer 方式组装请求；历史记录仍保存原始 auth 配置
    let mut oauth_resolved: Option<RequestPayload> = None;
    let mut extra_unresolved: Vec<String> = Vec::new();
    if effective.auth.kind == "oauth2" {
        let outcome = tokio::select! {
            biased;
            _ = token.cancelled() => return Err(PulseError::Cancelled),
            res = crate::auth::oauth2_access_token(
                &client,
                &state.oauth_tokens,
                &effective.auth,
                &vars,
                env_id,
            ) => res?,
        };
        if effective.auth.write_back_env {
            write_back_env_var(state, env_id, &effective.auth.env_var_name, &outcome.access_token);
        }
        let mut resolved_auth = effective.clone();
        resolved_auth.auth.kind = "bearer".into();
        resolved_auth.auth.token = outcome.access_token;
        extra_unresolved = outcome.unresolved;
        oauth_resolved = Some(resolved_auth);
    }
    effective = oauth_resolved.unwrap_or_else(|| effective.clone());
    effective.timeout_ms = Some(resolved.timeout_ms);
    effective.follow_redirects = Some(resolved.follow_redirects);
    effective.ssl_verify = Some(resolved.ssl_verify);
    // 兼容带注释的 JSON：发送前自动移除 JSON Raw 请求体中的注释
    http::apply_json_comment_compat(&mut effective, settings.json_comments);
    if let Ok(conn) = lock_db(state) {
        let mctx = crate::vars::interface_match_ctx(&conn, interface_id);
        crate::vars::apply_channel_base_url_with_ctx(&conn, project_id, env_id, &effective.url, &mctx, &mut vars);
    }
    let mut built = http::build_request(&effective, &vars)?;
    for name in extra_unresolved {
        if !built.unresolved.iter().any(|u| u == &name) {
            built.unresolved.push(name);
        }
    }
    if let Some(pid) = project_id {
        inject_project_cookies(state, pid, &mut built);
    }
    // 在注入 Cookie 之后捕获，响应里展示实际发出的请求头
    let request_headers: Vec<KV> = built.headers.iter().map(|(k, v)| KV::pair(k, v)).collect();
    // 实际请求体快照（动态变量已在本轮构建中解析）：响应「实际请求」页签与历史记录共用
    let captured_body = http::capture_request_body(built.body.as_deref());
    let request_size_bytes = built.headers.iter().map(|(k, v)| k.len() + v.len() + 4).sum::<usize>()
        + built.body.as_ref().map(|b| b.len()).unwrap_or(0);

    // 连接预探测：仅在未使用代理时测量 DNS / TCP / TLS，避免绕过代理产生误导数据
    let timing = if ext_settings.proxy_mode == "none" {
        crate::timing::preflight(&built.url).await
    } else {
        None
    };

    let raw = tokio::select! {
        biased;
        _ = token.cancelled() => return Err(PulseError::Cancelled),
        res = http::execute(&client, &built) => res?,
    };

    let now = now_ms();

    // 后置脚本：响应到达后执行，可读取响应并写回环境 / 全局变量；脚本报错使本次请求失败
    if !post_full.trim().is_empty() {
        let merged_env = match lock_db(state) {
            Ok(conn) => crate::vars::merged_env_vars(&conn, project_id, env_id),
            Err(_) => env_id.map(|e| load_env_vars(state, e)).unwrap_or_default(),
        };
        let body_text = if http::classify_text(&raw.content_type, &raw.bytes) {
            let end = raw.bytes.len().min(200 * 1024);
            String::from_utf8_lossy(&raw.bytes[..end]).to_string()
        } else {
            format!("（二进制响应，{} 字节）", raw.bytes.len())
        };
        let ctx = crate::script::ScriptContext {
            stage: "post".into(),
            request: crate::script::ScriptRequest {
                method: built.method.as_str().to_string(),
                url: built.url.clone(),
                headers: built.headers.iter().map(|(k, v)| KV::pair(k, v)).collect(),
                body: built.body.as_ref().map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default(),
            },
            response: Some(crate::script::ScriptResponse {
                status: raw.status,
                headers: raw.headers.clone(),
                body: body_text,
            }),
            variables: vars.clone(),
            env_vars: merged_env,
            global_vars: load_global_vars(state, project_id),
        };
        let outcome = tokio::select! {
            biased;
            _ = token.cancelled() => return Err(PulseError::Cancelled),
            res = crate::script::execute_script(&post_full, &ctx) => res,
        }
        .map_err(|e| PulseError::BadInput(format!("后置脚本失败：{e}")))?;
        apply_script_writes(state, env_id, project_id, &outcome.set_env, &outcome.set_global);
        console_logs.extend(outcome.logs);
    }
    // 响应到达后同步落库 Set-Cookie（不跨 await 持锁）
    let (cookies_saved, response_cookies) = match project_id {
        Some(pid) => save_response_cookies(state, pid, &raw, &built.url),
        None => (0, Vec::new()),
    };
    let size = raw.bytes.len();
    let is_text = http::classify_text(&raw.content_type, &raw.bytes);
    let truncated = size > INLINE_LIMIT;
    let body_b64 = if !is_text && size <= INLINE_LIMIT {
        Some(base64::engine::general_purpose::STANDARD.encode(&raw.bytes))
    } else {
        None
    };

    let body_ref = if truncated {
        let id = Uuid::new_v4().to_string();
        tokio::fs::write(state.blob_dir.join(format!("{id}.bin")), &raw.bytes).await?;
        Some(id)
    } else {
        None
    };

    let preview_bytes = &raw.bytes[..size.min(INLINE_LIMIT)];
    let body_preview = if is_text {
        http::preview_text(preview_bytes)
    } else {
        format!(
            "（二进制响应，{} 字节）\n{}",
            size,
            http::hex_dump(&raw.bytes[..size.min(512)])
        )
    };

    let mut is_json = false;
    let mut json_doc_id: Option<String> = None;
    let mut json_note: Option<String> = None;
    let lowered_ct = raw.content_type.to_ascii_lowercase();
    let expected_json = lowered_ct.contains("json");
    let looks_json = raw
        .bytes
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .map(|b| *b == b'{' || *b == b'[')
        .unwrap_or(false);

    if size > 0 && (expected_json || looks_json) && is_text {
        if size > JSON_PARSE_LIMIT {
            if expected_json {
                json_note = Some(format!(
                    "响应体约 {:.1} MB，超过 16 MB 的 JSON 树解析上限，已回退为原始文本视图",
                    size as f64 / (1024.0 * 1024.0)
                ));
            }
        } else if let Ok(text) = std::str::from_utf8(&raw.bytes) {
            // 先做零 DOM 分配的流式语法校验；只有用户真正展开 JSON 树或搜索时才 parse_doc 建树，降低 CPU 与常驻内存
            let mut de = serde_json::Deserializer::from_str(text);
            let checked = <serde::de::IgnoredAny as serde::Deserialize>::deserialize(&mut de).and_then(|_| de.end());
            match checked {
                Ok(()) => {
                    let id = Uuid::new_v4().to_string();
                    lock_docs(state)?.insert_pending(id.clone(), Arc::<str>::from(text));
                    is_json = true;
                    json_doc_id = Some(id);
                }
                Err(err) => {
                    if expected_json {
                        json_note = Some(format!("响应声明为 JSON，但解析失败：{err}"));
                    }
                }
            }
        }
    }

    let mut history_id: Option<String> = None;
    // 历史实际快照：解析后的初始 URL、最终 URL、脱敏请求头与实际请求体文本（重发仍使用模板重新解析）
    let resolved_snapshot = HistoryResolved {
        url: built.url.clone(),
        final_url: raw.final_url.clone(),
        headers: http::masked_headers(&built.headers),
        body: captured_body.text.clone(),
        body_truncated: captured_body.truncated,
        body_size: captured_body.size,
        body_binary: captured_body.binary,
    };
    let resolved_json = serde_json::to_string(&resolved_snapshot).unwrap_or_default();
    if payload.save_history.unwrap_or(true) {
        let hid = Uuid::new_v4().to_string();
        let snapshot = HistoryRequest {
            method: payload.method.clone(),
            url: payload.url.clone(),
            headers: payload.headers.clone(),
            auth: payload.auth.clone(),
            body_type: payload.body_type.clone(),
            body: payload.body.clone(),
            body_raw_lang: payload.body_raw_lang.clone(),
            body_fields: payload.body_fields.clone(),
            body_file: payload.body_file.clone(),
            graphql_variables: payload.graphql_variables.clone(),
        };
        let request_json = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".into());
        let conn = lock_db(state)?;
        let project_id = payload.project_id.as_deref().filter(|s| !s.is_empty());
        let interface_id = payload.interface_id.as_deref().filter(|s| !s.is_empty());
        if db::insert_history(
            &conn,
            &db::NewHistory {
                id: &hid,
                project_id,
                interface_id,
                name: &payload.name,
                method: &payload.method,
                url: &payload.url,
                request_json: &request_json,
                resolved_request_json: &resolved_json,
                status: Some(raw.status as i64),
                ttfb_ms: raw.ttfb_ms,
                total_ms: raw.total_ms,
                size_bytes: size as i64,
                error: None,
                created_at: now,
            },
        )
        .is_ok()
        {
            history_id = Some(hid);
            // 按扩展设置裁剪历史记录条数
            let limit = crate::netclient::load_ext_settings(&conn).map(|s| s.history_limit).unwrap_or(2000);
            if limit > 0 {
                let _ = conn.execute(
                    "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY created_at DESC, rowid DESC LIMIT ?1)",
                    rusqlite::params![limit],
                );
            }
        }
    }

    Ok(ResponsePayload {
        request_id: request_id.to_string(),
        status: raw.status,
        status_text: raw.status_text,
        version: raw.version,
        headers: raw.headers,
        content_type: raw.content_type,
        ttfb_ms: raw.ttfb_ms,
        total_ms: raw.total_ms,
        size_bytes: size,
        body_preview,
        truncated,
        body_ref,
        is_json,
        json_doc_id,
        json_note,
        is_text,
        received_at: now,
        history_id,
        final_url: raw.final_url,
        request_headers,
        unresolved: built.unresolved,
        request_url: built.url,
        request_body: captured_body.text,
        request_body_truncated: captured_body.truncated,
        request_body_size: captured_body.size,
        request_body_binary: captured_body.binary,
        cookies_saved,
        request_size_bytes,
        body_b64,
        response_cookies,
        console_logs,
        timing,
    })
}

// ===================== JSON engine commands =====================

#[tauri::command]
pub fn json_root(state: State<'_, AppState>, doc_id: String) -> PulseResult<Vec<JsonNode>> {
    let mut store = lock_docs(&state)?;
    let doc = store.get_or_parse(&doc_id)?;
    Ok(doc.children_of(0))
}

#[tauri::command]
pub fn json_children(state: State<'_, AppState>, doc_id: String, parent_id: u32) -> PulseResult<Vec<JsonNode>> {
    let mut store = lock_docs(&state)?;
    let doc = store.get_or_parse(&doc_id)?;
    Ok(doc.children_of(parent_id))
}

#[tauri::command]
pub fn format_json(text: String, indent: Option<u32>) -> PulseResult<String> {
    json_engine::format_json(&text, indent.unwrap_or(2) as usize)
}

#[tauri::command]
pub fn read_blob(
    state: State<'_, AppState>,
    body_ref: String,
    offset: usize,
    limit: Option<usize>,
) -> PulseResult<BlobChunk> {
    if body_ref.is_empty() || !body_ref.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(PulseError::BadInput("非法的响应体引用".into()));
    }
    let path = state.blob_dir.join(format!("{body_ref}.bin"));
    let mut file = fs::File::open(&path).map_err(|_| PulseError::NotFound("响应体文件不存在（可能已被清理）".into()))?;
    let total = file.metadata()?.len() as usize;
    let offset = offset.min(total);
    let limit = limit.unwrap_or(512 * 1024).clamp(1, 2 * 1024 * 1024);
    let mut buf = vec![0u8; (total - offset).min(limit)];
    if !buf.is_empty() {
        file.seek(SeekFrom::Start(offset as u64))?;
        file.read_exact(&mut buf)?;
    }
    let mut consumed = buf.len();
    let data = match std::str::from_utf8(&buf) {
        Ok(text) => text.to_string(),
        Err(err) => {
            let valid = err.valid_up_to();
            // A multi-byte UTF-8 sequence may be split at the chunk boundary: serve only the valid
            // prefix so the next read starts at the first byte of the incomplete sequence.
            if err.error_len().is_none() && valid > 0 && offset + buf.len() < total {
                consumed = valid;
                String::from_utf8_lossy(&buf[..valid]).into_owned()
            } else {
                String::from_utf8_lossy(&buf).into_owned()
            }
        }
    };
    let next_offset = offset + consumed;
    Ok(BlobChunk {
        data,
        next_offset,
        eof: next_offset >= total,
        total,
    })
}

fn validate_body_ref(body_ref: &str) -> PulseResult<()> {
    if body_ref.is_empty()
        || !body_ref
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(PulseError::BadInput("非法的响应体引用".into()));
    }
    Ok(())
}

/// 把响应体保存到用户选择的文件：优先 blob 引用，其次是 base64，最后是纯文本。
#[tauri::command]
pub fn save_response_body(
    state: State<'_, AppState>,
    path: String,
    body_ref: Option<String>,
    body_text: Option<String>,
    body_b64: Option<String>,
) -> PulseResult<String> {
    if let Some(body_ref) = body_ref.filter(|s| !s.is_empty()) {
        validate_body_ref(&body_ref)?;
        let src = state.blob_dir.join(format!("{body_ref}.bin"));
        let bytes = fs::read(&src)
            .map_err(|_| PulseError::NotFound("响应体文件不存在（可能已被清理）".into()))?;
        fs::write(&path, bytes)?;
        return Ok(path);
    }
    if let Some(body_b64) = body_b64 {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(body_b64.as_bytes())
            .map_err(|_| PulseError::BadInput("响应体 Base64 数据无效".into()))?;
        fs::write(&path, bytes)?;
        return Ok(path);
    }
    if let Some(body_text) = body_text {
        fs::write(&path, body_text.as_bytes())?;
        return Ok(path);
    }
    Err(PulseError::BadInput("没有可保存的响应体".into()))
}

/// 读取完整的 blob 响应体并返回标准 base64（默认上限 16 MB）。
#[tauri::command]
pub fn blob_base64(
    state: State<'_, AppState>,
    body_ref: String,
    max_bytes: Option<usize>,
) -> PulseResult<String> {
    validate_body_ref(&body_ref)?;
    let path = state.blob_dir.join(format!("{body_ref}.bin"));
    let meta = fs::metadata(&path)
        .map_err(|_| PulseError::NotFound("响应体文件不存在（可能已被清理）".into()))?;
    let limit = max_bytes.unwrap_or(16 * 1024 * 1024);
    if meta.len() > limit as u64 {
        return Err(PulseError::BadInput("响应体过大，无法预览，请保存到文件查看".into()));
    }
    let bytes = fs::read(&path)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// 在当前 JSON 文档缓存中搜索键/标量值。
#[tauri::command]
pub fn search_json_doc(
    state: State<'_, AppState>,
    doc_id: String,
    keyword: String,
) -> PulseResult<Vec<JsonSearchHit>> {
    let mut store = lock_docs(&state)?;
    let doc = store.get_or_parse(&doc_id)?;
    Ok(json_engine::search_doc(&doc, &keyword, 200))
}

// ===================== history =====================

#[tauri::command]
pub fn list_history(state: State<'_, AppState>, project_id: Option<String>, limit: Option<u32>) -> PulseResult<Vec<HistoryItem>> {
    let conn = lock_db(&state)?;
    let pid = project_id.as_deref().filter(|s| !s.is_empty());
    db::list_history(&conn, pid, limit.unwrap_or(200))
}

#[tauri::command]
pub fn delete_history_item(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    db::delete_history_item(&conn, &id)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>, project_id: Option<String>) -> PulseResult<usize> {
    let conn = lock_db(&state)?;
    let pid = project_id.as_deref().filter(|s| !s.is_empty());
    db::clear_history(&conn, pid)
}

// ===================== collection runner =====================

async fn run_collection_item(
    state: &AppState,
    req: &RequestPayload,
    display_name: &str,
    vars: &HashMap<String, String>,
) -> RunItemResult {
    let mut item = RunItemResult {
        interface_id: req.interface_id.clone().unwrap_or_default(),
        name: display_name.to_string(),
        method: req.method.clone(),
        url: req.url.clone(),
        status: None,
        ttfb_ms: 0.0,
        total_ms: 0.0,
        size_bytes: 0,
        ok: false,
        error: None,
    };
    let settings = match lock_db(state) {
        Ok(conn) => db::get_settings(&conn).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    };
    let resolved = http::resolve_request_options(&settings, req);
    let ext_settings = match lock_db(state) {
        Ok(conn) => crate::netclient::load_ext_settings(&conn).unwrap_or_default(),
        Err(_) => crate::netclient::ExtSettings::default(),
    };
    let client = match state.client_for_settings(&ext_settings, resolved.follow_redirects, resolved.ssl_verify) {
        Ok(c) => c,
        Err(err) => {
            item.error = Some(err.to_string());
            return item;
        }
    };
    // oauth2：先取 access token（与单请求共享同一内存缓存），再以 bearer 方式发送
    let mut oauth_req: Option<RequestPayload> = None;
    if req.auth.kind == "oauth2" {
        let env_id = req.env_id.as_deref().filter(|s| !s.is_empty());
        match crate::auth::oauth2_access_token(&client, &state.oauth_tokens, &req.auth, vars, env_id).await {
            Ok(outcome) => {
                if req.auth.write_back_env {
                    write_back_env_var(state, env_id, &req.auth.env_var_name, &outcome.access_token);
                }
                let mut resolved_auth = req.clone();
                resolved_auth.auth.kind = "bearer".into();
                resolved_auth.auth.token = outcome.access_token;
                oauth_req = Some(resolved_auth);
            }
            Err(err) => {
                item.error = Some(err.to_string());
                return item;
            }
        }
    }
    let mut effective = oauth_req.as_ref().unwrap_or(req).clone();
    effective.timeout_ms = Some(resolved.timeout_ms);
    effective.follow_redirects = Some(resolved.follow_redirects);
    effective.ssl_verify = Some(resolved.ssl_verify);
    http::apply_json_comment_compat(&mut effective, settings.json_comments);
    match http::build_request(&effective, vars) {
        Ok(mut built) => {
            item.url = built.url.clone();
            let project_id = req.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
            if let Some(pid) = project_id {
                inject_project_cookies(state, pid, &mut built);
            }
            match http::execute(&client, &built).await {
                Ok(raw) => {
                    item.status = Some(raw.status);
                    item.ttfb_ms = raw.ttfb_ms;
                    item.total_ms = raw.total_ms;
                    item.size_bytes = raw.bytes.len();
                    item.ok = raw.status < 400;
                    // 响应到达后再同步落库（不跨 await 持锁），错误吞掉不影响结果
                    if let Some(pid) = project_id {
                        let _ = save_response_cookies(state, pid, &raw, &built.url);
                    }
                }
                Err(err) => item.error = Some(err.to_string()),
            }
        }
        Err(err) => item.error = Some(err.to_string()),
    }
    item
}

#[tauri::command]
pub async fn run_collection(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: RunCollectionPayload,
) -> PulseResult<Vec<RunItemResult>> {
    let specs: Vec<ApiSpec> = {
        let conn = lock_db(&state)?;
        let all = db::list_interfaces(&conn, &payload.project_id)?;
        if payload.interface_ids.is_empty() {
            all
        } else {
            all.into_iter().filter(|s| payload.interface_ids.contains(&s.id)).collect()
        }
    };

    let total = specs.len();
    let sem = Arc::new(Semaphore::new(4));
    let done = Arc::new(AtomicUsize::new(0));
    let mut set = tokio::task::JoinSet::new();
    let env_id = payload.env_id.clone().filter(|s| !s.is_empty());

    for (index, spec) in specs.into_iter().enumerate() {
        let sem = sem.clone();
        let folder_id = spec.folder_id.clone();
        let app = app.clone();
        let done = done.clone();
        let project_id = payload.project_id.clone();
        let env_id = env_id.clone();
        set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let mut req = RequestPayload {
                request_id: Uuid::new_v4().to_string(),
                project_id: Some(project_id.clone()),
                interface_id: Some(spec.id.clone()),
                name: spec.name.clone(),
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
                env_id,
                timeout_ms: spec.req_timeout_ms.map(|v| v as u64),
                follow_redirects: spec.req_follow_redirects,
                ssl_verify: spec.req_ssl_verify,
                save_history: Some(false),
                temp_vars: Vec::new(),
            };
            let app_state = app.state::<AppState>();
            let vars = match lock_db(app_state.inner()) {
                Ok(conn) => {
                    let _ = crate::vars::apply_common_params(&conn, &project_id, &mut req);
                    let mut vars = crate::vars::resolve_for_request(
                        &conn,
                        Some(&project_id),
                        req.env_id.as_deref(),
                        folder_id.as_deref(),
                        &[],
                    )
                    .unwrap_or_default();
                    crate::vars::apply_channel_base_url_for_url(&conn, Some(&project_id), req.env_id.as_deref(), &req.url, &mut vars);
                    vars
                }
                Err(_) => HashMap::new(),
            };
            let item = run_collection_item(app_state.inner(), &req, &spec.name, &vars).await;
            let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = app.emit(
                "pulse://run-progress",
                RunProgress { done: finished, total, item: item.clone() },
            );
            (index, item)
        });
    }

    let mut results: Vec<(usize, RunItemResult)> = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(pair) = joined {
            results.push(pair);
        }
    }
    results.sort_by_key(|(index, _)| *index);
    Ok(results.into_iter().map(|(_, item)| item).collect())
}

// ===================== .pulse export / import =====================

#[tauri::command]
pub fn export_pulse(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    password: Option<String>,
    include_secrets: Option<bool>,
) -> PulseResult<String> {
    let path = if path.to_ascii_lowercase().ends_with(".pulse") { path } else { format!("{path}.pulse") };
    let pkg = {
        let conn = lock_db(&state)?;
        // v3: 目录树 + 接口 + 环境 + 完整项目资产（变量/模型/用例/脚本/Mock/数据集/场景/定时/公共脚本）
        package::build_package(&conn, &project_id, now_ms())?
    };
    // 默认不导出敏感值（Token / 密码 / 标记为敏感的变量值）；需要完整迁移时由界面显式勾选
    let text = if include_secrets.unwrap_or(false) {
        serde_json::to_string_pretty(&pkg).map_err(|e| PulseError::Other(e.to_string()))?
    } else {
        let mut value = serde_json::to_value(&pkg).map_err(|e| PulseError::Other(e.to_string()))?;
        crate::secret::scrub_secrets(&mut value);
        serde_json::to_string_pretty(&value).map_err(|e| PulseError::Other(e.to_string()))?
    };
    let pwd = password.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let payload = match pwd {
        Some(p) => crate::secret::encrypt_text(&text, p)?,
        None => text,
    };
    fs::write(&path, payload)?;
    Ok(path)
}

#[tauri::command]
pub fn import_pulse(state: State<'_, AppState>, path: String, password: Option<String>) -> PulseResult<Project> {
    let raw = fs::read_to_string(&path)?;
    let text = if crate::secret::is_encrypted(&raw) {
        crate::secret::decrypt_text(&raw, password.as_deref())?
    } else {
        raw
    };
    let pkg: PulsePackage =
        serde_json::from_str(&text).map_err(|e| PulseError::BadInput(format!("不是有效的 .pulse 文件：{e}")))?;
    let result = {
        let conn = lock_db(&state)?;
        package::apply_package(&conn, &pkg, now_ms())
    };
    if result.is_ok() {
        state.invalidate_search();
    }
    result
}
