use std::collections::{HashMap, HashSet};

use rusqlite::Connection;
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::{Folder, Project, PulsePackage};
use crate::testing::ScenarioStep;

/// Current .pulse package format version.
/// v1 扁平接口；v2 增加目录树与项目图标；v3 增加变量/模型/用例/脚本/Mock/数据集/场景/定时/公共脚本等完整项目资产。
pub const PACKAGE_VERSION: u32 = 3;

/// Snapshot a project (folders, interfaces, environments + 完整项目资产) for a `.pulse` file.
pub fn build_package(conn: &Connection, project_id: &str, now: i64) -> PulseResult<PulsePackage> {
    let project = db::get_project(conn, project_id)?;
    let folders = db::list_folders(conn, project_id)?;
    let interfaces = db::list_interfaces(conn, project_id)?;
    let environments = db::list_environments(conn, project_id)?;

    let mut response_examples = Vec::new();
    let mut interface_scripts = Vec::new();
    for spec in &interfaces {
        response_examples.extend(crate::docs_c::list_response_examples(conn, &spec.id).unwrap_or_default());
        if let Ok(sc) = crate::script::get_scripts(conn, &spec.id) {
            if !sc.pre_script.trim().is_empty() || !sc.post_script.trim().is_empty() {
                interface_scripts.push(sc);
            }
        }
    }

    Ok(PulsePackage {
        format: "pulse".into(),
        version: PACKAGE_VERSION,
        exported_at: now,
        project,
        folders,
        interfaces,
        environments,
        variables: crate::vars::list_variables(conn, project_id).unwrap_or_default(),
        project_common: crate::vars::get_project_common(conn, project_id).ok(),
        data_models: crate::docs_c::list_data_models(conn, project_id).unwrap_or_default(),
        common_responses: crate::docs_c::list_common_responses(conn, project_id).unwrap_or_default(),
        response_examples,
        interface_scripts,
        cases: crate::cases::list_cases_by_project(conn, project_id).unwrap_or_default(),
        mock_rules: crate::mock::list_rules(conn, project_id).unwrap_or_default(),
        test_datasets: crate::testing::list_datasets(conn, project_id).unwrap_or_default(),
        scenarios: crate::testing::list_scenarios(conn, project_id).unwrap_or_default(),
        schedules: crate::testing::list_schedules(conn, project_id).unwrap_or_default(),
        common_scripts: crate::testing::list_common_scripts(conn, project_id).unwrap_or_default(),
    })
}

/// 把旧 id 到新 id 的映射逐项替换进文本（用于模型 `x-pulse-model-ref` 引用重写）。
fn remap_ids(text: &str, map: &HashMap<String, String>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = text.to_string();
    for (old, new) in map {
        if !old.is_empty() && old != new && out.contains(old) {
            out = out.replace(old, new);
        }
    }
    out
}

/// Import a package as a brand-new project: every id is regenerated, folder ids and interface
/// folder assignments are remapped, and v1 packages (no folders) import as a flat interface list.
/// v3 扩展数据在事务内按依赖顺序导入；单条扩展资产损坏时跳过该项，不阻断整体导入。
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

    // 预分配所有跨表引用的新 ID（父级/子级、模型引用、场景步骤、定时任务都靠这些映射）
    let mut folder_map: HashMap<String, String> = HashMap::new();
    for f in &pkg.folders {
        if !f.id.is_empty() {
            folder_map.entry(f.id.clone()).or_insert_with(|| Uuid::new_v4().to_string());
        }
    }
    let interface_map: HashMap<String, String> = pkg
        .interfaces
        .iter()
        .filter(|s| !s.id.is_empty())
        .map(|s| (s.id.clone(), Uuid::new_v4().to_string()))
        .collect();
    let env_map: HashMap<String, String> = pkg
        .environments
        .iter()
        .filter(|e| !e.id.is_empty())
        .map(|e| (e.id.clone(), Uuid::new_v4().to_string()))
        .collect();
    let model_map: HashMap<String, String> = pkg
        .data_models
        .iter()
        .filter(|m| !m.id.is_empty())
        .map(|m| (m.id.clone(), Uuid::new_v4().to_string()))
        .collect();
    let case_map: HashMap<String, String> = pkg
        .cases
        .iter()
        .filter(|c| !c.id.is_empty())
        .map(|c| (c.id.clone(), Uuid::new_v4().to_string()))
        .collect();
    let dataset_map: HashMap<String, String> = pkg
        .test_datasets
        .iter()
        .filter(|d| !d.id.is_empty())
        .map(|d| (d.id.clone(), Uuid::new_v4().to_string()))
        .collect();
    let scenario_map: HashMap<String, String> = pkg
        .scenarios
        .iter()
        .filter(|s| !s.id.is_empty())
        .map(|s| (s.id.clone(), Uuid::new_v4().to_string()))
        .collect();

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

        // 1) 接口：重写 folder_id 与模型引用注解（design_params.bodySchema 中可能包含 x-pulse-model-ref）
        for spec in &pkg.interfaces {
            let mut s = spec.clone();
            let Some(new_iface_id) = interface_map.get(&spec.id).cloned() else {
                continue;
            };
            s.id = new_iface_id;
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
            s.design_params.body_schema = remap_ids(&s.design_params.body_schema, &model_map);
            db::upsert_interface(c, &mut s)?;
        }

        // 2) 环境
        for env in &pkg.environments {
            let mut e = env.clone();
            let Some(new_env_id) = env_map.get(&env.id).cloned() else {
                continue;
            };
            e.id = new_env_id;
            e.project_id = new_pid.clone();
            e.created_at = now;
            e.updated_at = now;
            if e.name.trim().is_empty() {
                e.name = "未命名环境".into();
            }
            db::upsert_environment(c, &mut e)?;
        }

        // 3) 变量（目录变量需映射 owner_id）
        for var in &pkg.variables {
            let mut v = var.clone();
            v.id = String::new();
            v.project_id = new_pid.clone();
            v.owner_id = if v.scope == "global" {
                new_pid.clone()
            } else {
                match folder_map.get(&var.owner_id) {
                    Some(mapped) => mapped.clone(),
                    None => continue,
                }
            };
            v.created_at = 0;
            v.updated_at = 0;
            v.secret = var.secret;
            let _ = crate::vars::save_variable(c, v, now);
        }

        // 4) 项目公共参数
        if let Some(common) = &pkg.project_common {
            let mut pc = common.clone();
            pc.project_id = new_pid.clone();
            pc.updated_at = 0;
            let _ = crate::vars::save_project_common(c, pc, now);
        }

        // 5) 数据模型（重写 schema 内的模型引用 id）
        for model in &pkg.data_models {
            let Some(new_model_id) = model_map.get(&model.id).cloned() else {
                continue;
            };
            let mut m = model.clone();
            m.id = new_model_id;
            m.project_id = new_pid.clone();
            m.schema_json = remap_ids(&model.schema_json, &model_map);
            m.created_at = now;
            m.updated_at = now;
            let _ = crate::docs_c::save_data_model(c, m, now);
        }

        // 6) 公共响应
        for resp in &pkg.common_responses {
            let mut r = resp.clone();
            r.id = String::new();
            r.project_id = new_pid.clone();
            r.created_at = 0;
            r.updated_at = 0;
            let _ = crate::docs_c::save_common_response(c, r, now);
        }

        // 7) 接口响应示例（映射接口 id 与模型引用）
        for ex in &pkg.response_examples {
            let Some(new_iface_id) = interface_map.get(&ex.interface_id).cloned() else {
                continue;
            };
            let mut e = ex.clone();
            e.id = String::new();
            e.project_id = new_pid.clone();
            e.interface_id = new_iface_id;
            e.schema_json = remap_ids(&ex.schema_json, &model_map);
            e.created_at = 0;
            e.updated_at = 0;
            let _ = crate::docs_c::save_response_example(c, e, now);
        }

        // 8) 接口前后置脚本
        for sc in &pkg.interface_scripts {
            let Some(new_iface_id) = interface_map.get(&sc.interface_id).cloned() else {
                continue;
            };
            if sc.pre_script.trim().is_empty() && sc.post_script.trim().is_empty() {
                continue;
            }
            let mut s = sc.clone();
            s.interface_id = new_iface_id;
            s.updated_at = 0;
            let _ = crate::script::save_scripts(c, s, now);
        }

        // 9) 用例（映射接口 id；用例 id 预分配，供场景步骤引用）
        for case in &pkg.cases {
            let Some(new_iface_id) = interface_map.get(&case.interface_id).cloned() else {
                continue;
            };
            let Some(new_case_id) = case_map.get(&case.id).cloned() else {
                continue;
            };
            let mut tc = case.clone();
            tc.id = new_case_id;
            tc.project_id = new_pid.clone();
            tc.interface_id = new_iface_id;
            tc.created_at = 0;
            tc.updated_at = 0;
            let _ = crate::cases::save_case(c, tc, now);
        }

        // 10) Mock 规则
        for rule in &pkg.mock_rules {
            let mut r = rule.clone();
            r.id = String::new();
            r.project_id = new_pid.clone();
            r.created_at = 0;
            r.updated_at = 0;
            let _ = crate::mock::save_rule(c, r, now);
        }

        // 11) 测试数据集（id 预分配供场景/定时引用）
        for ds in &pkg.test_datasets {
            let Some(new_ds_id) = dataset_map.get(&ds.id).cloned() else {
                continue;
            };
            let mut d = ds.clone();
            d.id = new_ds_id;
            d.project_id = new_pid.clone();
            d.created_at = 0;
            d.updated_at = 0;
            let _ = crate::testing::save_dataset(c, d, now);
        }

        // 12) 测试场景（重写步骤引用的用例/接口 id 与环境/数据集 id）
        for sc in &pkg.scenarios {
            let Some(new_scenario_id) = scenario_map.get(&sc.id).cloned() else {
                continue;
            };
            let mut steps: Vec<ScenarioStep> = Vec::new();
            for step in &sc.steps {
                let mapped_ref = match step.kind.as_str() {
                    "case" => case_map.get(&step.ref_id).cloned(),
                    "interface" => interface_map.get(&step.ref_id).cloned(),
                    _ => None,
                };
                let Some(new_ref) = mapped_ref else { continue };
                let mut st = step.clone();
                st.id = Uuid::new_v4().to_string();
                st.ref_id = new_ref;
                steps.push(st);
            }
            let mut s = sc.clone();
            s.id = new_scenario_id;
            s.project_id = new_pid.clone();
            s.env_id = s.env_id.as_deref().and_then(|id| env_map.get(id).cloned());
            s.dataset_id = s.dataset_id.as_deref().and_then(|id| dataset_map.get(id).cloned());
            s.steps = steps;
            s.created_at = 0;
            s.updated_at = 0;
            let _ = crate::testing::save_scenario(c, s, now);
        }

        // 13) 定时套件（映射场景/环境/数据集 id；清空上次运行状态）
        for sch in &pkg.schedules {
            let Some(new_scenario_id) = scenario_map.get(&sch.scenario_id).cloned() else {
                continue;
            };
            let mut s = sch.clone();
            s.id = String::new();
            s.project_id = new_pid.clone();
            s.scenario_id = new_scenario_id;
            s.env_id = s.env_id.as_deref().and_then(|id| env_map.get(id).cloned());
            s.dataset_id = s.dataset_id.as_deref().and_then(|id| dataset_map.get(id).cloned());
            s.last_run_at = None;
            s.last_status = String::new();
            s.last_run_id = None;
            s.next_run_at = 0;
            s.created_at = 0;
            s.updated_at = 0;
            let _ = crate::testing::save_schedule(c, s, now);
        }

        // 14) 公共脚本库
        for script in &pkg.common_scripts {
            let mut s = script.clone();
            s.id = String::new();
            s.project_id = new_pid.clone();
            s.created_at = 0;
            s.updated_at = 0;
            let _ = crate::testing::save_common_script(c, s, now);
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
        assert_eq!(pkg.version, 3);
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
    fn v3_roundtrip_carries_model_case_scenario_and_variables() {
        let conn = setup();
        let src = Project {
            id: "p1".into(),
            name: "完整项目".into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &src).unwrap();
        let mut s1 = spec("i1", "p1", None, "创建订单");
        db::upsert_interface(&conn, &mut s1).unwrap();

        // 变量（带敏感标记）
        crate::vars::save_variable(
            &conn,
            crate::vars::Variable {
                project_id: "p1".into(),
                scope: "global".into(),
                owner_id: "p1".into(),
                key: "token".into(),
                value: "secret-value".into(),
                secret: true,
                ..Default::default()
            },
            1,
        )
        .unwrap();

        // 数据模型：schema 中带模型引用注解，导入后必须重写到新模型 id
        crate::docs_c::save_data_model(
            &conn,
            crate::docs_c::DataModel {
                id: "m1".into(),
                project_id: "p1".into(),
                name: "订单".into(),
                schema_json: r#"{"type":"object","x-pulse-model-ref":"m1"}"#.into(),
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let models = crate::docs_c::list_data_models(&conn, "p1").unwrap();
        assert_eq!(models[0].id, "m1");

        // 用例
        crate::cases::save_case(
            &conn,
            crate::cases::TestCase {
                project_id: "p1".into(),
                interface_id: "i1".into(),
                name: "正向".into(),
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let cases = crate::cases::list_cases_by_project(&conn, "p1").unwrap();

        // 数据集 + 场景 + 定时
        let ds = crate::testing::save_dataset(
            &conn,
            crate::testing::TestDataset {
                project_id: "p1".into(),
                name: "数据".into(),
                columns: vec!["orderId".into()],
                rows: vec![vec!["1".into()]],
                ..Default::default()
            },
            1,
        )
        .unwrap();
        crate::testing::save_scenario(
            &conn,
            crate::testing::Scenario {
                project_id: "p1".into(),
                name: "主链路".into(),
                stop_on_failure: true,
                steps: vec![ScenarioStep {
                    id: "st1".into(),
                    kind: "case".into(),
                    ref_id: cases[0].id.clone(),
                    name: "正向".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let scenarios = crate::testing::list_scenarios(&conn, "p1").unwrap();
        crate::testing::save_schedule(
            &conn,
            crate::testing::Schedule {
                project_id: "p1".into(),
                name: "每日".into(),
                scenario_id: scenarios[0].id.clone(),
                dataset_id: Some(ds.id.clone()),
                trigger_type: "daily".into(),
                daily_time: "09:00".into(),
                ..Default::default()
            },
            1,
        )
        .unwrap();

        let pkg = build_package(&conn, "p1", 500).unwrap();
        assert_eq!(pkg.version, 3);
        assert_eq!(pkg.variables.len(), 1);
        assert_eq!(pkg.data_models.len(), 1);
        assert_eq!(pkg.cases.len(), 1);
        assert_eq!(pkg.scenarios.len(), 1);
        assert_eq!(pkg.schedules.len(), 1);
        let text = serde_json::to_string(&pkg).unwrap();
        let parsed: PulsePackage = serde_json::from_str(&text).unwrap();
        let imported = apply_package(&conn, &parsed, 600).unwrap();

        let vars = crate::vars::list_variables(&conn, &imported.id).unwrap();
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].key, "token");
        assert!(vars[0].secret);

        let new_cases = crate::cases::list_cases_by_project(&conn, &imported.id).unwrap();
        assert_eq!(new_cases.len(), 1);
        assert_ne!(new_cases[0].id, cases[0].id);

        let new_models = crate::docs_c::list_data_models(&conn, &imported.id).unwrap();
        assert_eq!(new_models.len(), 1);
        assert!(new_models[0].schema_json.contains(&new_models[0].id));
        assert!(!new_models[0].schema_json.contains("\"m1\""));

        let new_scenarios = crate::testing::list_scenarios(&conn, &imported.id).unwrap();
        assert_eq!(new_scenarios.len(), 1);
        assert_eq!(new_scenarios[0].steps.len(), 1);
        assert_eq!(new_scenarios[0].steps[0].ref_id, new_cases[0].id);

        let new_schedules = crate::testing::list_schedules(&conn, &imported.id).unwrap();
        assert_eq!(new_schedules.len(), 1);
        assert_eq!(new_schedules[0].scenario_id, new_scenarios[0].id);
        assert!(new_schedules[0].dataset_id.is_some());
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
            variables: vec![],
            project_common: None,
            data_models: vec![],
            common_responses: vec![],
            response_examples: vec![],
            interface_scripts: vec![],
            cases: vec![],
            mock_rules: vec![],
            test_datasets: vec![],
            scenarios: vec![],
            schedules: vec![],
            common_scripts: vec![],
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
