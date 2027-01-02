//! Phase C: 数据模型（JSON Schema）、公共响应与接口响应示例的持久化。
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DataModel {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    /// JSON Schema 文本
    pub schema_json: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CommonResponse {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status_code: i64,
    pub content_type: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ResponseExample {
    pub id: String,
    pub project_id: String,
    pub interface_id: String,
    pub name: String,
    pub status_code: i64,
    pub content_type: String,
    pub body: String,
    #[serde(default)]
    pub schema_json: String,
    /// 引用的公共响应 ID（非空时状态码 / Content-Type / 报文随公共响应自动同步）
    #[serde(default)]
    pub common_ref: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CommonResponseRefItem {
    pub example_id: String,
    pub interface_id: String,
    pub interface_name: String,
    pub example_name: String,
}

const DEFAULT_CONTENT_TYPE: &str = "application/json";

fn validate_name(raw: &str) -> PulseResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(PulseError::BadInput("名称不能为空".into()));
    }
    Ok(name.to_string())
}

fn validate_project_id(raw: &str) -> PulseResult<String> {
    let pid = raw.trim();
    if pid.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    Ok(pid.to_string())
}

fn validate_status_code(code: i64) -> PulseResult<i64> {
    if !(1..=599).contains(&code) {
        return Err(PulseError::BadInput("状态码必须在 1 到 599 之间".into()));
    }
    Ok(code)
}

fn normalize_content_type(raw: &str) -> String {
    let ct = raw.trim();
    if ct.is_empty() {
        DEFAULT_CONTENT_TYPE.to_string()
    } else {
        ct.to_string()
    }
}

fn new_id(raw: &str) -> String {
    let id = raw.trim();
    if id.is_empty() {
        Uuid::new_v4().to_string()
    } else {
        id.to_string()
    }
}

// ---------- 数据模型 ----------

const MODEL_SELECT: &str =
    "SELECT id, project_id, name, description, schema_json, created_at, updated_at FROM data_models ";

fn row_to_model(row: &Row<'_>) -> rusqlite::Result<DataModel> {
    Ok(DataModel {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        schema_json: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

pub fn list_data_models(conn: &Connection, project_id: &str) -> PulseResult<Vec<DataModel>> {
    let sql = format!(
        "{MODEL_SELECT} WHERE project_id = ?1 ORDER BY updated_at DESC, created_at DESC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id.trim()], row_to_model)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn save_data_model(conn: &Connection, model: DataModel, now: i64) -> PulseResult<DataModel> {
    let project_id = validate_project_id(&model.project_id)?;
    let name = validate_name(&model.name)?;
    let mut schema_json = model.schema_json.trim().to_string();
    if schema_json.is_empty() {
        schema_json = "{}".into();
    }
    let description = model.description.trim().to_string();
    let id = new_id(&model.id);
    let old_created: Option<i64> = conn
        .query_row("SELECT created_at FROM data_models WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
    let created_at = old_created.unwrap_or(now);
    conn.execute(
        "INSERT INTO data_models (id, project_id, name, description, schema_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           name = excluded.name,
           description = excluded.description,
           schema_json = excluded.schema_json,
           updated_at = excluded.updated_at",
        params![id, project_id, name, description, schema_json, created_at, now],
    )?;
    let saved = DataModel { id, project_id, name, description, schema_json, created_at, updated_at: now };
    // 级联同步：所有通过 $ref（x-pulse-model-ref）绑定该模型的接口请求结构与参考响应一并更新
    sync_model_cascade(conn, &saved, now)?;
    Ok(saved)
}

pub fn delete_data_model(conn: &Connection, id: &str) -> PulseResult<()> {
    // 删除前解除绑定引用，保留本地字段快照，避免引用方留下悬空 $ref 标记
    strip_model_ref_everywhere(conn, id.trim())?;
    conn.execute("DELETE FROM data_models WHERE id = ?1", params![id])?;
    Ok(())
}

// ===================== 数据模型 $ref 引用绑定与级联同步 =====================

/// 根级扩展键：记录绑定的数据模型 id（JSON Schema 标准允许 x- 扩展注解，校验与示例生成均会忽略）。
pub const MODEL_REF_KEY: &str = "x-pulse-model-ref";
pub const MODEL_REF_NAME_KEY: &str = "x-pulse-model-name";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelReferenceItem {
    /// "requestBody" 接口设计请求体结构 | "responseExample" 接口参考响应结构
    pub kind: String,
    pub interface_id: String,
    pub interface_name: String,
    pub example_id: String,
    pub name: String,
    /// 标准 OpenAPI 风格的引用 URI（如 #/components/schemas/UserDTO）
    pub ref_uri: String,
}

fn pointer_escape(seg: &str) -> String {
    seg.replace('~', "~0").replace('/', "~1")
}

pub fn model_ref_uri(model_name: &str) -> String {
    format!("#/components/schemas/{}", pointer_escape(model_name.trim()))
}

fn schema_model_ref_id(schema_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(schema_text).ok()?;
    v.get(MODEL_REF_KEY)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn strip_model_ref_text(schema_text: &str) -> String {
    if schema_model_ref_id(schema_text).is_none() {
        return schema_text.to_string();
    }
    if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(schema_text) {
        if let Some(obj) = v.as_object_mut() {
            obj.remove(MODEL_REF_KEY);
            obj.remove(MODEL_REF_NAME_KEY);
        }
        return serde_json::to_string_pretty(&v).unwrap_or_else(|_| schema_text.to_string());
    }
    schema_text.to_string()
}

fn strip_model_ref_everywhere(conn: &Connection, model_id: &str) -> PulseResult<()> {
    if model_id.is_empty() {
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp_millis();
    let mut specs = Vec::new();
    for row in conn.prepare("SELECT DISTINCT project_id FROM interfaces")?.query_map([], |r| r.get::<_, String>(0))? {
        let pid = row?;
        specs.extend(db::list_interfaces(conn, &pid)?);
    }
    for mut spec in specs {
        let bs = spec.design_params.body_schema.clone();
        if schema_model_ref_id(&bs).as_deref() == Some(model_id) {
            spec.design_params.body_schema = strip_model_ref_text(&bs);
            db::upsert_interface(conn, &mut spec)?;
        }
    }
    let mut stmt = conn.prepare("SELECT id, schema_json FROM response_examples")?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (ex_id, schema_text) in rows {
        if schema_model_ref_id(&schema_text).as_deref() == Some(model_id) {
            let next = strip_model_ref_text(&schema_text);
            conn.execute(
                "UPDATE response_examples SET schema_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![next, now, ex_id],
            )?;
        }
    }
    Ok(())
}

fn merge_bound_node(local: Option<&serde_json::Value>, incoming: &serde_json::Value, depth: usize) -> serde_json::Value {
    if depth > 32 {
        return incoming.clone();
    }
    let mut out = incoming.clone();
    let Some(out_obj) = out.as_object_mut() else { return out };
    if let Some(local_obj) = local.and_then(|l| l.as_object()) {
        let missing_desc = out_obj.get("description").and_then(|d| d.as_str()).unwrap_or("").trim().is_empty();
        if missing_desc {
            if let Some(d) = local_obj.get("description").and_then(|d| d.as_str()).filter(|s| !s.trim().is_empty()) {
                out_obj.insert("description".to_string(), serde_json::json!(d));
            }
        }
        if !out_obj.contains_key("title") {
            if let Some(t) = local_obj.get("title") {
                out_obj.insert("title".to_string(), t.clone());
            }
        }
        if !out_obj.contains_key("example") {
            if let Some(ex) = local_obj.get("example") {
                out_obj.insert("example".to_string(), ex.clone());
            }
        }
    }
    if let Some(props) = out_obj.get_mut("properties").and_then(|p| p.as_object_mut()) {
        let local_props = local.and_then(|l| l.get("properties")).and_then(|p| p.as_object());
        for (k, child) in props.iter_mut() {
            let next = merge_bound_node(local_props.and_then(|m| m.get(k)), child, depth + 1);
            *child = next;
        }
    }
    if let Some(items) = out_obj.get_mut("items") {
        let next = merge_bound_node(local.and_then(|l| l.get("items")), items, depth + 1);
        *items = next;
    }
    out
}

fn build_bound_schema_text(model: &DataModel, existing_schema_text: &str) -> String {
    let model_v: serde_json::Value = serde_json::from_str(&model.schema_json).unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}));
    let local_v: Option<serde_json::Value> = serde_json::from_str(existing_schema_text).ok();
    let mut merged = merge_bound_node(local_v.as_ref(), &model_v, 0);
    if let Some(obj) = merged.as_object_mut() {
        obj.insert(MODEL_REF_KEY.to_string(), serde_json::json!(model.id));
        obj.insert(MODEL_REF_NAME_KEY.to_string(), serde_json::json!(model.name));
    }
    serde_json::to_string_pretty(&merged).unwrap_or_else(|_| model.schema_json.clone())
}

/// 将模型新增字段的示例值补进运行 Body JSON（已有字段值保留，不覆盖用户改过的报文值）。
fn merge_missing_sample_fields(existing_body: &str, model: &DataModel) -> String {
    let Ok(mut body_v) = serde_json::from_str::<serde_json::Value>(existing_body) else { return existing_body.to_string() };
    let Some(body_obj) = body_v.as_object_mut() else { return existing_body.to_string() };
    let Ok(model_v) = serde_json::from_str::<serde_json::Value>(&model.schema_json) else { return existing_body.to_string() };
    let props = model_v.get("properties").and_then(|p| p.as_object());
    let Some(props) = props else { return existing_body.to_string() };
    let mut changed = false;
    for (k, prop) in props {
        if !body_obj.contains_key(k) {
            if let Some(sample) = crate::importexport::schema_example_value(&model_v, prop, 0, &mut Vec::new()) {
                body_obj.insert(k.clone(), sample);
                changed = true;
            }
        }
    }
    if changed {
        serde_json::to_string_pretty(&body_v).unwrap_or_else(|_| existing_body.to_string())
    } else {
        existing_body.to_string()
    }
}

fn sync_model_cascade(conn: &Connection, model: &DataModel, now: i64) -> PulseResult<()> {
    let specs = db::list_interfaces(conn, &model.project_id)?;
    for mut spec in specs {
        let bs = spec.design_params.body_schema.clone();
        if schema_model_ref_id(&bs).as_deref() != Some(model.id.as_str()) {
            continue;
        }
        spec.design_params.body_schema = build_bound_schema_text(model, &bs);
        if matches!(spec.body_type.as_str(), "raw" | "json") {
            spec.body = merge_missing_sample_fields(&spec.body, model);
        }
        spec.updated_at = now;
        db::upsert_interface(conn, &mut spec)?;
    }

    let mut stmt = conn.prepare("SELECT id, schema_json, body FROM response_examples WHERE project_id = ?1")?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map(params![model.project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    for (ex_id, schema_text, old_body) in rows {
        if schema_model_ref_id(&schema_text).as_deref() != Some(model.id.as_str()) {
            continue;
        }
        let next_schema = build_bound_schema_text(model, &schema_text);
        let next_body = serde_json::from_str::<serde_json::Value>(&model.schema_json)
            .ok()
            .and_then(|root| crate::importexport::schema_example_value(&root, &root, 0, &mut Vec::new()))
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .unwrap_or(old_body);
        conn.execute(
            "UPDATE response_examples SET schema_json = ?1, body = ?2, updated_at = ?3 WHERE id = ?4",
            params![next_schema, next_body, now, ex_id],
        )?;
    }
    Ok(())
}

pub fn list_model_references(conn: &Connection, project_id: &str, model_id: &str) -> PulseResult<Vec<ModelReferenceItem>> {
    let model_name: String = conn
        .query_row("SELECT name FROM data_models WHERE id = ?1", params![model_id.trim()], |r| r.get(0))
        .optional()?
        .unwrap_or_else(|| "数据模型".to_string());
    let ref_uri = model_ref_uri(&model_name);
    let mut out = Vec::new();
    for spec in db::list_interfaces(conn, project_id)? {
        if schema_model_ref_id(&spec.design_params.body_schema).as_deref() == Some(model_id.trim()) {
            out.push(ModelReferenceItem {
                kind: "requestBody".into(),
                interface_id: spec.id.clone(),
                interface_name: spec.name.clone(),
                example_id: String::new(),
                name: format!("{} · 请求 Body", spec.name),
                ref_uri: ref_uri.clone(),
            });
        }
    }
    let mut stmt = conn.prepare(
        "SELECT re.id, re.interface_id, re.name, re.schema_json, COALESCE(i.name, '') \
         FROM response_examples re LEFT JOIN interfaces i ON i.id = re.interface_id \
         WHERE re.project_id = ?1 ORDER BY re.updated_at DESC",
    )?;
    let rows: Vec<(String, String, String, String, String)> = stmt
        .query_map(params![project_id.trim()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (ex_id, iface_id, ex_name, schema_text, iface_name) in rows {
        if schema_model_ref_id(&schema_text).as_deref() == Some(model_id.trim()) {
            out.push(ModelReferenceItem {
                kind: "responseExample".into(),
                interface_id: iface_id,
                interface_name: iface_name,
                example_id: ex_id,
                name: format!("参考响应 · {}", if ex_name.trim().is_empty() { "未命名" } else { ex_name.trim() }),
                ref_uri: ref_uri.clone(),
            });
        }
    }
    Ok(out)
}

// ---------- 公共响应 ----------

const COMMON_RESP_SELECT: &str =
    "SELECT id, project_id, name, status_code, content_type, body, created_at, updated_at FROM common_responses ";

fn row_to_common_response(row: &Row<'_>) -> rusqlite::Result<CommonResponse> {
    Ok(CommonResponse {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        status_code: row.get(3)?,
        content_type: row.get(4)?,
        body: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

pub fn list_common_responses(conn: &Connection, project_id: &str) -> PulseResult<Vec<CommonResponse>> {
    let sql = format!(
        "{COMMON_RESP_SELECT} WHERE project_id = ?1 ORDER BY updated_at DESC, created_at DESC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id.trim()], row_to_common_response)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_common_response(conn: &Connection, id: &str) -> PulseResult<CommonResponse> {
    let sql = format!("{COMMON_RESP_SELECT} WHERE id = ?1");
    conn.query_row(&sql, params![id.trim()], row_to_common_response)
        .map_err(|_| PulseError::NotFound(format!("公共响应不存在：{id}")))
}

pub fn save_common_response(conn: &Connection, resp: CommonResponse, now: i64) -> PulseResult<CommonResponse> {
    let project_id = validate_project_id(&resp.project_id)?;
    let name = validate_name(&resp.name)?;
    let status_code = validate_status_code(resp.status_code)?;
    let content_type = normalize_content_type(&resp.content_type);
    let body = resp.body;
    let id = new_id(&resp.id);
    let old_created: Option<i64> = conn
        .query_row("SELECT created_at FROM common_responses WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
    let created_at = old_created.unwrap_or(now);
    conn.execute(
        "INSERT INTO common_responses (id, project_id, name, status_code, content_type, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           name = excluded.name,
           status_code = excluded.status_code,
           content_type = excluded.content_type,
           body = excluded.body,
           updated_at = excluded.updated_at",
        params![&id, &project_id, &name, status_code, &content_type, &body, created_at, now],
    )?;
    // 级联同步：引用该公共响应的参考响应更新状态码 / Content-Type / 报文；
    // 旧字段结构可能已与新报文不一致，清空后可在界面重新由报文生成。
    conn.execute(
        "UPDATE response_examples SET status_code = ?1, content_type = ?2, body = ?3, schema_json = '', updated_at = ?4
         WHERE common_ref = ?5 AND project_id = ?6",
        params![status_code, &content_type, &body, now, &id, &project_id],
    )?;
    Ok(CommonResponse { id, project_id, name, status_code, content_type, body, created_at, updated_at: now })
}

pub fn delete_common_response(conn: &Connection, id: &str) -> PulseResult<()> {
    // 删除前解除引用并保留当前报文快照，避免引用方内容突然丢失
    let now = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "UPDATE response_examples SET common_ref = '', updated_at = ?1 WHERE common_ref = ?2",
        params![now, id.trim()],
    )?;
    conn.execute("DELETE FROM common_responses WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn list_common_response_refs(conn: &Connection, project_id: &str, common_id: &str) -> PulseResult<Vec<CommonResponseRefItem>> {
    let mut stmt = conn.prepare(
        "SELECT re.id, re.interface_id, COALESCE(i.name, ''), re.name
         FROM response_examples re LEFT JOIN interfaces i ON i.id = re.interface_id
         WHERE re.project_id = ?1 AND re.common_ref = ?2
         ORDER BY i.name COLLATE NOCASE ASC, re.created_at ASC",
    )?;
    let rows = stmt.query_map(params![project_id.trim(), common_id.trim()], |r| {
        Ok(CommonResponseRefItem {
            example_id: r.get(0)?,
            interface_id: r.get(1)?,
            interface_name: r.get(2)?,
            example_name: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

// ---------- 响应示例 ----------

const EXAMPLE_SELECT: &str =
    "SELECT id, project_id, interface_id, name, status_code, content_type, body, created_at, updated_at, schema_json, common_ref FROM response_examples ";

fn row_to_example(row: &Row<'_>) -> rusqlite::Result<ResponseExample> {
    Ok(ResponseExample {
        id: row.get(0)?,
        project_id: row.get(1)?,
        interface_id: row.get(2)?,
        name: row.get(3)?,
        status_code: row.get(4)?,
        content_type: row.get(5)?,
        body: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        schema_json: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
        common_ref: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
    })
}

pub fn list_response_examples(conn: &Connection, interface_id: &str) -> PulseResult<Vec<ResponseExample>> {
    let sql = format!(
        "{EXAMPLE_SELECT} WHERE interface_id = ?1 ORDER BY created_at ASC, rowid ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![interface_id.trim()], row_to_example)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn save_response_example(conn: &Connection, example: ResponseExample, now: i64) -> PulseResult<ResponseExample> {
    let interface_id = example.interface_id.trim().to_string();
    if interface_id.is_empty() {
        return Err(PulseError::BadInput("接口 ID 不能为空".into()));
    }
    // 接口不存在时返回 NotFound；project_id 始终跟随接口所属项目
    let interface = db::get_interface(conn, &interface_id)?;
    let project_id = interface.project_id;
    let name = validate_name(&example.name)?;
    let common_ref = example.common_ref.trim().to_string();
    // 绑定公共响应时，状态码 / Content-Type / 报文以公共响应为准，避免本地与引用源不一致
    let (status_code, content_type, body) = if common_ref.is_empty() {
        (
            validate_status_code(example.status_code)?,
            normalize_content_type(&example.content_type),
            example.body,
        )
    } else {
        let common = get_common_response(conn, &common_ref)?;
        if common.project_id != project_id {
            return Err(PulseError::BadInput("公共响应不属于当前项目".into()));
        }
        (common.status_code, common.content_type, common.body)
    };
    let id = new_id(&example.id);
    let old_created: Option<i64> = conn
        .query_row("SELECT created_at FROM response_examples WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
    let created_at = old_created.unwrap_or(now);
    conn.execute(
        "INSERT INTO response_examples (id, project_id, interface_id, name, status_code, content_type, body, created_at, updated_at, schema_json, common_ref)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           interface_id = excluded.interface_id,
           name = excluded.name,
           status_code = excluded.status_code,
           content_type = excluded.content_type,
           body = excluded.body,
           updated_at = excluded.updated_at,
           schema_json = excluded.schema_json,
           common_ref = excluded.common_ref",
        params![&id, &project_id, &interface_id, &name, status_code, &content_type, &body, created_at, now, &example.schema_json, &common_ref],
    )?;
    Ok(ResponseExample {
        id,
        project_id,
        interface_id,
        name,
        status_code,
        content_type,
        body,
        schema_json: example.schema_json,
        common_ref,
        created_at,
        updated_at: now,
    })
}

pub fn delete_response_example(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM response_examples WHERE id = ?1", params![id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApiSpec, Project};

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        for (pid, name) in [("p1", "项目一"), ("p2", "项目二")] {
            db::insert_project(
                &conn,
                &Project {
                    id: pid.into(),
                    name: name.into(),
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

    fn add_interface(conn: &Connection, id: &str, project_id: &str) {
        let mut spec = ApiSpec {
            design_params: Default::default(),
            id: id.into(),
            project_id: project_id.into(),
            name: format!("接口 {id}"),
            method: "GET".into(),
            url: "https://example.com/x".into(),
            body_type: "none".into(),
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
            folder_id: None,
            params: vec![],
            headers: vec![],
            auth: Default::default(),
            body: String::new(),
        };
        db::upsert_interface(conn, &mut spec).unwrap();
    }

    #[test]
    fn data_models_crud_and_validation() {
        let conn = setup();
        let saved = save_data_model(
            &conn,
            DataModel { project_id: "p1".into(), name: " 用户 ".into(), description: " d ".into(), schema_json: "   ".into(), ..Default::default() },
            100,
        )
        .unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(saved.name, "用户");
        assert_eq!(saved.description, "d");
        assert_eq!(saved.schema_json, "{}");
        assert_eq!(saved.created_at, 100);
        assert_eq!(saved.updated_at, 100);

        // 非法 JSON 不强制校验，但空 schema 回落 "{}"
        let raw_schema = save_data_model(
            &conn,
            DataModel { project_id: "p1".into(), name: "Raw".into(), schema_json: "{not-json".into(), ..Default::default() },
            110,
        )
        .unwrap();
        assert_eq!(raw_schema.schema_json, "{not-json");

        // 更新保持 id / created_at
        let updated = save_data_model(
            &conn,
            DataModel { id: saved.id.clone(), project_id: "p1".into(), name: "用户2".into(), schema_json: r#"{"type":"object"}"#.into(), ..Default::default() },
            200,
        )
        .unwrap();
        assert_eq!(updated.id, saved.id);
        assert_eq!(updated.name, "用户2");
        assert_eq!(updated.created_at, 100);
        assert_eq!(updated.updated_at, 200);

        // 列表按 updated_at DESC
        let list = list_data_models(&conn, "p1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, saved.id);
        assert_eq!(list[1].id, raw_schema.id);

        // 名称必填 / 项目必填
        let err = save_data_model(&conn, DataModel { project_id: "p1".into(), name: "  ".into(), ..Default::default() }, 1).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m == "名称不能为空"));
        let err2 = save_data_model(&conn, DataModel { project_id: " ".into(), name: "x".into(), ..Default::default() }, 1).unwrap_err();
        assert!(matches!(err2, PulseError::BadInput(_)));

        delete_data_model(&conn, &saved.id).unwrap();
        assert_eq!(list_data_models(&conn, "p1").unwrap().len(), 1);
        // 项目隔离
        assert!(list_data_models(&conn, "p2").unwrap().is_empty());
    }

    #[test]
    fn common_responses_crud_and_validation() {
        let conn = setup();
        let saved = save_common_response(
            &conn,
            CommonResponse { project_id: "p1".into(), name: " 成功 ".into(), status_code: 200, content_type: "  ".into(), body: r#"{"ok":true}"#.into(), ..Default::default() },
            100,
        )
        .unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(saved.name, "成功");
        assert_eq!(saved.content_type, "application/json");
        assert_eq!(saved.status_code, 200);
        assert_eq!(saved.created_at, 100);

        let second = save_common_response(
            &conn,
            CommonResponse { project_id: "p1".into(), name: "错误".into(), status_code: 404, content_type: "text/plain".into(), body: "not found".into(), ..Default::default() },
            150,
        )
        .unwrap();

        // 更新第一条使 updated_at 更新，应排在前面
        let updated = save_common_response(
            &conn,
            CommonResponse { id: saved.id.clone(), project_id: "p1".into(), name: "成功2".into(), status_code: 201, content_type: "application/json".into(), body: "{}".into(), ..Default::default() },
            200,
        )
        .unwrap();
        assert_eq!(updated.created_at, 100);
        assert_eq!(updated.updated_at, 200);
        let list = list_common_responses(&conn, "p1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, saved.id);
        assert_eq!(list[1].id, second.id);

        // 状态码 1..=599
        for bad in [0, 600, -1] {
            let err = save_common_response(
                &conn,
                CommonResponse { project_id: "p1".into(), name: "x".into(), status_code: bad, ..Default::default() },
                1,
            )
            .unwrap_err();
            assert!(matches!(err, PulseError::BadInput(_)), "code {bad} should fail");
        }
        let empty_name = save_common_response(&conn, CommonResponse { project_id: "p1".into(), status_code: 200, ..Default::default() }, 1);
        assert!(matches!(empty_name, Err(PulseError::BadInput(ref m)) if m == "名称不能为空"));

        delete_common_response(&conn, &saved.id).unwrap();
        assert_eq!(list_common_responses(&conn, "p1").unwrap().len(), 1);
    }

    #[test]
    fn response_examples_crud_isolation_and_cascade() {
        let conn = setup();
        add_interface(&conn, "i1", "p1");
        add_interface(&conn, "i2", "p1");

        let ex1 = save_response_example(
            &conn,
            ResponseExample { project_id: "p1".into(), interface_id: "i1".into(), name: "成功".into(), status_code: 200, content_type: String::new(), body: r#"{"a":1}"#.into(), ..Default::default() },
            100,
        )
        .unwrap();
        assert!(!ex1.id.is_empty());
        assert_eq!(ex1.project_id, "p1");
        assert_eq!(ex1.content_type, "application/json");

        let ex2 = save_response_example(
            &conn,
            ResponseExample { project_id: "p1".into(), interface_id: "i1".into(), name: "错误".into(), status_code: 400, content_type: "text/plain".into(), body: String::new(), ..Default::default() },
            200,
        )
        .unwrap();
        let ex_other = save_response_example(
            &conn,
            ResponseExample { project_id: "p1".into(), interface_id: "i2".into(), name: "其他接口".into(), status_code: 200, body: "{}".into(), ..Default::default() },
            150,
        )
        .unwrap();

        // 列表按 created_at ASC，且按接口隔离
        let list = list_response_examples(&conn, "i1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, ex1.id);
        assert_eq!(list[1].id, ex2.id);
        let list2 = list_response_examples(&conn, "i2").unwrap();
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].id, ex_other.id);

        // project_id 取接口所属项目（覆盖传入值）
        add_interface(&conn, "i_p2", "p2");
        let ex_p2 = save_response_example(
            &conn,
            ResponseExample { project_id: "p1".into(), interface_id: "i_p2".into(), name: "P2".into(), status_code: 200, ..Default::default() },
            300,
        )
        .unwrap();
        assert_eq!(ex_p2.project_id, "p2");

        // 更新保持 created_at
        let updated = save_response_example(
            &conn,
            ResponseExample { id: ex1.id.clone(), project_id: "p1".into(), interface_id: "i1".into(), name: "成功2".into(), status_code: 201, body: "[]".into(), ..Default::default() },
            400,
        )
        .unwrap();
        assert_eq!(updated.created_at, 100);
        assert_eq!(updated.updated_at, 400);
        assert_eq!(updated.status_code, 201);

        // 校验错误
        let missing_iface = save_response_example(&conn, ResponseExample { interface_id: "ghost".into(), name: "x".into(), status_code: 200, ..Default::default() }, 1);
        assert!(matches!(missing_iface, Err(PulseError::NotFound(_))));
        let empty_iface = save_response_example(&conn, ResponseExample { interface_id: " ".into(), name: "x".into(), status_code: 200, ..Default::default() }, 1);
        assert!(matches!(empty_iface, Err(PulseError::BadInput(_))));
        let empty_name = save_response_example(&conn, ResponseExample { interface_id: "i1".into(), name: " ".into(), status_code: 200, ..Default::default() }, 1);
        assert!(matches!(empty_name, Err(PulseError::BadInput(ref m)) if m == "名称不能为空"));
        let bad_code = save_response_example(&conn, ResponseExample { interface_id: "i1".into(), name: "x".into(), status_code: 600, ..Default::default() }, 1);
        assert!(matches!(bad_code, Err(PulseError::BadInput(_))));

        // 删除单个
        delete_response_example(&conn, &ex2.id).unwrap();
        assert_eq!(list_response_examples(&conn, "i1").unwrap().len(), 1);

        // 删除接口级联删除其响应示例
        db::delete_interface(&conn, "i1").unwrap();
        assert!(list_response_examples(&conn, "i1").unwrap().is_empty());
        assert_eq!(list_response_examples(&conn, "i2").unwrap().len(), 1);

        delete_response_example(&conn, &ex_other.id).unwrap();
        assert!(list_response_examples(&conn, "i2").unwrap().is_empty());
    }

    #[test]
    fn model_ref_cascade_updates_bound_refs_and_unbinds_on_delete() {
        let conn = setup();
        add_interface(&conn, "i_bound", "p1");
        add_interface(&conn, "i_local", "p1");

        let m = save_data_model(
            &conn,
            DataModel {
                project_id: "p1".into(),
                name: "CreditReq".into(),
                description: "授信申请".into(),
                schema_json: r#"{"type":"object","properties":{"userName":{"type":"string","example":"默认名"}},"required":["userName"]}"#.into(),
                ..Default::default()
            },
            100,
        )
        .unwrap();

        let bound_schema = build_bound_schema_text(&m, r#"{"type":"object","properties":{"userName":{"type":"string","description":"本地补充说明"}}}"#);
        // 绑定接口
        let mut s1 = db::get_interface(&conn, "i_bound").unwrap();
        s1.body_type = "raw".into();
        s1.body = r#"{"userName":"张三"}"#.into();
        s1.design_params.body_schema = bound_schema;
        db::upsert_interface(&conn, &mut s1).unwrap();
        // 仅复制快照的接口（不带 x-pulse-model-ref），级联不应触碰
        let mut s2 = db::get_interface(&conn, "i_local").unwrap();
        s2.design_params.body_schema = m.schema_json.clone();
        db::upsert_interface(&conn, &mut s2).unwrap();

        // 绑定参考响应
        let ex = save_response_example(
            &conn,
            ResponseExample {
                project_id: "p1".into(),
                interface_id: "i_bound".into(),
                name: "成功".into(),
                status_code: 200,
                body: r#"{"userName":"张三"}"#.into(),
                schema_json: build_bound_schema_text(&m, ""),
                ..Default::default()
            },
            120,
        )
        .unwrap();

        let refs_before = list_model_references(&conn, "p1", &m.id).unwrap();
        assert_eq!(refs_before.len(), 2);
        assert_eq!(refs_before[0].ref_uri, "#/components/schemas/CreditReq");

        // 模型结构演进：新增必填 phone（含 example）、修改 userName 描述
        let m2 = save_data_model(
            &conn,
            DataModel {
                id: m.id.clone(),
                project_id: "p1".into(),
                name: "CreditReqV2".into(),
                description: "授信申请".into(),
                schema_json: r#"{"type":"object","properties":{"userName":{"type":"string"},"phone":{"type":"string","example":"13800000000"}},"required":["userName","phone"]}"#.into(),
                created_at: m.created_at,
                ..Default::default()
            },
            200,
        )
        .unwrap();
        assert_eq!(m2.id, m.id);

        let s1_after = db::get_interface(&conn, "i_bound").unwrap();
        assert!(s1_after.design_params.body_schema.contains("phone"));
        assert!(s1_after.design_params.body_schema.contains(&m.id));
        assert!(s1_after.design_params.body_schema.contains("本地补充说明"));
        assert!(s1_after.design_params.body_schema.contains("13800000000"));
        // 运行 Body：保留用户已填 userName=张三，自动补齐新字段 phone
        assert!(s1_after.body.contains("张三"), "body was: {}", s1_after.body);
        assert!(s1_after.body.contains("13800000000"), "body was: {}", s1_after.body);

        // 快照接口未受影响
        let s2_after = db::get_interface(&conn, "i_local").unwrap();
        assert!(!s2_after.design_params.body_schema.contains("phone"));
        assert!(!s2_after.design_params.body_schema.contains(MODEL_REF_KEY));

        // 参考响应 schema 与示例报文同步
        let ex_after = list_response_examples(&conn, "i_bound")
            .unwrap()
            .into_iter()
            .find(|e| e.id == ex.id)
            .unwrap();
        assert!(ex_after.schema_json.contains("phone"));
        assert!(ex_after.body.contains("13800000000"));

        // 重命名后引用 URI 跟随新名称，绑定不丢
        let refs_after = list_model_references(&conn, "p1", &m.id).unwrap();
        assert_eq!(refs_after.len(), 2);
        assert_eq!(refs_after[0].ref_uri, "#/components/schemas/CreditReqV2");

        // 删除模型：自动解除引用标记，字段保留为本地快照
        delete_data_model(&conn, &m.id).unwrap();
        let s1_del = db::get_interface(&conn, "i_bound").unwrap();
        assert!(s1_del.design_params.body_schema.contains("phone"));
        assert!(!s1_del.design_params.body_schema.contains(MODEL_REF_KEY));
        let ex_del = list_response_examples(&conn, "i_bound").unwrap().into_iter().find(|e| e.id == ex.id).unwrap();
        assert!(ex_del.schema_json.contains("phone"));
        assert!(!ex_del.schema_json.contains(MODEL_REF_KEY));
    }

    #[test]
    fn response_example_schema_json_persists() {
        let conn = setup();
        add_interface(&conn, "i1", "p1");
        let ex = save_response_example(&conn, ResponseExample {
            project_id: "p1".into(), interface_id: "i1".into(), name: "结构测试".into(), status_code: 200,
            body: "{\"creditNo\":\"CR1\"}".into(),
            schema_json: r#"{"type":"object","properties":{"creditNo":{"type":"string"}}}"#.into(),
            ..Default::default()
        }, 100).unwrap();
        assert!(ex.schema_json.contains("creditNo"));
        let list = list_response_examples(&conn, "i1").unwrap();
        assert!(list.iter().any(|e| e.schema_json.contains("creditNo")));
    }

    #[test]
    fn common_response_reference_cascades_and_unbinds_on_delete() {
        let conn = setup();
        add_interface(&conn, "i1", "p1");
        add_interface(&conn, "i_p2", "p2");

        let common = save_common_response(
            &conn,
            CommonResponse {
                project_id: "p1".into(),
                name: "通用成功".into(),
                status_code: 200,
                content_type: "application/json".into(),
                body: r#"{"code":0,"data":{}}"#.into(),
                ..Default::default()
            },
            100,
        )
        .unwrap();
        let other_common = save_common_response(
            &conn,
            CommonResponse { project_id: "p2".into(), name: "P2响应".into(), status_code: 200, body: "{}".into(), ..Default::default() },
            100,
        )
        .unwrap();

        // 绑定引用时以公共响应内容为准（忽略请求里过期的状态码/报文）
        let bound = save_response_example(
            &conn,
            ResponseExample {
                project_id: "p1".into(),
                interface_id: "i1".into(),
                name: "分页成功".into(),
                status_code: 500,
                body: "stale".into(),
                schema_json: r#"{"type":"object"}"#.into(),
                common_ref: common.id.clone(),
                ..Default::default()
            },
            150,
        )
        .unwrap();
        assert_eq!(bound.common_ref, common.id);
        assert_eq!(bound.status_code, 200);
        assert_eq!(bound.body, r#"{"code":0,"data":{}}"#);
        assert!(bound.schema_json.contains("object"));

        // 跨项目引用公共响应应拒绝
        let cross = save_response_example(
            &conn,
            ResponseExample {
                project_id: "p1".into(),
                interface_id: "i_p2".into(),
                name: "跨项目".into(),
                status_code: 200,
                common_ref: common.id.clone(),
                ..Default::default()
            },
            160,
        );
        assert!(matches!(cross, Err(PulseError::BadInput(ref m)) if m.contains("不属于当前项目")));

        // 引用关系可反查
        let refs = list_common_response_refs(&conn, "p1", &common.id).unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].interface_id, "i1");
        assert_eq!(refs[0].example_name, "分页成功");

        // 修改公共响应：引用方状态码 / 报文同步，旧字段结构清空避免陈旧
        let updated_common = save_common_response(
            &conn,
            CommonResponse {
                id: common.id.clone(),
                project_id: "p1".into(),
                name: "通用成功 V2".into(),
                status_code: 201,
                content_type: "application/json".into(),
                body: r#"{"code":0,"data":{"list":[]}}"#.into(),
                ..Default::default()
            },
            200,
        )
        .unwrap();
        let after = list_response_examples(&conn, "i1").unwrap().into_iter().find(|e| e.id == bound.id).unwrap();
        assert_eq!(after.status_code, 201);
        assert!(after.body.contains("\"list\""));
        assert!(after.schema_json.is_empty());
        assert_eq!(after.common_ref, updated_common.id);

        // 删除公共响应：解除引用但保留当前报文快照
        delete_common_response(&conn, &common.id).unwrap();
        let snapshot = list_response_examples(&conn, "i1").unwrap().into_iter().find(|e| e.id == bound.id).unwrap();
        assert!(snapshot.common_ref.is_empty());
        assert!(snapshot.body.contains("\"list\""));
        assert!(list_common_response_refs(&conn, "p1", &common.id).unwrap().is_empty());

        // 其他项目的公共响应不受影响
        assert_eq!(get_common_response(&conn, &other_common.id).unwrap().name, "P2响应");
    }
}

