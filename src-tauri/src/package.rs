use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::{Folder, Project, PulsePackage};

/// Current .pulse package format version. v1 had no folders; v2 adds the folder tree + project icon.
pub const PACKAGE_VERSION: u32 = 2;

/// Snapshot a project (with its folder tree, interfaces and environments) for a `.pulse` file.
pub fn build_package(conn: &Connection, project_id: &str, now: i64) -> PulseResult<PulsePackage> {
    Ok(PulsePackage {
        format: "pulse".into(),
        version: PACKAGE_VERSION,
        exported_at: now,
        project: db::get_project(conn, project_id)?,
        folders: db::list_folders(conn, project_id)?,
        interfaces: db::list_interfaces(conn, project_id)?,
        environments: db::list_environments(conn, project_id)?,
    })
}

/// Import a package as a brand-new project: every id is regenerated, folder ids and interface
/// folder assignments are remapped, and v1 packages (no folders) import as a flat interface list.
pub fn apply_package(conn: &Connection, pkg: &PulsePackage, now: i64) -> PulseResult<Project> {
    if pkg.format != "pulse" {
        return Err(PulseError::BadInput("文件格式标识不是 pulse".into()));
    }
    let name = pkg.project.name.trim();
    if name.is_empty() {
        return Err(PulseError::BadInput("项目名称不能为空".into()));
    }
    let new_pid = Uuid::new_v4().to_string();
    let project = Project {
        id: new_pid.clone(),
        name: name.to_string(),
        description: pkg.project.description.trim().to_string(),
        icon: pkg.project.icon.trim().to_string(),
        created_at: now,
        updated_at: now,
        interface_count: 0,
        environment_count: 0,
    };

    // old folder id -> fresh id (assigned up front so parent/child references can be rewritten)
    let mut folder_map: HashMap<String, String> = HashMap::new();
    for f in &pkg.folders {
        if !f.id.is_empty() {
            folder_map.entry(f.id.clone()).or_insert_with(|| Uuid::new_v4().to_string());
        }
    }

    db::with_tx(conn, |c| {
        db::insert_project(c, &project)?;

        // insert parents first; entries listed before their parent wait for the next pass
        let mut remaining: Vec<&Folder> = pkg.folders.iter().collect();
        remaining.sort_by_key(|f| f.sort_order);
        let mut inserted: HashSet<String> = HashSet::new();
        while !remaining.is_empty() {
            let mut next: Vec<&Folder> = Vec::new();
            let mut progressed = false;
            for f in remaining {
                let parent_old = f.parent_id.as_deref().filter(|s| !s.is_empty());
                let parent_new = match parent_old {
                    None => None,
                    Some(p) if inserted.contains(p) => Some(folder_map[p].clone()),
                    Some(p) if folder_map.contains_key(p) => {
                        next.push(f);
                        continue;
                    }
                    Some(_) => None,
                };
                let Some(new_id) = folder_map.get(&f.id).cloned() else {
                    continue;
                };
                let mut folder = Folder {
                    id: new_id,
                    project_id: new_pid.clone(),
                    parent_id: parent_new,
                    name: clean_name(&f.name, "未命名目录"),
                    sort_order: 0,
                    created_at: now,
                    updated_at: now,
                };
                db::upsert_folder(c, &mut folder)?;
                inserted.insert(f.id.clone());
                progressed = true;
            }
            if !progressed {
                // cyclic references (or parents whose row was skipped): attach the leftovers to the root
                for f in next {
                    let Some(new_id) = folder_map.get(&f.id).cloned() else {
                        continue;
                    };
                    let mut folder = Folder {
                        id: new_id,
                        project_id: new_pid.clone(),
                        parent_id: None,
                        name: clean_name(&f.name, "未命名目录"),
                        sort_order: 0,
                        created_at: now,
                        updated_at: now,
                    };
                    db::upsert_folder(c, &mut folder)?;
                }
                break;
            }
            remaining = next;
        }

        for spec in &pkg.interfaces {
            let mut s = spec.clone();
            s.id = Uuid::new_v4().to_string();
            s.project_id = new_pid.clone();
            s.folder_id = s
                .folder_id
                .as_deref()
                .filter(|p| !p.is_empty())
                .and_then(|p| folder_map.get(p).cloned());
            s.created_at = now;
            s.updated_at = now;
            if s.name.trim().is_empty() {
                s.name = "未命名接口".into();
            }
            db::upsert_interface(c, &mut s)?;
        }

        for env in &pkg.environments {
            let mut e = env.clone();
            e.id = Uuid::new_v4().to_string();
            e.project_id = new_pid.clone();
            e.created_at = now;
            e.updated_at = now;
            if e.name.trim().is_empty() {
                e.name = "未命名环境".into();
            }
            db::upsert_environment(c, &mut e)?;
        }

        db::get_project(c, &new_pid)
    })
}

fn clean_name(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApiSpec, AuthConfig, Environment, KV};
    use rusqlite::Connection;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        conn
    }

    fn folder(id: &str, pid: &str, parent: Option<&str>, name: &str, order: i64) -> Folder {
        Folder {
            id: id.into(),
            project_id: pid.into(),
            parent_id: parent.map(|s| s.to_string()),
            name: name.into(),
            sort_order: order,
            created_at: 1,
            updated_at: 1,
        }
    }

    fn spec(id: &str, pid: &str, fid: Option<&str>, name: &str) -> ApiSpec {
        ApiSpec {
            design_params: Default::default(),
            id: id.into(),
            project_id: pid.into(),
            folder_id: fid.map(|s| s.to_string()),
            name: name.into(),
            method: "GET".into(),
            url: "https://example.com".into(),
            params: vec![KV::pair("page", "1")],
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
        }
    }

    #[test]
    fn v1_package_imports_without_folders() {
        let conn = setup();
        let json = r#"{
          "format": "pulse", "version": 1, "exportedAt": 1,
          "project": {"id":"old","name":"旧项目","description":"来自旧版","createdAt":1,"updatedAt":1,"interfaceCount":1,"environmentCount":1},
          "interfaces": [{"id":"oi","projectId":"old","name":"旧接口","method":"GET","url":"https://example.com","params":[{"key":"a","value":"1","enabled":true}],"headers":[],"auth":{"kind":"none","token":"","username":"","password":""},"bodyType":"none","body":"","description":"","createdAt":1,"updatedAt":1}],
          "environments": [{"id":"oe","projectId":"old","name":"dev","variables":[{"key":"baseUrl","value":"http://x","enabled":true}],"createdAt":1,"updatedAt":1}]
        }"#;
        let pkg: PulsePackage = serde_json::from_str(json).unwrap();
        assert_eq!(pkg.version, 1);
        assert!(pkg.folders.is_empty());
        let imported = apply_package(&conn, &pkg, 100).unwrap();
        assert_eq!(imported.name, "旧项目");
        assert_eq!(imported.description, "来自旧版");
        assert_eq!(imported.icon, "");
        assert_ne!(imported.id, "old");
        let specs = db::list_interfaces(&conn, &imported.id).unwrap();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "旧接口");
        assert_eq!(specs[0].folder_id, None);
        assert_ne!(specs[0].id, "oi");
        assert_eq!(specs[0].params[0].value, "1");
        let envs = db::list_environments(&conn, &imported.id).unwrap();
        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].variables[0].key, "baseUrl");
        assert_eq!(db::list_folders(&conn, &imported.id).unwrap().len(), 0);
        assert_eq!(imported.interface_count, 1);
        assert_eq!(imported.environment_count, 1);
    }

    #[test]
    fn v2_roundtrip_preserves_folder_tree() {
        let conn = setup();
        let src = Project {
            id: "p1".into(),
            name: "源项目".into(),
            description: "d".into(),
            icon: "🚀".into(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &src).unwrap();
        for mut f in [
            folder("f1", "p1", None, "用户", 0),
            folder("f2", "p1", Some("f1"), "资料", 0),
            folder("f3", "p1", Some("f2"), "头像", 0),
            folder("f4", "p1", None, "订单", 1),
        ] {
            db::upsert_folder(&conn, &mut f).unwrap();
        }
        let mut s1 = spec("i1", "p1", Some("f3"), "头像上传");
        let mut s2 = spec("i2", "p1", None, "根接口");
        db::upsert_interface(&conn, &mut s1).unwrap();
        db::upsert_interface(&conn, &mut s2).unwrap();
        let mut env = Environment {
            kind: "base".into(),
            id: "e1".into(),
            project_id: "p1".into(),
            name: "dev".into(),
            variables: vec![KV::pair("baseUrl", "http://x")],
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_environment(&conn, &mut env).unwrap();

        let pkg = build_package(&conn, "p1", 500).unwrap();
        assert_eq!(pkg.version, 2);
        assert_eq!(pkg.folders.len(), 4);
        assert_eq!(pkg.interfaces.len(), 2);

        // serialize + parse to mimic the real file round trip
        let text = serde_json::to_string(&pkg).unwrap();
        let parsed: PulsePackage = serde_json::from_str(&text).unwrap();
        let imported = apply_package(&conn, &parsed, 600).unwrap();
        assert_ne!(imported.id, "p1");
        assert_eq!(imported.name, "源项目");
        assert_eq!(imported.icon, "🚀");
        assert_eq!(imported.description, "d");

        let folders = db::list_folders(&conn, &imported.id).unwrap();
        assert_eq!(folders.len(), 4);
        assert!(folders.iter().all(|f| !["f1", "f2", "f3", "f4"].contains(&f.id.as_str())));
        let by_name: HashMap<&str, &Folder> = folders.iter().map(|f| (f.name.as_str(), f)).collect();
        let f1 = by_name["用户"];
        let f2 = by_name["资料"];
        let f3 = by_name["头像"];
        let f4 = by_name["订单"];
        assert_eq!(f1.parent_id, None);
        assert_eq!(f2.parent_id.as_deref(), Some(f1.id.as_str()));
        assert_eq!(f3.parent_id.as_deref(), Some(f2.id.as_str()));
        assert_eq!(f4.parent_id, None);
        assert!(f4.sort_order > f1.sort_order);

        let specs = db::list_interfaces(&conn, &imported.id).unwrap();
        assert_eq!(specs.len(), 2);
        let upload = specs.iter().find(|s| s.name == "头像上传").unwrap();
        assert_eq!(upload.folder_id.as_deref(), Some(f3.id.as_str()));
        assert_eq!(upload.params[0].key, "page");
        assert_eq!(specs.iter().find(|s| s.name == "根接口").unwrap().folder_id, None);

        let envs = db::list_environments(&conn, &imported.id).unwrap();
        assert_eq!(envs.len(), 1);
        assert_eq!(envs[0].name, "dev");

        // the original project is untouched
        assert_eq!(db::list_folders(&conn, "p1").unwrap().len(), 4);
        assert_eq!(db::list_interfaces(&conn, "p1").unwrap().len(), 2);
    }

    #[test]
    fn apply_package_handles_orphans_cycles_and_unknown_folders() {
        let conn = setup();
        let base_project = Project {
            id: "old".into(),
            name: "  ".into(), // rejected below
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        let pkg = PulsePackage {
            format: "pulse".into(),
            version: 2,
            exported_at: 1,
            project: base_project.clone(),
            folders: vec![],
            interfaces: vec![],
            environments: vec![],
        };
        assert!(apply_package(&conn, &pkg, 1).is_err());

        // child listed before its parent, an orphan, a 2-cycle and an interface in an unknown folder
        let pkg = PulsePackage {
            project: Project { name: "混乱包".into(), ..base_project },
            folders: vec![
                folder("c", "old", Some("b"), "子", 0),
                folder("b", "old", Some("a"), "父", 1),
                folder("orphan", "old", Some("missing"), "孤儿", 2),
                folder("cy1", "old", Some("cy2"), "环1", 3),
                folder("cy2", "old", Some("cy1"), "环2", 4),
                folder("a", "old", None, "根", 5),
            ],
            interfaces: vec![
                spec("ix", "old", Some("ghost"), "未知目录接口"),
                spec("iy", "old", Some("c"), "子目录接口"),
            ],
            ..pkg
        };
        let imported = apply_package(&conn, &pkg, 10).unwrap();
        let folders = db::list_folders(&conn, &imported.id).unwrap();
        assert_eq!(folders.len(), 6);
        let by_name: HashMap<&str, &Folder> = folders.iter().map(|f| (f.name.as_str(), f)).collect();
        // c was processed in pass 1 (b not inserted yet? b waits for a, a inserted in pass 1 as root)
        assert_eq!(by_name["根"].parent_id, None);
        assert_eq!(by_name["父"].parent_id.as_deref(), Some(by_name["根"].id.as_str()));
        assert_eq!(by_name["子"].parent_id.as_deref(), Some(by_name["父"].id.as_str()));
        assert_eq!(by_name["孤儿"].parent_id, None);
        assert_eq!(by_name["环1"].parent_id, None);
        assert_eq!(by_name["环2"].parent_id, None);
        let specs = db::list_interfaces(&conn, &imported.id).unwrap();
        assert_eq!(specs.iter().find(|s| s.name == "未知目录接口").unwrap().folder_id, None);
        assert_eq!(
            specs.iter().find(|s| s.name == "子目录接口").unwrap().folder_id.as_deref(),
            Some(by_name["子"].id.as_str())
        );
    }
}
