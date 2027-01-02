//! 接口变更记录：保存 / 删除 / 移动接口时记录字段级差异，支持按接口或项目查询。
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{PulseError, PulseResult};
use crate::models::{ApiDesignParams, ApiSpec, BodyField, KV};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct InterfaceChangeField {
    pub field: String,
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InterfaceChange {
    pub id: String,
    pub project_id: String,
    pub interface_id: String,
    pub interface_name: String,
    /// create | update | delete
    pub action: String,
    pub summary: String,
    pub fields: Vec<InterfaceChangeField>,
    pub created_at: i64,
}

fn clip(raw: &str, max: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max).collect();
    out.push_str("…（已截断）");
    out
}

/// 敏感键名：变更记录里必须脱敏，避免把 Token / Cookie / 密码写进历史库。
fn sensitive_key(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase();
    ["authorization", "cookie", "token", "secret", "password", "passwd", "api-key", "apikey", "x-api-key", "session"]
        .iter()
        .any(|p| k.contains(p))
}

fn format_kv_list(rows: &[KV]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .filter(|k| k.enabled && !k.key.trim().is_empty())
        .map(|kv| {
            let val = if kv.secret || sensitive_key(&kv.key) { "******".to_string() } else { kv.value.clone() };
            format!("{}={}", kv.key.trim(), val)
        })
        .collect();
    clip(&lines.join("\n"), 1200)
}

fn format_body_fields(rows: &[BodyField]) -> String {
    let lines: Vec<String> = rows
        .iter()
        .filter(|f| f.enabled && !f.key.trim().is_empty())
        .map(|f| {
            if f.kind == "file" {
                format!("{}=<文件 {} 个>", f.key.trim(), f.files.len())
            } else {
                format!("{}={}", f.key.trim(), f.value)
            }
        })
        .collect();
    clip(&lines.join("\n"), 1200)
}

/// 认证只记录方式与「配置已修改」，绝不输出密钥 / 密码 / Token 原文。
fn auth_summary(auth: &crate::models::AuthConfig) -> String {
    match auth.kind.trim() {
        "" | "none" => "无认证".into(),
        "bearer" => "Bearer Token".into(),
        "basic" => "Basic Auth".into(),
        "apiKey" => "API Key".into(),
        "digest" => "Digest Auth".into(),
        "oauth2" => "OAuth 2.0".into(),
        "hmac" => "HMAC 签名".into(),
        "jwt" => "JWT 自动签发".into(),
        other => format!("自定义认证（{other}）"),
    }
}

fn design_summary(dp: &ApiDesignParams) -> String {
    let count = |list: &[crate::models::ApiDesignParam]| list.iter().filter(|p| !p.key.trim().is_empty()).count();
    let mut parts = vec![
        format!("Query {} 项", count(&dp.query)),
        format!("Header {} 项", count(&dp.headers)),
        format!("Path {} 项", count(&dp.path)),
    ];
    if !dp.body_schema.trim().is_empty() {
        parts.push("Body 字段结构：已配置".into());
    }
    if !dp.base_url_override.trim().is_empty() {
        parts.push(format!("前置 URL 覆盖：{}", dp.base_url_override.trim()));
    }
    parts.join("，")
}

fn folder_label(conn: &Connection, folder_id: Option<&str>) -> String {
    match folder_id.map(str::trim).filter(|s| !s.is_empty()) {
        None => "项目根目录".to_string(),
        Some(id) => conn
            .query_row("SELECT name FROM folders WHERE id = ?1", params![id], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .map(|n| if n.trim().is_empty() { format!("目录 {id}") } else { n })
            .unwrap_or_else(|| format!("目录 {id}")),
    }
}

fn fmt_timeout(v: Option<i64>) -> String {
    match v {
        None => "跟随全局".into(),
        Some(0) => "不限制".into(),
        Some(ms) => format!("{ms} ms"),
    }
}

fn fmt_opt_bool(v: Option<bool>) -> String {
    match v {
        None => "跟随全局".into(),
        Some(true) => "开启".into(),
        Some(false) => "关闭".into(),
    }
}

fn push_diff(out: &mut Vec<InterfaceChangeField>, field: &str, label: &str, before: String, after: String) {
    if before != after {
        out.push(InterfaceChangeField { field: field.into(), label: label.into(), before, after });
    }
}

/// 对比保存前后的接口，只输出真正变化的字段；忽略 updated_at 等运行时元数据。
fn diff_interface(conn: &Connection, before: &ApiSpec, after: &ApiSpec) -> Vec<InterfaceChangeField> {
    let mut out = Vec::new();
    push_diff(&mut out, "name", "接口名称", before.name.clone(), after.name.clone());
    push_diff(&mut out, "method", "请求方法", before.method.clone(), after.method.clone());
    push_diff(&mut out, "url", "请求路径", before.url.clone(), after.url.clone());
    push_diff(
        &mut out,
        "folderId",
        "所属目录",
        folder_label(conn, before.folder_id.as_deref()),
        folder_label(conn, after.folder_id.as_deref()),
    );
    push_diff(&mut out, "status", "接口状态", before.status.clone(), after.status.clone());
    push_diff(&mut out, "owner", "负责人", before.owner.clone(), after.owner.clone());
    push_diff(&mut out, "tags", "标签", before.tags.join("、"), after.tags.join("、"));
    push_diff(&mut out, "description", "接口说明", clip(&before.description, 800), clip(&after.description, 800));
    push_diff(&mut out, "bodyType", "请求体类型", before.body_type.clone(), after.body_type.clone());
    push_diff(&mut out, "bodyRawLang", "Body 格式", before.body_raw_lang.clone(), after.body_raw_lang.clone());
    push_diff(&mut out, "body", "请求体内容", clip(&before.body, 1200), clip(&after.body, 1200));
    push_diff(
        &mut out,
        "bodyFields",
        "表单字段",
        format_body_fields(&before.body_fields),
        format_body_fields(&after.body_fields),
    );
    push_diff(&mut out, "bodyFile", "二进制文件", before.body_file.clone(), after.body_file.clone());
    push_diff(
        &mut out,
        "graphqlVariables",
        "GraphQL 变量",
        clip(&before.graphql_variables, 600),
        clip(&after.graphql_variables, 600),
    );
    push_diff(&mut out, "params", "查询参数", format_kv_list(&before.params), format_kv_list(&after.params));
    push_diff(&mut out, "headers", "请求头", format_kv_list(&before.headers), format_kv_list(&after.headers));
    if serde_json::to_string(&before.auth).unwrap_or_default() != serde_json::to_string(&after.auth).unwrap_or_default() {
        let b = auth_summary(&before.auth);
        let a = auth_summary(&after.auth);
        let (bt, at) = if b == a { (format!("{b}（配置已修改）"), format!("{a}（配置已修改）")) } else { (b, a) };
        out.push(InterfaceChangeField { field: "auth".into(), label: "认证方式".into(), before: bt, after: at });
    }
    if serde_json::to_string(&before.design_params).unwrap_or_default()
        != serde_json::to_string(&after.design_params).unwrap_or_default()
    {
        out.push(InterfaceChangeField {
            field: "designParams".into(),
            label: "接口设计参数".into(),
            before: design_summary(&before.design_params),
            after: design_summary(&after.design_params),
        });
    }
    push_diff(
        &mut out,
        "reqTimeoutMs",
        "请求超时",
        fmt_timeout(before.req_timeout_ms),
        fmt_timeout(after.req_timeout_ms),
    );
    push_diff(
        &mut out,
        "reqFollowRedirects",
        "跟随重定向",
        fmt_opt_bool(before.req_follow_redirects),
        fmt_opt_bool(after.req_follow_redirects),
    );
    push_diff(
        &mut out,
        "reqSslVerify",
        "SSL 校验",
        fmt_opt_bool(before.req_ssl_verify),
        fmt_opt_bool(after.req_ssl_verify),
    );
    out
}

fn insert_change(
    conn: &Connection,
    project_id: &str,
    interface_id: &str,
    interface_name: &str,
    action: &str,
    summary: &str,
    fields: &[InterfaceChangeField],
    now: i64,
) -> PulseResult<()> {
    let detail = serde_json::to_string(fields).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO interface_changes (id, project_id, interface_id, interface_name, action, summary, detail_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![Uuid::new_v4().to_string(), project_id, interface_id, interface_name, action, summary, detail, now],
    )?;
    Ok(())
}

/// 接口保存后记录：before 为 None 视为新建；无字段变化时不产生噪音记录。
pub fn record_interface_saved(conn: &Connection, before: Option<&ApiSpec>, after: &ApiSpec, now: i64) -> PulseResult<()> {
    match before {
        None => {
            let summary = format!(
                "新建接口：{} {}",
                after.method,
                if after.url.trim().is_empty() { "（未填路径）" } else { after.url.trim() }
            );
            insert_change(conn, &after.project_id, &after.id, &after.name, "create", &summary, &[], now)
        }
        Some(old) => {
            let fields = diff_interface(conn, old, after);
            if fields.is_empty() {
                return Ok(());
            }
            let summary = format!("修改了：{}", fields.iter().map(|f| f.label.as_str()).collect::<Vec<_>>().join("、"));
            insert_change(conn, &after.project_id, &after.id, &after.name, "update", &summary, &fields, now)
        }
    }
}

pub fn record_interface_deleted(conn: &Connection, before: &ApiSpec, now: i64) -> PulseResult<()> {
    let summary = format!(
        "删除接口：{} {}（{}）",
        before.method,
        if before.url.trim().is_empty() { "（未填路径）" } else { before.url.trim() },
        before.name
    );
    insert_change(conn, &before.project_id, &before.id, &before.name, "delete", &summary, &[], now)
}

pub fn record_interface_moved(conn: &Connection, before: &ApiSpec, new_folder_id: Option<&str>, now: i64) -> PulseResult<()> {
    let before_label = folder_label(conn, before.folder_id.as_deref());
    let after_label = folder_label(conn, new_folder_id);
    if before_label == after_label {
        return Ok(());
    }
    let fields = vec![InterfaceChangeField {
        field: "folderId".into(),
        label: "所属目录".into(),
        before: before_label,
        after: after_label,
    }];
    insert_change(conn, &before.project_id, &before.id, &before.name, "update", "修改了：所属目录", &fields, now)
}

fn row_to_change(row: &Row<'_>) -> rusqlite::Result<InterfaceChange> {
    let detail_raw: String = row.get(6)?;
    Ok(InterfaceChange {
        id: row.get(0)?,
        project_id: row.get(1)?,
        interface_id: row.get(2)?,
        interface_name: row.get(3)?,
        action: row.get(4)?,
        summary: row.get(5)?,
        fields: serde_json::from_str(&detail_raw).unwrap_or_default(),
        created_at: row.get(7)?,
    })
}

pub fn list_changes(
    conn: &Connection,
    project_id: &str,
    interface_id: Option<&str>,
    limit: u32,
) -> PulseResult<Vec<InterfaceChange>> {
    let limit = limit.clamp(1, 500) as i64;
    let pid = project_id.trim();
    let mut out = Vec::new();
    match interface_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(iid) => {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, interface_id, interface_name, action, summary, detail_json, created_at
                 FROM interface_changes WHERE project_id = ?1 AND interface_id = ?2
                 ORDER BY created_at DESC, rowid DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![pid, iid, limit], row_to_change)?;
            for r in rows {
                out.push(r?);
            }
        }
        None => {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, interface_id, interface_name, action, summary, detail_json, created_at
                 FROM interface_changes WHERE project_id = ?1
                 ORDER BY created_at DESC, rowid DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pid, limit], row_to_change)?;
            for r in rows {
                out.push(r?);
            }
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn list_interface_changes(
    state: tauri::State<'_, AppState>,
    project_id: String,
    interface_id: Option<String>,
    limit: Option<u32>,
) -> PulseResult<Vec<InterfaceChange>> {
    if project_id.trim().is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    let conn = state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))?;
    list_changes(&conn, &project_id, interface_id.as_deref(), limit.unwrap_or(100))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Project;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::init(&conn).unwrap();
        for pid in ["p1", "p2"] {
            crate::db::insert_project(
                &conn,
                &Project {
                    id: pid.into(),
                    name: pid.into(),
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

    fn spec(id: &str, project_id: &str) -> ApiSpec {
        ApiSpec {
            id: id.into(),
            project_id: project_id.into(),
            folder_id: None,
            name: "下单".into(),
            method: "POST".into(),
            url: "/order/create".into(),
            params: Vec::new(),
            headers: Vec::new(),
            auth: Default::default(),
            body_type: "raw".into(),
            body: r#"{"amount":1}"#.into(),
            body_raw_lang: "json".into(),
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
            design_params: Default::default(),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn records_create_update_delete_and_masks_secrets() {
        let conn = setup();
        let mut s = spec("i1", "p1");
        record_interface_saved(&conn, None, &s, 100).unwrap();
        let rows = list_changes(&conn, "p1", Some("i1"), 50).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "create");
        assert!(rows[0].summary.contains("POST /order/create"));

        // 无变化保存不产生记录
        record_interface_saved(&conn, Some(&s), &s, 110).unwrap();
        assert_eq!(list_changes(&conn, "p1", Some("i1"), 50).unwrap().len(), 1);

        // 修改名称、URL、认证与敏感请求头
        let before = s.clone();
        s.name = "创建订单".into();
        s.url = "/order/v2/create".into();
        s.auth.kind = "bearer".into();
        s.auth.token = "secret-token-value".into();
        s.headers = vec![KV::pair("Authorization", "Bearer secret-token-value"), KV::pair("X-Trace-Id", "abc")];
        record_interface_saved(&conn, Some(&before), &s, 200).unwrap();
        let rows = list_changes(&conn, "p1", Some("i1"), 50).unwrap();
        assert_eq!(rows.len(), 2);
        let latest = &rows[0];
        assert_eq!(latest.action, "update");
        assert_eq!(latest.interface_name, "创建订单");
        assert!(latest.summary.contains("接口名称") && latest.summary.contains("请求路径") && latest.summary.contains("认证方式"));
        let auth = latest.fields.iter().find(|f| f.field == "auth").unwrap();
        assert!(auth.after.contains("Bearer Token"));
        assert!(!serde_json::to_string(&latest.fields).unwrap().contains("secret-token-value"));
        let headers = latest.fields.iter().find(|f| f.field == "headers").unwrap();
        assert!(headers.after.contains("Authorization=******"));
        assert!(headers.after.contains("X-Trace-Id=abc"));

        // 删除记录保留接口名，并且按项目隔离
        record_interface_deleted(&conn, &s, 300).unwrap();
        let rows = list_changes(&conn, "p1", None, 50).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].action, "delete");
        assert!(rows[0].summary.contains("删除接口"));
        assert!(list_changes(&conn, "p2", None, 50).unwrap().is_empty());
    }

    #[test]
    fn records_folder_move_and_design_param_changes() {
        let conn = setup();
        let mut s = spec("i2", "p1");
        record_interface_saved(&conn, None, &s, 100).unwrap();
        let before = s.clone();
        s.design_params.base_url_override = "https://sit.example.com".into();
        s.req_timeout_ms = Some(5000);
        record_interface_saved(&conn, Some(&before), &s, 200).unwrap();
        let latest = &list_changes(&conn, "p1", Some("i2"), 10).unwrap()[0];
        assert!(latest.fields.iter().any(|f| f.field == "reqTimeoutMs" && f.after == "5000 ms"));
        assert!(latest.fields.iter().any(|f| f.field == "designParams" && f.after.contains("前置 URL 覆盖")));

        let before_move = s.clone();
        record_interface_moved(&conn, &before_move, None, 300).unwrap();
        // 未实际变化不记录（同样为根目录）
        assert_eq!(list_changes(&conn, "p1", Some("i2"), 10).unwrap().len(), 2);
    }
}
