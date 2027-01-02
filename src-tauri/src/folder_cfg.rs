//! P1-3 目录级鉴权与脚本继承：目录可配置一套 Auth 与前置/后置脚本，
//! 子目录的接口把 Auth 设为 `inherit` 时沿目录树向上查找最近一套认证；目录脚本按根 → 当前目录顺序继承。
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{PulseError, PulseResult};
use crate::models::AuthConfig;

pub const MAX_FOLDER_SCRIPT_CHARS: usize = 200_000;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FolderConfig {
    pub folder_id: String,
    /// 目录级鉴权；None / kind=none / kind=inherit 均视为未配置
    pub auth: Option<AuthConfig>,
    pub pre_script: String,
    pub post_script: String,
    pub updated_at: i64,
}

fn usable_auth(auth: &AuthConfig) -> bool {
    let kind = auth.kind.trim();
    !kind.is_empty() && kind != "none" && kind != "inherit"
}

pub fn get_folder_config(conn: &Connection, folder_id: &str) -> PulseResult<FolderConfig> {
    let fid = folder_id.trim();
    if fid.is_empty() {
        return Err(PulseError::BadInput("目录 ID 不能为空".into()));
    }
    let _ = crate::db::get_folder(conn, fid)?;
    let row: Option<(String, String, String, i64)> = conn
        .query_row(
            "SELECT auth_json, pre_script, post_script, updated_at FROM folders WHERE id = ?1",
            params![fid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((auth_json, pre_script, post_script, updated_at)) = row else {
        return Ok(FolderConfig { folder_id: fid.to_string(), ..Default::default() });
    };
    let auth = serde_json::from_str::<AuthConfig>(&auth_json).ok().filter(usable_auth);
    Ok(FolderConfig { folder_id: fid.to_string(), auth, pre_script, post_script, updated_at })
}

pub fn save_folder_config(conn: &Connection, config: FolderConfig, now: i64) -> PulseResult<FolderConfig> {
    let fid = config.folder_id.trim().to_string();
    if fid.is_empty() {
        return Err(PulseError::BadInput("目录 ID 不能为空".into()));
    }
    let _ = crate::db::get_folder(conn, &fid)?;
    if config.pre_script.chars().count() > MAX_FOLDER_SCRIPT_CHARS {
        return Err(PulseError::BadInput(format!("目录前置脚本不能超过 {MAX_FOLDER_SCRIPT_CHARS} 个字符")));
    }
    if config.post_script.chars().count() > MAX_FOLDER_SCRIPT_CHARS {
        return Err(PulseError::BadInput(format!("目录后置脚本不能超过 {MAX_FOLDER_SCRIPT_CHARS} 个字符")));
    }
    let auth_json = match &config.auth {
        Some(a) if usable_auth(a) => serde_json::to_string(a).map_err(|e| PulseError::Json(e.to_string()))?,
        _ => String::new(),
    };
    conn.execute(
        "UPDATE folders SET auth_json = ?1, pre_script = ?2, post_script = ?3, updated_at = ?4 WHERE id = ?5",
        params![auth_json, config.pre_script, config.post_script, now, fid],
    )?;
    get_folder_config(conn, &fid)
}

/// 目录祖先链（根 → 当前目录）；环或异常父级会自动截断。
fn ancestor_chain(conn: &Connection, folder_id: Option<&str>) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    let mut cur = folder_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut guard = 0usize;
    while let Some(id) = cur {
        if guard >= MAX_DEPTH || chain.contains(&id) {
            break;
        }
        guard += 1;
        let parent: Option<Option<String>> = conn
            .query_row("SELECT parent_id FROM folders WHERE id = ?1", params![id], |r| r.get(0))
            .optional()
            .unwrap_or(None);
        chain.push(id);
        cur = parent.flatten().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    chain.reverse();
    chain
}

/// 向上查找最近一级目录配置的鉴权（跳过 none / inherit）。
pub fn resolve_inherited_auth(conn: &Connection, folder_id: Option<&str>) -> Option<AuthConfig> {
    let chain = ancestor_chain(conn, folder_id);
    for id in chain.into_iter().rev() {
        let auth_json: Option<String> = conn
            .query_row("SELECT auth_json FROM folders WHERE id = ?1", params![id], |r| r.get(0))
            .optional()
            .unwrap_or(None);
        if let Some(raw) = auth_json {
            if let Ok(auth) = serde_json::from_str::<AuthConfig>(&raw) {
                if usable_auth(&auth) {
                    return Some(auth);
                }
            }
        }
    }
    None
}

/// 接口 Auth 为 `inherit` 时替换为目录继承结果；返回是否发生了继承（找不到时回退为 none）。
pub fn apply_folder_auth(conn: &Connection, folder_id: Option<&str>, auth: &mut AuthConfig) -> bool {
    if auth.kind.trim() != "inherit" {
        return false;
    }
    match resolve_inherited_auth(conn, folder_id) {
        Some(inherited) => *auth = inherited,
        None => auth.kind = "none".into(),
    }
    true
}

/// 目录继承脚本：按根 → 当前目录顺序合并（空脚本跳过）。
pub fn folder_scripts(conn: &Connection, folder_id: Option<&str>) -> (String, String) {
    let mut pre_parts: Vec<String> = Vec::new();
    let mut post_parts: Vec<String> = Vec::new();
    for id in ancestor_chain(conn, folder_id) {
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT pre_script, post_script FROM folders WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap_or(None);
        if let Some((pre, post)) = row {
            if !pre.trim().is_empty() {
                pre_parts.push(pre);
            }
            if !post.trim().is_empty() {
                post_parts.push(post);
            }
        }
    }
    (pre_parts.join("\n;\n"), post_parts.join("\n;\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Folder, Project};

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::init(&conn).unwrap();
        crate::db::insert_project(
            &conn,
            &Project {
                id: "p1".into(),
                name: "演示".into(),
                description: String::new(),
                icon: String::new(),
                created_at: 1,
                updated_at: 1,
                interface_count: 0,
                environment_count: 0,
            },
        )
        .unwrap();
        for (id, parent) in [("root", None), ("mid", Some("root")), ("leaf", Some("mid"))] {
            let mut f = Folder {
                id: id.into(),
                project_id: "p1".into(),
                parent_id: parent.map(str::to_string),
                name: id.into(),
                sort_order: 0,
                created_at: 1,
                updated_at: 1,
            };
            crate::db::upsert_folder(&conn, &mut f).unwrap();
        }
        conn
    }

    fn auth(kind: &str, token: &str) -> AuthConfig {
        AuthConfig { kind: kind.into(), token: token.into(), ..Default::default() }
    }

    #[test]
    fn folder_config_crud_and_auth_inheritance() {
        let conn = setup();
        assert!(get_folder_config(&conn, "root").unwrap().auth.is_none());
        // 根目录设置 Bearer 鉴权
        let saved = save_folder_config(
            &conn,
            FolderConfig { folder_id: "root".into(), auth: Some(auth("bearer", "root-token")), ..Default::default() },
            100,
        )
        .unwrap();
        assert_eq!(saved.auth.as_ref().unwrap().token, "root-token");
        // 中间目录覆盖为 API Key
        let mut api_key = auth("apiKey", "");
        api_key.api_key = "X-Key".into();
        api_key.api_key_value = "mid-key".into();
        save_folder_config(&conn, FolderConfig { folder_id: "mid".into(), auth: Some(api_key), ..Default::default() }, 100).unwrap();
        // 叶子目录没有配置时向上取 mid；mid 未配置时退到 root
        let leaf_inherit = resolve_inherited_auth(&conn, Some("leaf")).unwrap();
        assert_eq!(leaf_inherit.kind, "apiKey");
        assert_eq!(leaf_inherit.api_key_value, "mid-key");

        // 把 mid 清空后应继承 root 的 Bearer
        save_folder_config(&conn, FolderConfig { folder_id: "mid".into(), auth: None, ..Default::default() }, 100).unwrap();
        let leaf_inherit = resolve_inherited_auth(&conn, Some("leaf")).unwrap();
        assert_eq!(leaf_inherit.kind, "bearer");
        assert_eq!(leaf_inherit.token, "root-token");

        // inherit 解析：找到 / 找不到
        let mut a = auth("inherit", "");
        assert!(apply_folder_auth(&conn, Some("leaf"), &mut a));
        assert_eq!(a.kind, "bearer");
        let mut orphan = auth("inherit", "");
        assert!(apply_folder_auth(&conn, Some("nope"), &mut orphan));
        assert_eq!(orphan.kind, "none");
        // 非 inherit 不改写
        let mut bearer = auth("bearer", "own");
        assert!(!apply_folder_auth(&conn, Some("leaf"), &mut bearer));
        assert_eq!(bearer.token, "own");
    }

    #[test]
    fn folder_scripts_inherit_root_to_leaf_in_order() {
        let conn = setup();
        save_folder_config(&conn, FolderConfig { folder_id: "root".into(), pre_script: "var a = 1;".into(), post_script: "console.log('root-post');".into(), ..Default::default() }, 1).unwrap();
        save_folder_config(&conn, FolderConfig { folder_id: "leaf".into(), pre_script: "pm.variables.set('fromLeaf', '1');".into(), post_script: String::new(), ..Default::default() }, 1).unwrap();
        let (pre, post) = folder_scripts(&conn, Some("leaf"));
        assert_eq!(pre, "var a = 1;\n;\npm.variables.set('fromLeaf', '1');");
        assert_eq!(post, "console.log('root-post');");
        // 无目录时为空
        let (pre_none, post_none) = folder_scripts(&conn, None);
        assert!(pre_none.is_empty() && post_none.is_empty());
    }

    #[test]
    fn save_validates_folder_and_script_length() {
        let conn = setup();
        assert!(save_folder_config(&conn, FolderConfig { folder_id: "missing".into(), ..Default::default() }, 1).is_err());
        let long = "x".repeat(MAX_FOLDER_SCRIPT_CHARS + 1);
        assert!(save_folder_config(&conn, FolderConfig { folder_id: "root".into(), pre_script: long, ..Default::default() }, 1).is_err());
    }
}
