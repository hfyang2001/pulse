//! P1-5 收藏夹：接口 / 用例 / 请求快照，按分组管理，纯本地存储。
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{PulseError, PulseResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Favorite {
    pub id: String,
    pub project_id: String,
    /// interface | case | request
    pub kind: String,
    /// kind=interface/case 时指向实体 ID；request 可为空
    pub ref_id: String,
    pub name: String,
    pub group_name: String,
    pub method: String,
    pub url: String,
    /// kind=request 时保存完整请求快照（JSON）
    pub payload_json: String,
    pub note: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for Favorite {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            kind: "request".into(),
            ref_id: String::new(),
            name: String::new(),
            group_name: "默认".into(),
            method: String::new(),
            url: String::new(),
            payload_json: String::new(),
            note: String::new(),
            created_at: 0,
            updated_at: 0,
        }
    }
}

const FAV_SELECT: &str = "SELECT id, project_id, kind, ref_id, name, group_name, method, url, payload_json, note, created_at, updated_at FROM favorites ";

fn row_to_favorite(row: &Row<'_>) -> rusqlite::Result<Favorite> {
    Ok(Favorite {
        id: row.get(0)?,
        project_id: row.get(1)?,
        kind: row.get(2)?,
        ref_id: row.get(3)?,
        name: row.get(4)?,
        group_name: row.get(5)?,
        method: row.get(6)?,
        url: row.get(7)?,
        payload_json: row.get(8)?,
        note: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

fn normalize_kind(kind: &str) -> PulseResult<String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "" | "request" => Ok("request".into()),
        "interface" => Ok("interface".into()),
        "case" => Ok("case".into()),
        other => Err(PulseError::BadInput(format!("不支持的收藏类型：{other}"))),
    }
}

/// 列出项目全部收藏：按分组名、创建时间倒序。
pub fn list_favorites(conn: &Connection, project_id: &str) -> PulseResult<Vec<Favorite>> {
    let sql = format!("{FAV_SELECT} WHERE project_id = ?1 ORDER BY group_name COLLATE NOCASE ASC, created_at DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id.trim()], row_to_favorite)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// 新建或更新一个收藏；name 为空时按 URL/方法生成兜底标题。
pub fn save_favorite(conn: &Connection, fav: Favorite, now: i64) -> PulseResult<Favorite> {
    let project_id = fav.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    // 项目必须存在，避免产生孤儿收藏
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM projects WHERE id = ?1",
        params![project_id],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Err(PulseError::BadInput("项目不存在".into()));
    }
    let kind = normalize_kind(&fav.kind)?;
    let mut id = fav.id.trim().to_string();
    if id.is_empty() {
        id = Uuid::new_v4().to_string();
    }
    let (created_at, old_group) = match conn.query_row(
        "SELECT created_at, group_name FROM favorites WHERE id = ?1",
        params![id],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    ) {
        Ok(v) => v,
        Err(rusqlite::Error::QueryReturnedNoRows) => (now, String::new()),
        Err(e) => return Err(e.into()),
    };
    let (name, url) = (fav.name.trim(), fav.url.trim());
    let fallback = if url.is_empty() { "未命名收藏".to_string() } else { url.to_string() };
    let name = if name.is_empty() { fallback } else { name.to_string() };
    // 更新时如果前端没传分组（空字符串），保留原有分组，避免编辑后丢分组
    let group_name = if fav.group_name.trim().is_empty() && !old_group.is_empty() {
        old_group
    } else if fav.group_name.trim().is_empty() {
        "默认".into()
    } else {
        fav.group_name.trim().chars().take(60).collect()
    };
    conn.execute(
        "INSERT INTO favorites (id, project_id, kind, ref_id, name, group_name, method, url, payload_json, note, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           kind = excluded.kind,
           ref_id = excluded.ref_id,
           name = excluded.name,
           group_name = excluded.group_name,
           method = excluded.method,
           url = excluded.url,
           payload_json = excluded.payload_json,
           note = excluded.note,
           updated_at = excluded.updated_at",
        params![
            id,
            project_id,
            kind,
            fav.ref_id.trim(),
            name.chars().take(160).collect::<String>(),
            group_name,
            fav.method.trim().to_ascii_uppercase(),
            url.chars().take(4000).collect::<String>(),
            fav.payload_json,
            fav.note.trim().chars().take(500).collect::<String>(),
            created_at,
            now
        ],
    )?;
    let sql = format!("{FAV_SELECT} WHERE id = ?1");
    Ok(conn.query_row(&sql, params![id], row_to_favorite)?)
}

pub fn delete_favorite(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM favorites WHERE id = ?1", params![id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::Project;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        let now = 1_000;
        db::insert_project(
            &conn,
            &Project {
                id: "p1".into(),
                name: "演示".into(),
                description: String::new(),
                icon: String::new(),
                created_at: now,
                updated_at: now,
                interface_count: 0,
                environment_count: 0,
            },
        )
        .unwrap();
        conn
    }

    #[test]
    fn favorites_crud_groups_and_defaults() {
        let conn = setup();
        let fav = Favorite {
            project_id: "p1".into(),
            kind: "request".into(),
            name: "  ".into(),
            url: "http://example.local/api/order".into(),
            method: "post".into(),
            payload_json: r#"{"method":"POST","url":"http://example.local/api/order"}"#.into(),
            ..Default::default()
        };
        let saved = save_favorite(&conn, fav, 2000).unwrap();
        assert!(!saved.id.is_empty());
        // 空名称回退为 URL；分组默认「默认」；方法统一大写
        assert_eq!(saved.name, "http://example.local/api/order");
        assert_eq!(saved.group_name, "默认");
        assert_eq!(saved.method, "POST");

        let mut edit = saved.clone();
        edit.group_name = "订单".into();
        edit.name = "创建订单".into();
        let updated = save_favorite(&conn, edit, 3000).unwrap();
        assert_eq!(updated.group_name, "订单");
        assert_eq!(updated.name, "创建订单");
        assert_eq!(updated.created_at, 2000, "更新保留原创建时间");
        assert_eq!(updated.updated_at, 3000);

        // 更新时不传分组保留原分组
        let mut keep = updated.clone();
        keep.group_name = String::new();
        let kept = save_favorite(&conn, keep, 4000).unwrap();
        assert_eq!(kept.group_name, "订单");

        let list = list_favorites(&conn, "p1").unwrap();
        assert_eq!(list.len(), 1);
        delete_favorite(&conn, &saved.id).unwrap();
        assert!(list_favorites(&conn, "p1").unwrap().is_empty());
    }

    #[test]
    fn favorites_reject_missing_project_or_bad_kind() {
        let conn = setup();
        let bad_project = Favorite { project_id: "nope".into(), ..Default::default() };
        assert!(save_favorite(&conn, bad_project, 1).is_err());
        let bad_kind = Favorite { project_id: "p1".into(), kind: "flow".into(), ..Default::default() };
        assert!(save_favorite(&conn, bad_kind, 1).is_err());
    }
}
