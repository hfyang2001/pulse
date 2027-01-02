//! Phase C: 四级变量（临时 > 目录 > 环境 > 全局）、嵌套引用解析、内置动态变量与项目公共参数。
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::{KV, RequestPayload};

static VAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());

/// 变量值中 `{{name}}` 的最大嵌套展开深度。
const MAX_VAR_DEPTH: usize = 10;
/// 变量名最大长度（字符数）。
const MAX_VAR_KEY_LEN: usize = 120;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Variable {
    pub id: String,
    pub project_id: String,
    /// "global" | "folder"
    pub scope: String,
    /// global 时为 project_id，folder 时为 folder_id
    pub owner_id: String,
    pub key: String,
    pub value: String,
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 敏感变量：界面默认掩码显示，导出时可剔除
    #[serde(default)]
    pub secret: bool,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for Variable {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            scope: "global".into(),
            owner_id: String::new(),
            key: String::new(),
            value: String::new(),
            description: String::new(),
            enabled: true,
            secret: false,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectCommon {
    pub project_id: String,
    /// 公共查询参数
    pub params: Vec<KV>,
    /// 公共请求头
    pub headers: Vec<KV>,
    /// 公共 Cookie（key=名称 value=值）
    pub cookies: Vec<KV>,
    pub updated_at: i64,
}

const VAR_SELECT: &str =
    "SELECT id, project_id, scope, owner_id, key, value, description, enabled, sort_order, created_at, updated_at, secret FROM variables ";

fn row_to_variable(row: &Row<'_>) -> rusqlite::Result<Variable> {
    Ok(Variable {
        id: row.get(0)?,
        project_id: row.get(1)?,
        scope: row.get(2)?,
        owner_id: row.get(3)?,
        key: row.get(4)?,
        value: row.get(5)?,
        description: row.get(6)?,
        enabled: row.get::<_, i64>(7)? != 0,
        sort_order: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
        secret: row.get::<_, i64>(11)? != 0,
    })
}

fn get_variable(conn: &Connection, id: &str) -> PulseResult<Option<Variable>> {
    let sql = format!("{VAR_SELECT} WHERE id = ?1");
    Ok(conn.query_row(&sql, params![id], row_to_variable).optional()?)
}

fn validate_key(key: &str) -> PulseResult<String> {
    let key = key.trim();
    if key.is_empty() {
        return Err(PulseError::BadInput("变量名不能为空".into()));
    }
    if key.chars().count() > MAX_VAR_KEY_LEN {
        return Err(PulseError::BadInput(format!("变量名长度不能超过 {MAX_VAR_KEY_LEN} 个字符")));
    }
    Ok(key.to_string())
}

fn normalize_scope(scope: &str) -> PulseResult<String> {
    match scope.trim().to_ascii_lowercase().as_str() {
        "global" => Ok("global".into()),
        "folder" => Ok("folder".into()),
        other => Err(PulseError::BadInput(format!("不支持的变量作用域：{other}（仅支持 global / folder）"))),
    }
}

/// 列出项目下全部变量（全局 + 所有目录），按 scope、sort_order、created_at 排序。
pub fn list_variables(conn: &Connection, project_id: &str) -> PulseResult<Vec<Variable>> {
    let sql = format!(
        "{VAR_SELECT} WHERE project_id = ?1 ORDER BY scope ASC, sort_order ASC, created_at ASC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_variable)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// 新建或更新一个变量。同 (scope, owner_id, key) 不允许重复（自身更新除外）。
pub fn save_variable(conn: &Connection, variable: Variable, now: i64) -> PulseResult<Variable> {
    let project_id = variable.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    let scope = normalize_scope(&variable.scope)?;
    let key = validate_key(&variable.key)?;

    let owner_id = if scope == "global" {
        // 全局变量的归属者必须是项目本身
        project_id.clone()
    } else {
        let owner = variable.owner_id.trim().to_string();
        if owner.is_empty() {
            return Err(PulseError::BadInput("目录变量必须指定所属目录".into()));
        }
        let folder = db::get_folder(conn, &owner)
            .map_err(|_| PulseError::BadInput("目录不存在".into()))?;
        if folder.project_id != project_id {
            return Err(PulseError::BadInput("目录不属于当前项目".into()));
        }
        owner
    };

    let mut id = variable.id.trim().to_string();
    if id.is_empty() {
        id = Uuid::new_v4().to_string();
    }

    // 同作用域重名校验（排除自身）
    let dup: Option<String> = conn
        .query_row(
            "SELECT id FROM variables WHERE project_id = ?1 AND scope = ?2 AND owner_id = ?3 AND key = ?4 AND id <> ?5 LIMIT 1",
            params![project_id, scope, owner_id, key, id],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Err(PulseError::BadInput("同一作用域下变量名已存在".into()));
    }

    let existing: Option<(i64, i64)> = conn
        .query_row(
            "SELECT sort_order, created_at FROM variables WHERE id = ?1",
            params![id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?;

    let (sort_order, created_at) = match existing {
        Some((old_order, old_created)) => (old_order, old_created),
        None => {
            let next_order: i64 = conn.query_row(
                "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM variables WHERE project_id = ?1 AND scope = ?2 AND owner_id = ?3",
                params![project_id, scope, owner_id],
                |r| r.get(0),
            )?;
            let order = if variable.sort_order != 0 { variable.sort_order } else { next_order };
            (order, now)
        }
    };

    conn.execute(
        "INSERT INTO variables (id, project_id, scope, owner_id, key, value, description, enabled, secret, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           scope = excluded.scope,
           owner_id = excluded.owner_id,
           key = excluded.key,
           value = excluded.value,
           description = excluded.description,
           enabled = excluded.enabled,
           secret = excluded.secret,
           sort_order = excluded.sort_order,
           updated_at = excluded.updated_at",
        params![
            id,
            project_id,
            scope,
            owner_id,
            key,
            variable.value,
            variable.description,
            if variable.enabled { 1 } else { 0 },
            if variable.secret { 1 } else { 0 },
            sort_order,
            created_at,
            now
        ],
    )?;

    get_variable(conn, &id)?.ok_or_else(|| PulseError::Other("变量保存后读取失败".into()))
}

pub fn delete_variable(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM variables WHERE id = ?1", params![id])?;
    Ok(())
}

fn parse_kv_json(raw: &str) -> Vec<KV> {
    serde_json::from_str::<Vec<KV>>(raw).unwrap_or_default()
}

/// 读取项目公共参数；无记录时返回空默认值。
pub fn get_project_common(conn: &Connection, project_id: &str) -> PulseResult<ProjectCommon> {
    let pid = project_id.trim();
    let row: Option<(String, String, String, i64)> = conn
        .query_row(
            "SELECT params, headers, cookies, updated_at FROM project_common_params WHERE project_id = ?1",
            params![pid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    Ok(match row {
        Some((p, h, c, updated_at)) => ProjectCommon {
            project_id: pid.to_string(),
            params: parse_kv_json(&p),
            headers: parse_kv_json(&h),
            cookies: parse_kv_json(&c),
            updated_at,
        },
        None => ProjectCommon { project_id: pid.to_string(), ..Default::default() },
    })
}

fn clean_kv_list(list: Vec<KV>) -> Vec<KV> {
    list.into_iter()
        .filter_map(|mut kv| {
            let key = kv.key.trim().to_string();
            if key.is_empty() {
                return None;
            }
            kv.key = key;
            Some(kv)
        })
        .collect()
}

/// 保存项目公共参数：清理空 key、trim key 后整体覆盖三列 JSON。
pub fn save_project_common(conn: &Connection, common: ProjectCommon, now: i64) -> PulseResult<ProjectCommon> {
    let project_id = common.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, &project_id)?;

    let cleaned = ProjectCommon {
        project_id: project_id.clone(),
        params: clean_kv_list(common.params),
        headers: clean_kv_list(common.headers),
        cookies: clean_kv_list(common.cookies),
        updated_at: now,
    };
    let params_json = serde_json::to_string(&cleaned.params).unwrap_or_else(|_| "[]".into());
    let headers_json = serde_json::to_string(&cleaned.headers).unwrap_or_else(|_| "[]".into());
    let cookies_json = serde_json::to_string(&cleaned.cookies).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO project_common_params (project_id, params, headers, cookies, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(project_id) DO UPDATE SET
           params = excluded.params,
           headers = excluded.headers,
           cookies = excluded.cookies,
           updated_at = excluded.updated_at",
        params![project_id, params_json, headers_json, cookies_json, now],
    )?;
    Ok(cleaned)
}

// ---------- 变量解析 ----------

fn load_scoped_vars(
    conn: &Connection,
    scope: &str,
    owner_id: &str,
    project_id: Option<&str>,
    map: &mut HashMap<String, String>,
) -> PulseResult<()> {
    let (sql, args): (String, Vec<String>) = match project_id {
        Some(pid) => (
            "SELECT key, value FROM variables WHERE scope = ?1 AND owner_id = ?2 AND project_id = ?3 AND enabled = 1 ORDER BY sort_order ASC, created_at ASC, id ASC".into(),
            vec![scope.to_string(), owner_id.to_string(), pid.to_string()],
        ),
        None => (
            "SELECT key, value FROM variables WHERE scope = ?1 AND owner_id = ?2 AND enabled = 1 ORDER BY sort_order ASC, created_at ASC, id ASC".into(),
            vec![scope.to_string(), owner_id.to_string()],
        ),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (key, value) = row?;
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        map.insert(key.to_string(), value);
    }
    Ok(())
}

/// 沿 parent_id 从当前目录向上走到根，返回 [最近目录, ..., 最远祖先]。
fn folder_chain(conn: &Connection, folder_id: &str, project_id: Option<&str>) -> Vec<String> {
    let mut chain = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut current = Some(folder_id.trim().to_string()).filter(|s| !s.is_empty());
    while let Some(fid) = current {
        if !seen.insert(fid.clone()) || chain.len() > 256 {
            break;
        }
        let Ok(folder) = db::get_folder(conn, &fid) else { break };
        if let Some(pid) = project_id {
            if folder.project_id != pid {
                break;
            }
        }
        chain.push(folder.id.clone());
        current = folder.parent_id.filter(|s| !s.is_empty());
    }
    chain
}

/// 解析当前请求可用变量表：临时 > 目录（就近优先）> 环境 > 全局，并对变量值内的 {{other}} 做嵌套展开（最大深度 10）。
pub fn resolve_for_request(
    conn: &Connection,
    project_id: Option<&str>,
    env_id: Option<&str>,
    folder_id: Option<&str>,
    temp_vars: &[KV],
) -> PulseResult<HashMap<String, String>> {
    let mut map: HashMap<String, String> = HashMap::new();
    let pid = project_id.map(str::trim).filter(|s| !s.is_empty());

    // 1) 全局变量
    if let Some(pid) = pid {
        let mut stmt = conn.prepare(
            "SELECT key, value FROM variables WHERE project_id = ?1 AND scope = 'global' AND enabled = 1 ORDER BY sort_order ASC, created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![pid], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            let key = key.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), value);
            }
        }
    }

    // 2) 环境变量（覆盖全局）
    if let Some(eid) = env_id.map(str::trim).filter(|s| !s.is_empty()) {
        for (k, v) in db::env_vars(conn, eid) {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), v);
            }
        }
    }

    // 2b) 环境叠加层（按 overlay_ids 顺序后者覆盖前者）与通道路由映射
    if let Some(pid) = pid {
        let stack = load_env_stack(conn, pid);
        for oid in &stack.overlay_ids {
            let oid_t = oid.trim();
            if oid_t.is_empty() || Some(oid_t) == env_id {
                continue;
            }
            for (k, v) in db::env_vars(conn, oid_t) {
                let key = k.trim();
                if !key.is_empty() {
                    map.insert(key.to_string(), v);
                }
            }
        }
        if host_compose_preset(&stack) {
            let pre = expand_variables(&map).unwrap_or_else(|_| map.clone());
            let hv = pre.get(host_key_of(&stack)).cloned().unwrap_or_default();
            let base = pre.get("baseUrl").cloned().unwrap_or_default();
            let gw = pre.get("gatewayUrl").cloned().unwrap_or_default();
            let dir = pre.get("directUrl").cloned().unwrap_or_default();
            let sc = pre.get("sidecarUrl").cloned().unwrap_or_default();
            if let Some(u) = compose_channel_base_url(&stack, &hv, &base, "", &gw, &dir, &sc) {
                map.insert("baseUrl".into(), u);
            }
        } else {
            for (key, expr, _) in route_entries_for(&stack) {
                map.insert(key, expr);
            }
        }
    }

    // 3) 目录变量（最远祖先先应用，最近目录最后应用 → 就近覆盖）
    if let Some(fid) = folder_id.map(str::trim).filter(|s| !s.is_empty()) {
        let chain = folder_chain(conn, fid, pid);
        for folder in chain.iter().rev() {
            load_scoped_vars(conn, "folder", folder, pid, &mut map)?;
        }
    }

    // 4) 临时变量（最高优先级）
    for kv in temp_vars {
        if !kv.enabled {
            continue;
        }
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        map.insert(key.to_string(), kv.value.clone());
    }

    expand_variables(&map)
}

// ===================== 环境叠加与通道路由（EnvStack） =====================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomRoute {
    pub id: String,
    pub label: String,
    pub var_key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ServicePortRule {
    /// 匹配关键词：支持逗号/顿号/空格分隔多个关键词（命中任意一个即可），如 "order, 订单"
    pub match_text: String,
    /// 该业务服务的直连端口（如 8912、8918）
    pub port: String,
    /// 服务显示名（可选，如 订单A、库存B）
    pub label: String,
    /// 可选限定 IP（填了则只有当前环境 IP 或请求 URL 包含该关键字时才生效，实现「关键词 + IP」多条件匹配）
    pub ip_filter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EnvStack {
    /// 叠加变量层 id 列表（按顺序后者覆盖前者，例如 ["SIT-07 节点层", "联调临时层"]）
    pub overlay_ids: Vec<String>,
    /// 路由通道："": 跟随环境默认 | "gateway" | "direct" | "sidecar" | 自定义 route.id
    pub route_id: String,
    #[serde(default)]
    pub custom_routes: Vec<CustomRoute>,
    /// 开启「IP 跟环境走、端口跟通道/服务走」组合模式：环境只维护 IP（host 变量或原 baseUrl 的主机部分），切通道自动按端口拼地址
    #[serde(default)]
    pub host_compose: bool,
    /// 环境主机变量名（默认 "host"；环境未写该变量时自动取 baseUrl 里的 IP/域名）
    #[serde(default)]
    pub host_var_key: String,
    /// 网关端口（如 "8912"；为空时网关沿用原 gatewayUrl）
    #[serde(default)]
    pub gateway_port: String,
    /// 直连兜底端口（如 "8912"，未命中任何服务端口规则时使用）
    #[serde(default)]
    pub default_direct_port: String,
    /// 业务服务直连端口规则表（订单A → 8912、库存B → 8918 等）
    #[serde(default)]
    pub service_ports: Vec<ServicePortRule>,
    /// 边车地址（支持 host:port、http://... 或含 {{host}} 的模板，如 127.0.0.1:15001 / {{host}}:15001）
    #[serde(default)]
    pub sidecar_addr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVarPreviewRow {
    pub key: String,
    pub value: String,
    pub source: String,
    pub label: String,
}

fn env_stack_key(project_id: &str) -> String {
    format!("env_stack:{}", project_id.trim())
}

pub fn load_env_stack(conn: &Connection, project_id: &str) -> EnvStack {
    if project_id.trim().is_empty() {
        return EnvStack::default();
    }
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![env_stack_key(project_id)], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    match raw.and_then(|s| serde_json::from_str::<EnvStack>(&s).ok()) {
        Some(mut stack) => {
            let mut seen = HashSet::new();
            stack.overlay_ids.retain(|id| {
                let idt = id.trim();
                if idt.is_empty() || !seen.insert(idt.to_string()) {
                    return false;
                }
                matches!(db::get_environment(conn, idt), Ok(e) if e.project_id == project_id)
            });
            stack
        }
        None => EnvStack::default(),
    }
}

pub fn save_env_stack(conn: &Connection, project_id: &str, mut stack: EnvStack) -> PulseResult<EnvStack> {
    if project_id.trim().is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, project_id)?;
    stack.overlay_ids = stack.overlay_ids.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut seen = HashSet::new();
    stack.overlay_ids.retain(|id| {
        if !seen.insert(id.clone()) {
            return false;
        }
        matches!(db::get_environment(conn, id), Ok(e) if e.project_id == project_id)
    });
    stack.custom_routes.retain(|r| !r.value.trim().is_empty());
    for r in stack.custom_routes.iter_mut() {
        if r.id.trim().is_empty() {
            r.id = Uuid::new_v4().to_string();
        }
        if r.var_key.trim().is_empty() {
            r.var_key = "baseUrl".into();
        }
        if r.label.trim().is_empty() {
            r.label = r.var_key.trim().to_string();
        }
    }
    stack.host_var_key = stack.host_var_key.trim().to_string();
    stack.gateway_port = stack.gateway_port.trim().to_string();
    stack.default_direct_port = stack.default_direct_port.trim().to_string();
    stack.sidecar_addr = stack.sidecar_addr.trim().trim_end_matches('/').to_string();
    // 不过滤空端口草稿行（用户在规则表新加一行后逐列填写），匹配时 rule_score 会自动跳过 port 为空的行
    for r in stack.service_ports.iter_mut() {
        r.match_text = r.match_text.trim().to_string();
        r.port = r.port.trim().to_string();
        r.label = r.label.trim().to_string();
        r.ip_filter = r.ip_filter.trim().to_string();
    }
    stack.route_id = stack.route_id.trim().to_string();
    if !matches!(stack.route_id.as_str(), "" | "gateway" | "direct" | "sidecar")
        && !stack.custom_routes.iter().any(|r| r.id == stack.route_id)
    {
        stack.route_id = String::new();
    }
    let json = serde_json::to_string(&stack).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![env_stack_key(project_id), json],
    )?;
    Ok(stack)
}

/// 从 host 变量值或 baseUrl 文本提取干净的 IP/域名与协议（scheme 默认取 baseUrl 协议，缺省 http）。
fn extract_host_and_scheme(host_val: &str, base_url: &str) -> Option<(String, String)> {
    let h = host_val.trim();
    if !h.is_empty() {
        if h.contains("://") {
            if let Ok(u) = url::Url::parse(h) {
                if let Some(hs) = u.host_str() {
                    return Some((hs.to_string(), u.scheme().to_string()));
                }
            }
        }
        let without_scheme = h.split("://").last().unwrap_or(h);
        let authority = without_scheme.split('/').next().unwrap_or("").trim();
        let hs = if authority.starts_with('[') {
            authority.split(']').next().unwrap_or(authority).trim_start_matches('[').to_string()
        } else {
            authority.split(':').next().unwrap_or("").trim().to_string()
        };
        if !hs.is_empty() {
            let scheme = base_url.trim().split("://").next().filter(|s| *s == "http" || *s == "https").unwrap_or("http");
            return Some((hs, scheme.to_string()));
        }
    }
    let b = base_url.trim();
    if b.is_empty() {
        return None;
    }
    let with_scheme = if b.contains("://") { b.to_string() } else { format!("http://{b}") };
    if let Ok(u) = url::Url::parse(&with_scheme) {
        if let Some(hs) = u.host_str() {
            return Some((hs.to_string(), u.scheme().to_string()));
        }
    }
    None
}

fn with_scheme(addr: &str, scheme: &str) -> String {
    let a = addr.trim().trim_end_matches('/');
    if a.contains("://") {
        a.to_string()
    } else {
        format!("{scheme}://{a}")
    }
}

/// 提取接口完整 URL 中的显式端口（如 http://10.1.1.2:8918/x → "8918"；默认 80/443 与相对路径返回 None）。
fn explicit_port_of(raw_url: &str) -> Option<String> {
    let s = raw_url.trim();
    if !s.contains("://") || s.contains("{{") {
        return None;
    }
    let u = url::Url::parse(s).ok()?;
    u.port().map(|p| p.to_string())
}

/// 单条规则打分（0 = 不匹配）。规则：限定 IP 时必须满足 IP；多个关键词命中任一即算关键词命中；
/// 优先级：关键词(+IP)命中且 URL 端口一致 > 关键词(+IP)命中 > URL 原端口命中（可叠加限定 IP 过滤）。
fn rule_score(r: &ServicePortRule, host: &str, raw_url: &str, search_text_lower: &str, url_port: Option<&str>) -> Option<(u32, usize)> {
    let port = r.port.trim();
    if port.is_empty() {
        return None;
    }
    let ip_filter = r.ip_filter.trim();
    let url_lower = raw_url.to_lowercase();
    let host_lower = host.to_lowercase();
    let ip_ok = ip_filter.is_empty()
        || host_lower.contains(&ip_filter.to_lowercase())
        || url_lower.contains(&ip_filter.to_lowercase());
    let port_eq = url_port.map(|p| p == port).unwrap_or(false);

    fn split_kws(s: &str) -> Vec<&str> {
        s.split(|c: char| c == ',' || c == '，' || c == '、' || c == ';' || c == '；' || c.is_whitespace())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    }
    let keywords = split_kws(&r.match_text);
    let label_keywords = split_kws(&r.label);

    let mut best_kw_len = 0usize;
    let mut kw_hit = false;
    for k in &keywords {
        if search_text_lower.contains(&k.to_lowercase()) {
            kw_hit = true;
            best_kw_len = best_kw_len.max(k.chars().count());
        }
    }

    if !ip_filter.is_empty() && !ip_ok {
        return None;
    }

    if kw_hit {
        let mut score = 20_000 + best_kw_len as u32;
        if !ip_filter.is_empty() {
            // 同时限定 IP 的规则条件更精确，优先于普通关键词规则
            score += 5_000;
        }
        if port_eq {
            score += 2_000;
        }
        return Some((score, best_kw_len));
    }

    // 显式关键词未命中时，服务名称（label，如 dlp / sfp / base-service）本身也作为兜底关键词参与匹配
    let mut best_lbl_len = 0usize;
    let mut lbl_hit = false;
    for k in &label_keywords {
        if search_text_lower.contains(&k.to_lowercase()) {
            lbl_hit = true;
            best_lbl_len = best_lbl_len.max(k.chars().count());
        }
    }
    if lbl_hit {
        let mut score = 15_000 + best_lbl_len as u32;
        if !ip_filter.is_empty() {
            score += 5_000;
        }
        if port_eq {
            score += 2_000;
        }
        return Some((score, best_lbl_len));
    }

    // 无关键词命中：看 URL 原有端口能否识别该服务（若填了限定 IP，上面已校验 ip_ok）
    if port_eq {
        let score = if !ip_filter.is_empty() { 11_000 } else { 10_000 } + port.len() as u32;
        return Some((score, 0));
    }
    None
}

pub fn pick_service_rule<'a>(
    stack: &'a EnvStack,
    host: &str,
    raw_url: &str,
    search_text_lower: &str,
) -> Option<(&'a ServicePortRule, u32)> {
    let url_port = explicit_port_of(raw_url);
    let mut best: Option<(&ServicePortRule, u32)> = None;
    for r in &stack.service_ports {
        if let Some((score, _)) = rule_score(r, host, raw_url, search_text_lower, url_port.as_deref()) {
            // 同分时后添加的规则优先（方便在表尾新增一条规则覆盖前面的宽泛规则）
            if best.as_ref().map(|(_, bs)| score >= *bs).unwrap_or(true) {
                best = Some((r, score));
            }
        }
    }
    best
}

/// 纯计算：按组合模式规则为某请求计算通道 baseUrl。raw_url 用于直连服务端口规则匹配（无需展开变量，匹配路径关键字即可）。
pub fn compose_channel_base_url(
    stack: &EnvStack,
    host_val: &str,
    base_url_orig: &str,
    raw_url: &str,
    gw_orig: &str,
    direct_orig: &str,
    sidecar_orig: &str,
) -> Option<String> {
    compose_channel_base_url_ctx(stack, host_val, base_url_orig, raw_url, "", gw_orig, direct_orig, sidecar_orig)
}

pub fn compose_channel_base_url_ctx(
    stack: &EnvStack,
    host_val: &str,
    base_url_orig: &str,
    raw_url: &str,
    extra_ctx: &str,
    gw_orig: &str,
    direct_orig: &str,
    sidecar_orig: &str,
) -> Option<String> {
    if !stack.host_compose {
        return None;
    }
    let (host, scheme) = extract_host_and_scheme(host_val, base_url_orig)?;
    match stack.route_id.trim() {
        "gateway" => {
            let gp = stack.gateway_port.trim();
            if !gp.is_empty() {
                Some(format!("{scheme}://{host}:{gp}"))
            } else if !gw_orig.trim().is_empty() {
                Some(gw_orig.trim().trim_end_matches('/').to_string())
            } else {
                Some(format!("{scheme}://{host}"))
            }
        }
        "direct" => {
            let search_text = format!("{raw_url} {extra_ctx}").to_lowercase();
            let (port, _) = pick_service_rule(stack, &host, raw_url, &search_text)
                .map(|(r, _)| (r.port.trim().to_string(), true))
                .unwrap_or_else(|| (stack.default_direct_port.trim().to_string(), false));
            if !port.is_empty() {
                Some(format!("{scheme}://{host}:{port}"))
            } else if !direct_orig.trim().is_empty() {
                Some(direct_orig.trim().trim_end_matches('/').to_string())
            } else {
                Some(format!("{scheme}://{host}"))
            }
        }
        "sidecar" => {
            let sa = stack
                .sidecar_addr
                .trim()
                .replace("{{host}}", &host)
                .replace("{{envHost}}", &host);
            if !sa.is_empty() {
                // 边车只填纯数字端口时自动使用当前环境 IP
                if sa.chars().all(|c| c.is_ascii_digit()) {
                    Some(format!("{scheme}://{host}:{sa}"))
                } else {
                    Some(with_scheme(&sa, &scheme))
                }
            } else if !sidecar_orig.trim().is_empty() {
                Some(sidecar_orig.trim().trim_end_matches('/').to_string())
            } else {
                Some(format!("{scheme}://{host}"))
            }
        }
        _ => None,
    }
}

fn host_compose_preset(stack: &EnvStack) -> bool {
    stack.host_compose && matches!(stack.route_id.trim(), "gateway" | "direct" | "sidecar")
}

fn host_key_of(stack: &EnvStack) -> &str {
    if stack.host_var_key.trim().is_empty() { "host" } else { stack.host_var_key.trim() }
}

/// 按指定请求的 URL 逐请求注入当前环境 IP + 服务/通道端口的专属 baseUrl（关闭组合模式或非预设通道时不做任何事）。
/// 生成接口参与关键词匹配的上下文（接口名 + 祖先目录名，空格拼接）。
pub fn interface_match_ctx(conn: &Connection, interface_id: Option<&str>) -> String {
    let Some(iid) = interface_id.map(str::trim).filter(|s| !s.is_empty()) else { return String::new() };
    let Ok(spec) = db::get_interface(conn, iid) else { return String::new() };
    let mut parts: Vec<String> = Vec::new();
    if !spec.name.trim().is_empty() {
        parts.push(spec.name.trim().to_string());
    }
    let mut cur = spec.folder_id.clone();
    let mut guard = 0;
    while let Some(fid) = cur.filter(|s| !s.trim().is_empty()) {
        if guard >= 32 {
            break;
        }
        guard += 1;
        match db::get_folder(conn, &fid) {
            Ok(f) => {
                if !f.name.trim().is_empty() {
                    parts.push(f.name.trim().to_string());
                }
                cur = f.parent_id;
            }
            Err(_) => break,
        }
    }
    parts.join(" ")
}

pub fn apply_channel_base_url_for_url(
    conn: &Connection,
    project_id: Option<&str>,
    env_id: Option<&str>,
    raw_url: &str,
    vars: &mut HashMap<String, String>,
) {
    apply_channel_base_url_with_ctx(conn, project_id, env_id, raw_url, "", vars);
}

/// 将显式前置 URL 覆盖写入变量表（支持 {{变量}} 展开；同时写入 baseUrl 与内部通道标记 __pulseChannelBase，
/// 使相对路径和写死的完整 http(s) URL 都统一换用该前置地址的 origin）。
pub fn apply_explicit_base_url_override(override_raw: &str, vars: &mut HashMap<String, String>) {
    let trimmed = override_raw.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut val = trimmed.to_string();
    for _ in 0..10 {
        let mut next = val.clone();
        for (k, v) in vars.iter() {
            let ph = format!("{{{{{k}}}}}");
            if next.contains(&ph) {
                next = next.replace(&ph, v);
            }
        }
        if next == val {
            break;
        }
        val = next;
    }
    let clean = val.trim().trim_end_matches('/').to_string();
    if clean.is_empty() {
        return;
    }
    vars.insert("baseUrl".to_string(), clean.clone());
    vars.insert("__pulseChannelBase".to_string(), clean);
}

/// 同 apply_channel_base_url_for_url，但 extra_ctx（接口名 / 目录名等）也参与服务关键词匹配。
pub fn apply_channel_base_url_with_ctx(
    conn: &Connection,
    project_id: Option<&str>,
    env_id: Option<&str>,
    raw_url: &str,
    extra_ctx: &str,
    vars: &mut HashMap<String, String>,
) {
    let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) else { return };
    let stack = load_env_stack(conn, pid);
    if !host_compose_preset(&stack) {
        return;
    }
    let mut raw: HashMap<String, String> = HashMap::new();
    if let Some(eid) = env_id.map(str::trim).filter(|s| !s.is_empty()) {
        for (k, v) in db::env_vars(conn, eid) {
            if !k.trim().is_empty() {
                raw.insert(k.trim().to_string(), v);
            }
        }
    }
    for oid in &stack.overlay_ids {
        if Some(oid.as_str()) == env_id {
            continue;
        }
        for (k, v) in db::env_vars(conn, oid) {
            if !k.trim().is_empty() {
                raw.insert(k.trim().to_string(), v);
            }
        }
    }
    let pre = expand_variables(&raw).unwrap_or(raw);
    let hv = pre.get(host_key_of(&stack)).map(String::as_str).unwrap_or("");
    let base = pre.get("baseUrl").map(String::as_str).unwrap_or("");
    let gw = pre.get("gatewayUrl").map(String::as_str).unwrap_or("");
    let dir = pre.get("directUrl").map(String::as_str).unwrap_or("");
    let sc = pre.get("sidecarUrl").map(String::as_str).unwrap_or("");
    if let Some(u) = compose_channel_base_url_ctx(&stack, hv, base, raw_url, extra_ctx, gw, dir, sc) {
        vars.insert("baseUrl".to_string(), u.clone());
        // 内部标记：让 resolve_url_with_vars 在组合模式下把写死的完整 URL 主机端口也替换为通道组合地址（仅保留路径与 Query）
        vars.insert("__pulseChannelBase".to_string(), u);
    }
    if let Some((host, _)) = extract_host_and_scheme(hv, base) {
        vars.insert("envHost".to_string(), host);
    }
}

fn route_entries_for(stack: &EnvStack) -> Vec<(String, String, String)> {
    if host_compose_preset(stack) {
        // host_compose 模式下网关/直连/边车由组合函数直接生成 baseUrl，不走旧的 gatewayUrl 引用映射
        return Vec::new();
    }
    match stack.route_id.trim() {
        "gateway" => vec![("baseUrl".into(), "{{gatewayUrl}}".into(), "网关入口".into())],
        "direct" => vec![("baseUrl".into(), "{{directUrl}}".into(), "业务直连".into())],
        "sidecar" => vec![("baseUrl".into(), "{{sidecarUrl}}".into(), "边车直连".into())],
        other if !other.is_empty() => stack
            .custom_routes
            .iter()
            .find(|r| r.id == other)
            .map(|r| {
                let k = if r.var_key.trim().is_empty() { "baseUrl" } else { r.var_key.trim() };
                vec![(k.to_string(), r.value.clone(), format!("自定义·{}", r.label.trim()))]
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// 合并环境变量（主环境 + 叠加层 + 路由通道）并展开嵌套 {{}}，供脚本 pm.environment.get 读取。
pub fn merged_env_vars(conn: &Connection, project_id: Option<&str>, env_id: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(eid) = env_id.map(str::trim).filter(|s| !s.is_empty()) {
        for (k, v) in db::env_vars(conn, eid) {
            if !k.trim().is_empty() {
                map.insert(k.trim().to_string(), v);
            }
        }
    }
    if let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) {
        let stack = load_env_stack(conn, pid);
        for oid in &stack.overlay_ids {
            if Some(oid.as_str()) == env_id {
                continue;
            }
            for (k, v) in db::env_vars(conn, oid) {
                if !k.trim().is_empty() {
                    map.insert(k.trim().to_string(), v);
                }
            }
        }
        if host_compose_preset(&stack) {
            let pre = expand_variables(&map).unwrap_or_else(|_| map.clone());
            let hv = pre.get(host_key_of(&stack)).cloned().unwrap_or_default();
            let base = pre.get("baseUrl").cloned().unwrap_or_default();
            let gw = pre.get("gatewayUrl").cloned().unwrap_or_default();
            let dir = pre.get("directUrl").cloned().unwrap_or_default();
            let sc = pre.get("sidecarUrl").cloned().unwrap_or_default();
            if let Some(u) = compose_channel_base_url(&stack, &hv, &base, "", &gw, &dir, &sc) {
                map.insert("baseUrl".into(), u);
            }
        } else {
            for (k, expr, _) in route_entries_for(&stack) {
                map.insert(k, expr);
            }
        }
    }
    expand_variables(&map).unwrap_or(map)
}

/// 预览当前环境组合的最终生效变量及每个 key 的来源层级。
pub fn preview_env_stack(
    conn: &Connection,
    project_id: &str,
    env_id: Option<&str>,
    stack: &EnvStack,
) -> PulseResult<Vec<EnvVarPreviewRow>> {
    let mut raw: HashMap<String, String> = HashMap::new();
    let mut src: HashMap<String, String> = HashMap::new();
    if !project_id.trim().is_empty() {
        if let Ok(list) = list_variables(conn, project_id) {
            for v in list.into_iter().filter(|v| v.enabled && v.scope == "global" && !v.key.trim().is_empty()) {
                raw.insert(v.key.clone(), v.value);
                src.insert(v.key, "全局".into());
            }
        }
    }
    if let Some(eid) = env_id.map(str::trim).filter(|s| !s.is_empty()) {
        let name = db::get_environment(conn, eid).map(|e| e.name).unwrap_or_else(|_| eid.to_string());
        for (k, v) in db::env_vars(conn, eid) {
            if !k.trim().is_empty() {
                raw.insert(k.clone(), v);
                src.insert(k, format!("主环境·{name}"));
            }
        }
    }
    for oid in &stack.overlay_ids {
        if oid.trim().is_empty() {
            continue;
        }
        let name = db::get_environment(conn, oid).map(|e| e.name).unwrap_or_else(|_| oid.clone());
        for (k, v) in db::env_vars(conn, oid) {
            if !k.trim().is_empty() {
                raw.insert(k.clone(), v);
                src.insert(k, format!("叠加层·{name}"));
            }
        }
    }
    for (k, expr, label) in route_entries_for(stack) {
        raw.insert(k.clone(), expr);
        src.insert(k, format!("通道·{label}"));
    }
    if host_compose_preset(stack) {
        let pre = expand_variables(&raw).unwrap_or_else(|_| raw.clone());
        let hv = pre.get(host_key_of(stack)).cloned().unwrap_or_default();
        let base = pre.get("baseUrl").cloned().unwrap_or_default();
        let gw = pre.get("gatewayUrl").cloned().unwrap_or_default();
        let dir = pre.get("directUrl").cloned().unwrap_or_default();
        let sc = pre.get("sidecarUrl").cloned().unwrap_or_default();
        if let Some(u) = compose_channel_base_url(stack, &hv, &base, "", &gw, &dir, &sc) {
            let label = match stack.route_id.as_str() {
                "gateway" => "网关入口（IP跟环境）".to_string(),
                "direct" => "直连服务（按服务端口规则）".to_string(),
                "sidecar" => "边车直连（IP/端口规则）".to_string(),
                _ => String::new(),
            };
            raw.insert("baseUrl".into(), u);
            src.insert("baseUrl".into(), format!("通道·{label}"));
        }
    }
    let expanded = expand_variables(&raw).unwrap_or_else(|_| raw.clone());
    let priority = ["baseUrl", "gatewayUrl", "directUrl", "sidecarUrl", "token", "tenantId", "channel"];
    let mut keys: Vec<String> = raw.keys().cloned().collect();
    keys.sort_by(|a, b| {
        let pa = priority.iter().position(|p| p == a).unwrap_or(99);
        let pb = priority.iter().position(|p| p == b).unwrap_or(99);
        pa.cmp(&pb).then_with(|| a.cmp(b))
    });
    keys.truncate(200);
    Ok(keys
        .into_iter()
        .map(|k| {
            let value = expanded.get(&k).cloned().unwrap_or_else(|| raw.get(&k).cloned().unwrap_or_default());
            let source = src.get(&k).cloned().unwrap_or_default();
            EnvVarPreviewRow { key: k, value, source, label: String::new() }
        })
        .collect())
}

pub fn expand_variables(raw: &HashMap<String, String>) -> PulseResult<HashMap<String, String>> {
    let mut memo: HashMap<String, String> = HashMap::new();
    let mut keys: Vec<String> = raw.keys().cloned().collect();
    keys.sort();
    for key in keys {
        let mut stack: Vec<String> = Vec::new();
        expand_key(&key, raw, &mut memo, &mut stack, 0)?;
    }
    Ok(memo)
}

fn expand_key(
    key: &str,
    raw: &HashMap<String, String>,
    memo: &mut HashMap<String, String>,
    stack: &mut Vec<String>,
    depth: usize,
) -> PulseResult<String> {
    if let Some(done) = memo.get(key) {
        return Ok(done.clone());
    }
    if depth > MAX_VAR_DEPTH {
        return Err(PulseError::BadInput(format!("变量嵌套引用超过 {MAX_VAR_DEPTH} 层")));
    }
    let value = match raw.get(key) {
        Some(v) => v.clone(),
        None => return Ok(String::new()),
    };
    stack.push(key.to_string());
    let mut out = String::with_capacity(value.len());
    let mut last = 0usize;
    for caps in VAR_RE.captures_iter(&value) {
        let whole = caps.get(0).unwrap();
        out.push_str(&value[last..whole.start()]);
        let name = caps.get(1).unwrap().as_str().trim();
        // $ 动态变量交给 builtin_var（http::substitute 解析），未知变量保留原样
        if name.starts_with('$') || !raw.contains_key(name) {
            out.push_str(whole.as_str());
        } else if let Some(pos) = stack.iter().position(|s| s == name) {
            let mut path: Vec<String> = stack[pos..].to_vec();
            path.push(name.to_string());
            return Err(PulseError::BadInput(format!("变量循环引用：{}", path.join(" → "))));
        } else {
            let expanded = expand_key(name, raw, memo, stack, depth + 1)?;
            out.push_str(&expanded);
        }
        last = whole.end();
    }
    out.push_str(&value[last..]);
    stack.pop();
    memo.insert(key.to_string(), out.clone());
    Ok(out)
}

// ---------- 公共参数合并 ----------

fn query_keys_from_url(url: &str) -> Vec<String> {
    let Some(q_idx) = url.find('?') else { return Vec::new() };
    let rest = &url[q_idx + 1..];
    let query = rest.split('#').next().unwrap_or("");
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(k, _)| k.into_owned())
        .filter(|k| !k.is_empty())
        .collect()
}

/// 编码查询参数值但保留 `{{变量}}` 占位符原样，留给后续替换。
fn encode_preserving_placeholders(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last = 0usize;
    let mut matched = false;
    for caps in VAR_RE.captures_iter(input) {
        let whole = caps.get(0).unwrap();
        let literal = &input[last..whole.start()];
        out.extend(url::form_urlencoded::byte_serialize(literal.as_bytes()));
        out.push_str(whole.as_str());
        last = whole.end();
        matched = true;
    }
    if !matched {
        return url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
    }
    out.extend(url::form_urlencoded::byte_serialize(input[last..].as_bytes()));
    out
}

fn append_query_pairs(url: &mut String, pairs: &[(String, String)]) {
    if pairs.is_empty() {
        return;
    }
    let mut encoded = String::new();
    for (i, (k, v)) in pairs.iter().enumerate() {
        if i > 0 {
            encoded.push('&');
        }
        encoded.push_str(&encode_preserving_placeholders(k));
        encoded.push('=');
        encoded.push_str(&encode_preserving_placeholders(v));
    }
    if encoded.is_empty() {
        return;
    }
    let (base, fragment) = match url.find('#') {
        Some(i) => (url[..i].to_string(), url[i..].to_string()),
        None => (url.clone(), String::new()),
    };
    let mut next = base;
    if next.contains('?') {
        if !(next.ends_with('?') || next.ends_with('&')) {
            next.push('&');
        }
    } else {
        next.push('?');
    }
    next.push_str(&encoded);
    next.push_str(&fragment);
    *url = next;
}

/// 把项目公共参数合并进请求载荷：请求中已存在的同名 Header / Query 以请求为准（覆盖），公共 Cookie 合并到 Cookie 头。
pub fn apply_common_params(conn: &Connection, project_id: &str, payload: &mut RequestPayload) -> PulseResult<()> {
    let common = get_project_common(conn, project_id)?;
    if common.headers.is_empty() && common.params.is_empty() && common.cookies.is_empty() {
        return Ok(());
    }

    // 公共 Headers：同名（忽略大小写）已存在则不追加
    for kv in &common.headers {
        if !kv.enabled {
            continue;
        }
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        if payload.headers.iter().any(|h| h.key.trim().eq_ignore_ascii_case(key)) {
            continue;
        }
        payload.headers.push(KV {
            key: key.to_string(),
            value: kv.value.clone(),
            description: "公共参数".into(),
            enabled: true,
            secret: kv.secret,
        });
    }

    // 公共 Query 参数：URL 查询串中同名则不追加。
    // 注：RequestPayload 没有独立 params 字段，且 http::build_request 不会合并 params，
    // 因此公共查询参数统一编码后直接追加到 payload.url（保留 {{变量}} 占位符）。
    let mut existing_query = query_keys_from_url(&payload.url);
    let mut appended: Vec<(String, String)> = Vec::new();
    for kv in &common.params {
        if !kv.enabled {
            continue;
        }
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        if existing_query.iter().any(|k| k == key) {
            continue;
        }
        appended.push((key.to_string(), kv.value.clone()));
        existing_query.push(key.to_string());
    }
    if !appended.is_empty() {
        append_query_pairs(&mut payload.url, &appended);
    }

    // 公共 Cookie：拼成 name=value; ... 追加到已有 Cookie 头或新增
    let mut cookie_pairs: Vec<String> = Vec::new();
    for kv in &common.cookies {
        if !kv.enabled {
            continue;
        }
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        cookie_pairs.push(format!("{key}={}", kv.value));
    }
    if !cookie_pairs.is_empty() {
        let combined = cookie_pairs.join("; ");
        if let Some(header) = payload
            .headers
            .iter_mut()
            .find(|h| h.enabled && h.key.trim().eq_ignore_ascii_case("cookie"))
        {
            let existing = header.value.trim().trim_end_matches(';').trim_end();
            if existing.is_empty() {
                header.value = combined;
            } else {
                header.value = format!("{existing}; {combined}");
            }
        } else {
            payload.headers.push(KV {
                key: "Cookie".into(),
                value: combined,
                description: "公共参数".into(),
                enabled: true,
                secret: true,
            });
        }
    }

    Ok(())
}

/// 供脚本/提取写回全局变量（不存在则创建）。
pub fn set_global_var(conn: &Connection, project_id: &str, key: &str, value: &str, now: i64) -> PulseResult<()> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    let key = validate_key(key)?;
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM variables WHERE project_id = ?1 AND scope = 'global' AND owner_id = ?2 AND key = ?3 LIMIT 1",
            params![project_id, project_id, key],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE variables SET value = ?1, updated_at = ?2 WHERE id = ?3",
            params![value, now, id],
        )?;
        return Ok(());
    }
    let next_order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM variables WHERE project_id = ?1 AND scope = 'global' AND owner_id = ?2",
        params![project_id, project_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO variables (id, project_id, scope, owner_id, key, value, description, enabled, sort_order, created_at, updated_at)
         VALUES (?1, ?2, 'global', ?2, ?3, ?4, '', 1, ?5, ?6, ?6)",
        params![Uuid::new_v4().to_string(), project_id, key, value, next_order, now],
    )?;
    Ok(())
}

// ---------- 内置动态变量 ----------

fn random_u128() -> u128 {
    Uuid::new_v4().as_u128()
}

/// 把 Faker 生成的 JSON 标量转成变量替换用的字符串。
fn faker_text(kind: &str) -> Option<String> {
    match crate::mock::faker_value(kind, "") {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// 内置动态变量：时间/随机基础变量 + Mock/Faker 类型变量（UUID、数值、姓名、邮箱、地址、城市、公司、URL、IP 等）。
pub fn builtin_var(name: &str) -> Option<String> {
    match name {
        "$timestamp" => Some(chrono::Utc::now().timestamp().to_string()),
        "$timestampMs" => Some(chrono::Utc::now().timestamp_millis().to_string()),
        "$uuid" => Some(Uuid::new_v4().to_string()),
        "$randomInt" => Some((random_u128() % 100_000).to_string()),
        "$date" => Some(chrono::Local::now().format("%Y-%m-%d").to_string()),
        "$isoDate" => Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        "$randomString" => {
            const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
            let a = Uuid::new_v4();
            let b = Uuid::new_v4();
            let mut bytes: Vec<u8> = Vec::with_capacity(32);
            bytes.extend_from_slice(a.as_bytes());
            bytes.extend_from_slice(b.as_bytes());
            let s: String = bytes.iter().take(8).map(|x| ALPHABET[(*x as usize) % ALPHABET.len()] as char).collect();
            Some(s)
        }
        "$randomFloat" => {
            let v = (random_u128() % 101) as f64 / 100.0;
            Some(format!("{v:.2}"))
        }
        "$randomBool" => Some(if random_u128() % 2 == 0 { "true".into() } else { "false".into() }),
        "$randomColor" => Some(format!("#{:06x}", random_u128() % 0x100_0000)),
        // Mock / Faker 类型变量（与数据模型 Mock 下拉、接口入参「插入动态值」共用同一套 token）
        "$name" | "$cname" => faker_text("name"),
        "$phone" | "$mobile" => faker_text("phone"),
        "$email" => faker_text("email"),
        "$address" => faker_text("address"),
        "$city" => faker_text("city"),
        "$company" => faker_text("company"),
        "$word" => faker_text("word"),
        "$sentence" => faker_text("sentence"),
        "$url" => faker_text("url"),
        "$ip" => faker_text("ip"),
        "$domain" => faker_text("domain"),
        "$idCard" => faker_text("idcard"),
        "$datetime" => faker_text("datetime"),
        "$time" => faker_text("time"),
        "$integer" | "$int" => faker_text("integer"),
        "$boolean" | "$bool" => faker_text("bool"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Environment, Folder, Project};

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        db::insert_project(
            &conn,
            &Project {
                id: "p1".into(),
                name: "测试项目".into(),
                description: String::new(),
                icon: String::new(),
                created_at: 1,
                updated_at: 1,
                interface_count: 0,
                environment_count: 0,
            },
        )
        .unwrap();
        conn
    }

    fn add_folder(conn: &Connection, id: &str, parent: Option<&str>) {
        let mut f = Folder {
            id: id.into(),
            project_id: "p1".into(),
            parent_id: parent.map(str::to_string),
            name: id.into(),
            sort_order: 0,
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_folder(conn, &mut f).unwrap();
    }

    fn add_env(conn: &Connection, id: &str, vars: Vec<KV>) {
        let mut env = Environment {
            kind: "base".into(),
            id: id.into(),
            project_id: "p1".into(),
            name: "环境".into(),
            variables: vars,
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_environment(conn, &mut env).unwrap();
    }

    fn save_var(conn: &Connection, scope: &str, owner: &str, key: &str, value: &str) -> Variable {
        save_variable(
            conn,
            Variable {
                project_id: "p1".into(),
                scope: scope.into(),
                owner_id: owner.into(),
                key: key.into(),
                value: value.into(),
                ..Default::default()
            },
            100,
        )
        .unwrap()
    }

    #[test]
    fn save_variable_validates_and_upserts() {
        let conn = setup();
        add_folder(&conn, "f1", None);

        // 空项目 / 非法 scope / 空 key / 超长 key
        assert!(matches!(
            save_variable(&conn, Variable { scope: "global".into(), key: "a".into(), ..Default::default() }, 1),
            Err(PulseError::BadInput(_))
        ));
        assert!(matches!(
            save_variable(&conn, Variable { project_id: "p1".into(), scope: "bad".into(), key: "a".into(), ..Default::default() }, 1),
            Err(PulseError::BadInput(_))
        ));
        assert!(matches!(
            save_variable(&conn, Variable { project_id: "p1".into(), scope: "global".into(), key: "   ".into(), ..Default::default() }, 1),
            Err(PulseError::BadInput(_))
        ));
        let long_key = "k".repeat(121);
        assert!(matches!(
            save_variable(&conn, Variable { project_id: "p1".into(), scope: "global".into(), key: long_key, ..Default::default() }, 1),
            Err(PulseError::BadInput(_))
        ));

        // global：owner 强制为 project_id，key trim
        let saved = save_variable(
            &conn,
            Variable { project_id: "p1".into(), scope: "global".into(), owner_id: "other".into(), key: " host ".into(), value: "v".into(), ..Default::default() },
            50,
        )
        .unwrap();
        assert_eq!(saved.owner_id, "p1");
        assert_eq!(saved.key, "host");
        assert!(!saved.id.is_empty());
        assert_eq!(saved.created_at, 50);
        assert_eq!(saved.updated_at, 50);
        assert_eq!(saved.sort_order, 0);

        // 同作用域重名报错
        let dup = save_variable(&conn, Variable { project_id: "p1".into(), scope: "global".into(), key: "host".into(), ..Default::default() }, 60);
        assert!(matches!(dup, Err(PulseError::BadInput(ref m)) if m == "同一作用域下变量名已存在"));

        // 自身更新允许（id 相同）
        let updated = save_variable(
            &conn,
            Variable { id: saved.id.clone(), project_id: "p1".into(), scope: "global".into(), key: "host".into(), value: "v2".into(), ..Default::default() },
            70,
        )
        .unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.value, "v2");
        assert_eq!(updated.created_at, 50);
        assert_eq!(updated.updated_at, 70);

        // 不同作用域同名允许
        let folder_var = save_var(&conn, "folder", "f1", "host", "f");
        assert_eq!(folder_var.owner_id, "f1");

        // 目录不存在
        let missing = save_variable(&conn, Variable { project_id: "p1".into(), scope: "folder".into(), owner_id: "nope".into(), key: "k".into(), ..Default::default() }, 1);
        assert!(matches!(missing, Err(PulseError::BadInput(_))));

        // 新变量 sort_order 递增
        let second = save_var(&conn, "global", "", "second", "s");
        assert_eq!(second.sort_order, 1);
    }

    #[test]
    fn list_and_delete_variables() {
        let conn = setup();
        add_folder(&conn, "f1", None);
        let a = save_var(&conn, "global", "", "b", "2");
        let b = save_var(&conn, "folder", "f1", "a", "1");
        let list = list_variables(&conn, "p1").unwrap();
        assert_eq!(list.len(), 2);
        // folder 排在 global 前面（scope ASC）
        assert_eq!(list[0].scope, "folder");
        assert_eq!(list[1].scope, "global");

        delete_variable(&conn, &a.id).unwrap();
        delete_variable(&conn, &b.id).unwrap();
        assert!(list_variables(&conn, "p1").unwrap().is_empty());
    }

    #[test]
    fn project_common_roundtrip_and_cleanup() {
        let conn = setup();
        let empty = get_project_common(&conn, "p1").unwrap();
        assert_eq!(empty.project_id, "p1");
        assert!(empty.params.is_empty() && empty.headers.is_empty() && empty.cookies.is_empty());

        let saved = save_project_common(
            &conn,
            ProjectCommon {
                project_id: "p1".into(),
                params: vec![KV::pair(" page ", "1"), KV::pair("  ", "drop")],
                headers: vec![KV::pair(" X-Token ", "t")],
                cookies: vec![KV::pair("sid", "abc"), KV::pair("", "x")],
                updated_at: 0,
            },
            123,
        )
        .unwrap();
        assert_eq!(saved.updated_at, 123);
        assert_eq!(saved.params.len(), 1);
        assert_eq!(saved.params[0].key, "page");
        assert_eq!(saved.cookies.len(), 1);

        let loaded = get_project_common(&conn, "p1").unwrap();
        assert_eq!(loaded.updated_at, 123);
        assert_eq!(loaded.params[0].key, "page");
        assert_eq!(loaded.headers[0].value, "t");
        assert_eq!(loaded.cookies[0].key, "sid");

        // 损坏 JSON 回落空
        conn.execute("UPDATE project_common_params SET params = 'not json' WHERE project_id = 'p1'", []).unwrap();
        assert!(get_project_common(&conn, "p1").unwrap().params.is_empty());

        // 项目不存在
        let bad = save_project_common(&conn, ProjectCommon { project_id: "ghost".into(), ..Default::default() }, 1);
        assert!(matches!(bad, Err(PulseError::NotFound(_))));
        let bad2 = save_project_common(&conn, ProjectCommon { project_id: " ".into(), ..Default::default() }, 1);
        assert!(matches!(bad2, Err(PulseError::BadInput(_))));
    }

    #[test]
    fn resolve_priority_and_nearest_folder() {
        let conn = setup();
        add_folder(&conn, "parent", None);
        add_folder(&conn, "child", Some("parent"));

        save_var(&conn, "global", "", "x", "global");
        save_var(&conn, "global", "", "inherited", "g");
        add_env(&conn, "e1", vec![KV::pair("x", "env"), KV::pair("onlyEnv", "1")]);
        save_var(&conn, "folder", "parent", "x", "parent");
        save_var(&conn, "folder", "parent", "parentOnly", "p");
        save_var(&conn, "folder", "child", "x", "child");

        let only_global = resolve_for_request(&conn, Some("p1"), None, None, &[]).unwrap();
        assert_eq!(only_global.get("x").unwrap(), "global");
        assert_eq!(only_global.get("inherited").unwrap(), "g");

        let with_env = resolve_for_request(&conn, Some("p1"), Some("e1"), None, &[]).unwrap();
        assert_eq!(with_env.get("x").unwrap(), "env");
        assert_eq!(with_env.get("onlyEnv").unwrap(), "1");

        let with_parent = resolve_for_request(&conn, Some("p1"), Some("e1"), Some("parent"), &[]).unwrap();
        assert_eq!(with_parent.get("x").unwrap(), "parent");

        let with_child = resolve_for_request(&conn, Some("p1"), Some("e1"), Some("child"), &[]).unwrap();
        assert_eq!(with_child.get("x").unwrap(), "child");
        // 父目录变量被继承
        assert_eq!(with_child.get("parentOnly").unwrap(), "p");

        let with_temp = resolve_for_request(
            &conn,
            Some("p1"),
            Some("e1"),
            Some("child"),
            &[KV::pair("x", "temp"), KV::pair("extra", "t")],
        )
        .unwrap();
        assert_eq!(with_temp.get("x").unwrap(), "temp");
        assert_eq!(with_temp.get("extra").unwrap(), "t");
    }

    #[test]
    fn resolve_filters_disabled_and_empty_keys() {
        let conn = setup();
        add_folder(&conn, "f1", None);
        // disabled 全局变量
        save_variable(
            &conn,
            Variable { project_id: "p1".into(), scope: "global".into(), key: "off".into(), value: "no".into(), enabled: false, ..Default::default() },
            1,
        )
        .unwrap();
        save_var(&conn, "global", "", "x", "global");
        // disabled 环境变量
        add_env(&conn, "e1", vec![KV { key: "x".into(), value: "env".into(), description: String::new(), enabled: false, secret: false }, KV::pair("", "empty")]);
        // disabled 目录变量
        save_variable(
            &conn,
            Variable { project_id: "p1".into(), scope: "folder".into(), owner_id: "f1".into(), key: "x".into(), value: "folder".into(), enabled: false, ..Default::default() },
            1,
        )
        .unwrap();
        // disabled 临时变量
        let temp = vec![
            KV { key: "x".into(), value: "temp".into(), description: String::new(), enabled: false, secret: false },
            KV { key: " ".into(), value: "blank".into(), description: String::new(), enabled: true, secret: false },
        ];
        let map = resolve_for_request(&conn, Some("p1"), Some("e1"), Some("f1"), &temp).unwrap();
        assert_eq!(map.get("x").unwrap(), "global");
        assert!(!map.contains_key("off"));
        assert!(!map.contains_key(""));
    }

    #[test]
    fn resolve_expands_nested_unknown_and_dynamic() {
        let conn = setup();
        save_var(&conn, "global", "", "c", "core");
        save_var(&conn, "global", "", "b", "{{c}}");
        save_var(&conn, "global", "", "a", "{{ b }}-suffix");
        save_var(&conn, "global", "", "unknown", "{{missing}}");
        save_var(&conn, "global", "", "dyn", "{{$timestamp}}");
        save_var(&conn, "global", "", "mix", "{{a}}/{{$uuid}}");

        let map = resolve_for_request(&conn, Some("p1"), None, None, &[KV::pair("t", "{{a}}!")]).unwrap();
        assert_eq!(map.get("c").unwrap(), "core");
        assert_eq!(map.get("b").unwrap(), "core");
        assert_eq!(map.get("a").unwrap(), "core-suffix");
        assert_eq!(map.get("t").unwrap(), "core-suffix!");
        assert_eq!(map.get("unknown").unwrap(), "{{missing}}");
        // 动态变量不在此处展开，保留给 builtin_var
        assert_eq!(map.get("dyn").unwrap(), "{{$timestamp}}");
        assert_eq!(map.get("mix").unwrap(), "core-suffix/{{$uuid}}");
    }

    #[test]
    fn resolve_detects_cycles() {
        let conn = setup();
        save_var(&conn, "global", "", "a", "{{b}}");
        save_var(&conn, "global", "", "b", "{{a}}");
        let err = resolve_for_request(&conn, Some("p1"), None, None, &[]).unwrap_err();
        match err {
            PulseError::BadInput(msg) => {
                assert!(msg.starts_with("变量循环引用："), "unexpected: {msg}");
                assert!(msg.contains("a") && msg.contains("b") && msg.contains("→"), "unexpected: {msg}");
            }
            other => panic!("expected BadInput, got {other:?}"),
        }

        let conn2 = setup();
        save_var(&conn2, "global", "", "self", "x-{{self}}");
        let err2 = resolve_for_request(&conn2, Some("p1"), None, None, &[]).unwrap_err();
        assert!(matches!(err2, PulseError::BadInput(ref m) if m == "变量循环引用：self → self"));
    }

    #[test]
    fn resolve_enforces_depth_limit() {
        // 11 层（10 次引用）允许
        let conn = setup();
        let mut vars: Vec<KV> = Vec::new();
        for i in 0..10 {
            vars.push(KV::pair(&format!("k{i}"), &format!("{{{{k{}}}}}", i + 1)));
        }
        vars.push(KV::pair("k10", "end"));
        let map = resolve_for_request(&conn, Some("p1"), None, None, &vars).unwrap();
        assert_eq!(map.get("k0").unwrap(), "end");

        // 12 层（11 次引用）超过上限
        let mut too_deep: Vec<KV> = Vec::new();
        for i in 0..11 {
            too_deep.push(KV::pair(&format!("d{i}"), &format!("{{{{d{}}}}}", i + 1)));
        }
        too_deep.push(KV::pair("d11", "end"));
        let err = resolve_for_request(&conn, Some("p1"), None, None, &too_deep).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m == "变量嵌套引用超过 10 层"), "got {err:?}");
    }

    #[test]
    fn apply_common_params_merges_with_request_precedence() {
        let conn = setup();
        save_project_common(
            &conn,
            ProjectCommon {
                project_id: "p1".into(),
                params: vec![
                    KV::pair("page", "1"),
                    KV::pair("q", "common"),
                    KV::pair("size", "10"),
                    KV { key: "off".into(), value: "x".into(), description: String::new(), enabled: false, secret: false },
                    KV::pair("token", "{{my token}}"),
                ],
                headers: vec![
                    KV::pair("X-Common", "1"),
                    KV::pair("X-Override", "common"),
                    KV { key: "X-Disabled".into(), value: "d".into(), description: String::new(), enabled: false, secret: false },
                ],
                cookies: vec![KV::pair("sid", "abc"), KV::pair("theme", "dark"), KV { key: "off".into(), value: "1".into(), description: String::new(), enabled: false, secret: false }],
                updated_at: 0,
            },
            10,
        )
        .unwrap();

        let mut payload = RequestPayload {
            base_url_override: String::new(),
            request_id: "r".into(),
            project_id: Some("p1".into()),
            interface_id: None,
            name: String::new(),
            method: "GET".into(),
            url: "https://example.com/api?q=req".into(),
            headers: vec![KV::pair("x-override", "请求覆盖"), KV::pair("Cookie", "existing=1")],
            auth: Default::default(),
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            env_id: None,
            timeout_ms: None,
            follow_redirects: None,
            ssl_verify: None,
            save_history: None,
            temp_vars: vec![],
        };
        apply_common_params(&conn, "p1", &mut payload).unwrap();

        // headers: 同名不追加（忽略大小写），公共头追加并带说明
        assert_eq!(payload.headers.iter().filter(|h| h.key.eq_ignore_ascii_case("x-override")).count(), 1);
        assert_eq!(payload.headers.iter().find(|h| h.key.eq_ignore_ascii_case("x-override")).unwrap().value, "请求覆盖");
        let common_header = payload.headers.iter().find(|h| h.key == "X-Common").expect("X-Common 应追加");
        assert_eq!(common_header.value, "1");
        assert_eq!(common_header.description, "公共参数");
        assert!(payload.headers.iter().all(|h| h.key != "X-Disabled"));

        // cookie 追加到已有 Cookie 头
        let cookie = payload.headers.iter().find(|h| h.key.eq_ignore_ascii_case("cookie")).unwrap();
        assert_eq!(cookie.value, "existing=1; sid=abc; theme=dark");

        // params: URL 查询串中同名 q 不追加；page/size/token 追加到 URL 且保留占位符
        assert!(payload.url.starts_with("https://example.com/api?q=req&"), "url={}", payload.url);
        assert_eq!(payload.url.matches("q=").count(), 1, "url={}", payload.url);
        assert!(payload.url.contains("page=1"), "url={}", payload.url);
        assert!(payload.url.contains("size=10"), "url={}", payload.url);
        assert!(payload.url.contains("token={{my token}}"), "url={}", payload.url);
        assert!(!payload.url.contains("off="), "url={}", payload.url);

        // 无 Cookie 头 / 无查询串时的分支
        let mut p2 = payload.clone();
        p2.url = "https://example.com/api".into();
        p2.headers.clear();
        apply_common_params(&conn, "p1", &mut p2).unwrap();
        let cookie2 = p2.headers.iter().find(|h| h.key == "Cookie").unwrap();
        assert_eq!(cookie2.value, "sid=abc; theme=dark");
        assert!(p2.url.starts_with("https://example.com/api?"), "url={}", p2.url);
        assert!(p2.url.contains("page=1") && p2.url.contains("q=common"), "url={}", p2.url);
    }

    #[test]
    fn set_global_var_creates_then_updates() {
        let conn = setup();
        set_global_var(&conn, "p1", " token ", "v1", 100).unwrap();
        let list = list_variables(&conn, "p1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].key, "token");
        assert_eq!(list[0].value, "v1");
        assert_eq!(list[0].scope, "global");
        assert_eq!(list[0].owner_id, "p1");
        let id = list[0].id.clone();
        let order = list[0].sort_order;
        assert_eq!(list[0].created_at, 100);

        set_global_var(&conn, "p1", "token", "v2", 200).unwrap();
        let list2 = list_variables(&conn, "p1").unwrap();
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].id, id);
        assert_eq!(list2[0].value, "v2");
        assert_eq!(list2[0].updated_at, 200);
        assert_eq!(list2[0].created_at, 100);
        assert_eq!(list2[0].sort_order, order);

        set_global_var(&conn, "p1", "second", "x", 300).unwrap();
        let list3 = list_variables(&conn, "p1").unwrap();
        assert_eq!(list3.len(), 2);

        assert!(matches!(set_global_var(&conn, "p1", "  ", "x", 1), Err(PulseError::BadInput(_))));
    }

    #[test]
    fn builtin_var_formats() {
        let ts = builtin_var("$timestamp").unwrap();
        assert!(ts.parse::<i64>().unwrap() > 1_000_000_000);
        let ms = builtin_var("$timestampMs").unwrap();
        assert!(ms.parse::<i64>().unwrap() > 1_000_000_000_000);
        let uuid = builtin_var("$uuid").unwrap();
        assert!(Uuid::parse_str(&uuid).is_ok());

        for _ in 0..50 {
            let n: i64 = builtin_var("$randomInt").unwrap().parse().unwrap();
            assert!((0..100_000).contains(&n));
            let f: f64 = builtin_var("$randomFloat").unwrap().parse().unwrap();
            assert!((0.0..=1.0).contains(&f));
            let s = builtin_var("$randomString").unwrap();
            assert_eq!(s.len(), 8);
            assert!(s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
            let b = builtin_var("$randomBool").unwrap();
            assert!(b == "true" || b == "false");
            let c = builtin_var("$randomColor").unwrap();
            assert_eq!(c.len(), 7);
            assert!(c.starts_with('#'));
            assert!(c[1..].chars().all(|ch| ch.is_ascii_hexdigit()));
        }
        // Mock/Faker 类型变量
        let email = builtin_var("$email").unwrap();
        assert!(email.contains('@') && email.contains('.'), "email={email}");
        assert!(!builtin_var("$name").unwrap().is_empty());
        assert!(builtin_var("$phone").unwrap().chars().all(|c| c.is_ascii_digit()));
        assert!(!builtin_var("$address").unwrap().is_empty());
        assert!(!builtin_var("$city").unwrap().is_empty());
        assert!(!builtin_var("$company").unwrap().is_empty());
        assert!(builtin_var("$url").unwrap().starts_with("https://"));
        assert_eq!(builtin_var("$ip").unwrap().split('.').count(), 4);
        assert!(builtin_var("$idCard").unwrap().chars().count() == 18);
        assert!(builtin_var("$datetime").unwrap().contains(' '));
        assert!(builtin_var("$integer").unwrap().parse::<i64>().is_ok());
        assert!(matches!(builtin_var("$boolean").unwrap().as_str(), "true" | "false"));
        let date = builtin_var("$date").unwrap();
        assert_eq!(date.len(), 10);
        assert_eq!(date.matches('-').count(), 2);
        let iso = builtin_var("$isoDate").unwrap();
        assert!(iso.contains('T'));
        assert!(chrono::DateTime::parse_from_rfc3339(&iso).is_ok());
        // 小数始终两位
        let f = builtin_var("$randomFloat").unwrap();
        assert_eq!(f.split('.').nth(1).unwrap().len(), 2);

        assert!(builtin_var("$nope").is_none());
        assert!(builtin_var("plain").is_none());
    }

    #[test]
    fn env_stack_overlays_and_route_channel_override_base_url() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        db::insert_project(&conn, &crate::models::Project {
            id: "p1".into(), name: "P".into(), description: String::new(), icon: String::new(),
            created_at: 1, updated_at: 1, interface_count: 0, environment_count: 0,
        }).unwrap();
        let mut base = crate::models::Environment {
            id: "sit".into(), project_id: "p1".into(), name: "SIT".into(), kind: "base".into(),
            variables: vec![KV::pair("gatewayUrl", "http://10.1.1.1:8080"), KV::pair("directUrl", "http://10.1.1.2:8081"), KV::pair("tenantId", "1")],
            created_at: 1, updated_at: 1,
        };
        db::upsert_environment(&conn, &mut base).unwrap();
        let mut ov = crate::models::Environment {
            id: "sit07".into(), project_id: "p1".into(), name: "SIT-07".into(), kind: "overlay".into(),
            variables: vec![KV::pair("gatewayUrl", "http://10.7.0.10:8080"), KV::pair("sidecarUrl", "http://10.7.0.99:15001")],
            created_at: 2, updated_at: 2,
        };
        db::upsert_environment(&conn, &mut ov).unwrap();

        save_env_stack(&conn, "p1", EnvStack {
            overlay_ids: vec!["sit07".into()],
            route_id: "gateway".into(),
            custom_routes: vec![],
            ..Default::default()
        }).unwrap();

        let map = resolve_for_request(&conn, Some("p1"), Some("sit"), None, &[]).unwrap();
        assert_eq!(map.get("baseUrl").map(String::as_str), Some("http://10.7.0.10:8080"));
        assert_eq!(map.get("tenantId").map(String::as_str), Some("1"));

        let mut st = load_env_stack(&conn, "p1");
        st.route_id = "sidecar".into();
        save_env_stack(&conn, "p1", st).unwrap();
        let map2 = resolve_for_request(&conn, Some("p1"), Some("sit"), None, &[]).unwrap();
        assert_eq!(map2.get("baseUrl").map(String::as_str), Some("http://10.7.0.99:15001"));
        assert_eq!(merged_env_vars(&conn, Some("p1"), Some("sit")).get("baseUrl").map(String::as_str), Some("http://10.7.0.99:15001"));

        let mut st2 = load_env_stack(&conn, "p1");
        st2.route_id = String::new();
        save_env_stack(&conn, "p1", st2).unwrap();
        let map3 = resolve_for_request(&conn, Some("p1"), Some("sit"), None, &[]).unwrap();
        assert!(!map3.contains_key("baseUrl"));
    }

    #[test]
    fn host_compose_gateway_direct_service_ports_and_sidecar_across_envs() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        db::insert_project(&conn, &crate::models::Project {
            id: "p1".into(), name: "P".into(), description: String::new(), icon: String::new(),
            created_at: 1, updated_at: 1, interface_count: 0, environment_count: 0,
        }).unwrap();
        for (id, name, base_url) in [("sit", "SIT", "http://192.168.1.20:8080"), ("uat", "UAT", "http://192.168.2.30:8080")] {
            let mut e = crate::models::Environment {
                id: id.into(), project_id: "p1".into(), name: name.into(), kind: "base".into(),
                variables: vec![KV::pair("baseUrl", base_url)], created_at: 1, updated_at: 1,
            };
            db::upsert_environment(&conn, &mut e).unwrap();
        }

        let stack = EnvStack {
            route_id: "gateway".into(),
            host_compose: true,
            gateway_port: "8912".into(),
            default_direct_port: "8912".into(),
            service_ports: vec![
                ServicePortRule { match_text: "/order".into(), port: "8912".into(), label: "订单A".into(), ip_filter: String::new() },
                ServicePortRule { match_text: "/stock".into(), port: "8918".into(), label: "库存B".into(), ip_filter: String::new() },
                ServicePortRule { match_text: "/order/special".into(), port: "8920".into(), label: "特殊单".into(), ip_filter: String::new() },
            ],
            sidecar_addr: "127.0.0.1:15001".into(),
            ..Default::default()
        };
        save_env_stack(&conn, "p1", stack).unwrap();

        let resolve_for = |env_id: &str, raw_url: &str| -> String {
            let mut vars = resolve_for_request(&conn, Some("p1"), Some(env_id), None, &[]).unwrap();
            apply_channel_base_url_for_url(&conn, Some("p1"), Some(env_id), raw_url, &mut vars);
            let (u, _) = crate::http::resolve_url_with_vars(raw_url, &vars).unwrap();
            u
        };

        // 1) 走网关：两个不同业务服务都是 SIT 环境 IP + 8912
        assert_eq!(resolve_for("sit", "/order/list"), "http://192.168.1.20:8912/order/list");
        assert_eq!(resolve_for("sit", "/stock/list"), "http://192.168.1.20:8912/stock/list");
        assert_eq!(resolve_for("sit", "{{baseUrl}}/order/list"), "http://192.168.1.20:8912/order/list");

        // 2) 直连服务：同一环境下订单A走 8912、库存B自动走 8918（IP 同为 SIT 的 192.168.1.20）
        let mut st = load_env_stack(&conn, "p1");
        st.route_id = "direct".into();
        save_env_stack(&conn, "p1", st).unwrap();
        assert_eq!(resolve_for("sit", "/order/list"), "http://192.168.1.20:8912/order/list");
        assert_eq!(resolve_for("sit", "/stock/list"), "http://192.168.1.20:8918/stock/list");
        assert_eq!(resolve_for("sit", "{{baseUrl}}/stock/detail?id=1"), "http://192.168.1.20:8918/stock/detail?id=1");
        // 未命中规则时走兜底直连端口
        assert_eq!(resolve_for("sit", "/other/ping"), "http://192.168.1.20:8912/other/ping");
        // 更具体的路径规则优先
        assert_eq!(resolve_for("sit", "/order/special/9"), "http://192.168.1.20:8920/order/special/9");

        // 3) 切到 UAT 环境（只改环境 IP，不改端口规则）：IP 自动换成 UAT 的 IP，端口不变
        assert_eq!(resolve_for("uat", "/stock/list"), "http://192.168.2.30:8918/stock/list");
        assert_eq!(resolve_for("uat", "/order/list"), "http://192.168.2.30:8912/order/list");

        // 4) 切到边车：固定边车地址生效
        let mut st2 = load_env_stack(&conn, "p1");
        st2.route_id = "sidecar".into();
        save_env_stack(&conn, "p1", st2).unwrap();
        assert_eq!(resolve_for("sit", "/stock/list"), "http://127.0.0.1:15001/stock/list");

        // 5) 关闭组合模式恢复旧路由逻辑
        let mut st3 = load_env_stack(&conn, "p1");
        st3.host_compose = false;
        st3.route_id = "gateway".into();
        save_env_stack(&conn, "p1", st3).unwrap();
        assert_eq!(compose_channel_base_url(&load_env_stack(&conn, "p1"), "", "http://192.168.1.20:8080", "/stock", "", "", ""), None);
    }

    #[test]
    fn multi_keyword_ip_filter_and_url_port_matching() {
        let stack = EnvStack {
            route_id: "direct".into(),
            host_compose: true,
            gateway_port: "8912".into(),
            default_direct_port: "7000".into(),
            sidecar_addr: "15001".into(),
            service_ports: vec![
                ServicePortRule { label: "服务A".into(), match_text: "order, 订单".into(), port: "8912".into(), ip_filter: String::new() },
                ServicePortRule { label: "服务B".into(), match_text: "stock, 库存".into(), port: "8918".into(), ip_filter: String::new() },
                ServicePortRule { label: "SIT专属单".into(), match_text: "order".into(), port: "7912".into(), ip_filter: "192.168.1".into() },
                ServicePortRule { label: "纯端口服务".into(), match_text: "".into(), port: "9222".into(), ip_filter: String::new() },
            ],
            ..Default::default()
        };
        let calc = |host: &str, url: &str, ctx: &str| {
            compose_channel_base_url_ctx(&stack, host, &format!("http://{host}:8080"), url, ctx, "", "", "")
        };
        // 1) 多关键词（逗号分隔 + 中文）命中
        assert_eq!(calc("10.0.0.1", "/order/list", ""), Some("http://10.0.0.1:8912".into()));
        assert_eq!(calc("10.0.0.1", "/api/查询", "库存中心接口"), Some("http://10.0.0.1:8918".into()));
        // 2) 关键词 + IP 同时限定：192.168.1 网段下 order 走 7912（加分优先规则？同命中关键词长度同为 5：普通 order 规则 20005，IP 专属规则 20005 —— 后者排数组靠后，需让命中 IP 过滤的分数更高）
        assert_eq!(calc("192.168.1.20", "/order/list", ""), Some("http://192.168.1.20:7912".into()));
        // 3) 非限定网段不受 SIT 专属规则影响
        assert_eq!(calc("10.0.0.1", "/order/list", ""), Some("http://10.0.0.1:8912".into()));
        // 4) URL 原有端口识别服务：没有关键词但端口是 8918 → 命中服务B；9222 命中纯端口规则
        assert_eq!(calc("10.0.0.1", "http://10.1.7.20:8918/api/query", ""), Some("http://10.0.0.1:8918".into()));
        assert_eq!(calc("10.0.0.1", "http://10.1.7.20:9222/api/query", ""), Some("http://10.0.0.1:9222".into()));
        // 5) 都没中 → 兜底端口 7000；边车只填数字端口自动用当前环境 IP
        assert_eq!(calc("10.0.0.1", "/health", ""), Some("http://10.0.0.1:7000".into()));
        assert_eq!(compose_channel_base_url_ctx(&stack, "10.0.0.1", "http://10.0.0.1:8080", "/stock/list", "", "", "", ""), Some("http://10.0.0.1:8918".into()));
        let sc_stack = EnvStack { route_id: "sidecar".into(), ..stack.clone() };
        assert_eq!(compose_channel_base_url(&sc_stack, "10.0.0.1", "http://10.0.0.1:8080", "/stock/list", "", "", ""), Some("http://10.0.0.1:15001".into()));
    }

    #[test]
    fn service_label_used_as_fallback_keyword_when_match_text_empty() {
        // 复现用户截图场景：只填了服务名称 dlp / sfp / base-service 和各自端口，关键词留空
        let stack = EnvStack {
            route_id: "direct".into(),
            host_compose: true,
            gateway_port: "8905".into(),
            default_direct_port: "8912".into(),
            service_ports: vec![
                ServicePortRule { label: "dlp".into(), match_text: "".into(), port: "8912".into(), ip_filter: String::new() },
                ServicePortRule { label: "sfp".into(), match_text: "".into(), port: "8907".into(), ip_filter: String::new() },
                ServicePortRule { label: "base-service".into(), match_text: "".into(), port: "8918".into(), ip_filter: String::new() },
            ],
            ..Default::default()
        };
        let calc = |url: &str, ctx: &str| compose_channel_base_url_ctx(&stack, "12.99.21.5", "http://12.99.21.5:8080", url, ctx, "", "", "");
        assert_eq!(calc("/dlp/list", ""), Some("http://12.99.21.5:8912".into()));
        assert_eq!(calc("/sfp/query", ""), Some("http://12.99.21.5:8907".into()));
        assert_eq!(calc("/base-service/user", ""), Some("http://12.99.21.5:8918".into()));
        assert_eq!(calc("/api/items", "sfp 接口查询"), Some("http://12.99.21.5:8907".into()), "接口名/目录名命中服务名也算");
        assert_eq!(calc("/unrelated", ""), Some("http://12.99.21.5:8912".into()), "都没命中走兜底 8912");
        // 显式 matchText 仍优先于其他规则的 label 关键词
        let stack2 = EnvStack {
            service_ports: vec![
                ServicePortRule { label: "主服务".into(), match_text: "special".into(), port: "9001".into(), ip_filter: String::new() },
                ServicePortRule { label: "special-admin".into(), match_text: "".into(), port: "9002".into(), ip_filter: String::new() },
            ],
            ..stack.clone()
        };
        assert_eq!(
            compose_channel_base_url_ctx(&stack2, "12.99.21.5", "http://12.99.21.5:8080", "/special/path", "", "", "", ""),
            Some("http://12.99.21.5:9001".into())
        );
    }
}
