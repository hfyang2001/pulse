use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension, Row};

use uuid::Uuid;

use crate::cookies;
use crate::error::{PulseError, PulseResult};
use crate::models::{
    ApiSpec, AppSettings, AuthConfig, BodyField, Cookie, Environment, Folder, FolderDeleteResult,
    HistoryItem, HistoryRequest, HistoryResolved, KV, Project, ProjectTree, ProjectUpdate,
};

/// Latest schema version written to `PRAGMA user_version`.
pub const SCHEMA_VERSION: i64 = 13;

/// Baseline schema (v0): the tables shipped with the first MVP. Fresh databases start here and are
/// upgraded by the sequential migrations below, so new installs and upgraded installs share one path.
const BASELINE: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS interfaces (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  method TEXT NOT NULL,
  url TEXT NOT NULL,
  params TEXT NOT NULL DEFAULT '[]',
  headers TEXT NOT NULL DEFAULT '[]',
  auth TEXT NOT NULL DEFAULT '{"kind":"none","token":"","username":"","password":""}',
  body_type TEXT NOT NULL DEFAULT 'none',
  body TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS environments (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  variables TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS history (
  id TEXT PRIMARY KEY,
  project_id TEXT,
  interface_id TEXT,
  name TEXT NOT NULL DEFAULT '',
  method TEXT NOT NULL,
  url TEXT NOT NULL,
  request_json TEXT NOT NULL,
  status INTEGER,
  ttfb_ms REAL NOT NULL DEFAULT 0,
  total_ms REAL NOT NULL DEFAULT 0,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_interfaces_project ON interfaces(project_id);
CREATE INDEX IF NOT EXISTS idx_environments_project ON environments(project_id);
CREATE INDEX IF NOT EXISTS idx_history_created ON history(created_at DESC);
"#;

/// v1: project icon, arbitrary-depth folders and interface -> folder assignment.
const MIGRATION_V1: &str = r#"
ALTER TABLE projects ADD COLUMN icon TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS folders (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

ALTER TABLE interfaces ADD COLUMN folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_folders_project ON folders(project_id);
CREATE INDEX IF NOT EXISTS idx_folders_parent ON folders(parent_id);
CREATE INDEX IF NOT EXISTS idx_interfaces_folder ON interfaces(folder_id);
"#;

/// v2: structured body extensions on interfaces (raw language, urlencoded/form-data fields,
/// binary file path, GraphQL variables) and the per-project cookie jar.
const MIGRATION_V2: &str = r#"
ALTER TABLE interfaces ADD COLUMN body_raw_lang TEXT NOT NULL DEFAULT '';
ALTER TABLE interfaces ADD COLUMN body_fields TEXT NOT NULL DEFAULT '[]';
ALTER TABLE interfaces ADD COLUMN body_file TEXT NOT NULL DEFAULT '';
ALTER TABLE interfaces ADD COLUMN graphql_variables TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS cookies (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  domain TEXT NOT NULL,
  name TEXT NOT NULL,
  value TEXT NOT NULL DEFAULT '',
  path TEXT NOT NULL DEFAULT '/',
  expires_at INTEGER,
  http_only INTEGER NOT NULL DEFAULT 0,
  secure INTEGER NOT NULL DEFAULT 0,
  same_site TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_cookies_unique ON cookies(project_id, domain, name, path);
CREATE INDEX IF NOT EXISTS idx_cookies_project ON cookies(project_id);
"#;

/// v3: per-interface request overrides + metadata (status/tags/owner) and global app settings.
const MIGRATION_V3: &str = r#"
ALTER TABLE interfaces ADD COLUMN req_timeout_ms INTEGER;
ALTER TABLE interfaces ADD COLUMN req_follow_redirects INTEGER;
ALTER TABLE interfaces ADD COLUMN req_ssl_verify INTEGER;
ALTER TABLE interfaces ADD COLUMN status TEXT NOT NULL DEFAULT '';
ALTER TABLE interfaces ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
ALTER TABLE interfaces ADD COLUMN owner TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"#;

/// v4: Phase C (四级变量 / 项目公共参数 / 数据模型 / 公共响应 / 响应示例) 与
/// Phase D (接口前后置脚本 / 测试用例 / 测试计划报告 / 本地 Mock 规则)。
const MIGRATION_V4: &str = r#"
-- ---------- Phase C ----------
CREATE TABLE IF NOT EXISTS variables (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  scope TEXT NOT NULL DEFAULT 'global',
  owner_id TEXT NOT NULL,
  key TEXT NOT NULL,
  value TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_variables_project ON variables(project_id);
CREATE INDEX IF NOT EXISTS idx_variables_owner ON variables(scope, owner_id);

CREATE TABLE IF NOT EXISTS project_common_params (
  project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
  params TEXT NOT NULL DEFAULT '[]',
  headers TEXT NOT NULL DEFAULT '[]',
  cookies TEXT NOT NULL DEFAULT '[]',
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS data_models (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  schema_json TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_data_models_project ON data_models(project_id);

CREATE TABLE IF NOT EXISTS common_responses (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  status_code INTEGER NOT NULL DEFAULT 200,
  content_type TEXT NOT NULL DEFAULT 'application/json',
  body TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_common_responses_project ON common_responses(project_id);

CREATE TABLE IF NOT EXISTS response_examples (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  interface_id TEXT NOT NULL REFERENCES interfaces(id) ON DELETE CASCADE,
  name TEXT NOT NULL DEFAULT '',
  status_code INTEGER NOT NULL DEFAULT 200,
  content_type TEXT NOT NULL DEFAULT 'application/json',
  body TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_response_examples_interface ON response_examples(interface_id);

-- ---------- Phase D ----------
CREATE TABLE IF NOT EXISTS interface_scripts (
  interface_id TEXT PRIMARY KEY REFERENCES interfaces(id) ON DELETE CASCADE,
  pre_script TEXT NOT NULL DEFAULT '',
  post_script TEXT NOT NULL DEFAULT '',
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cases (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  interface_id TEXT NOT NULL REFERENCES interfaces(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  group_name TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  request_override TEXT NOT NULL DEFAULT '{}',
  assertions TEXT NOT NULL DEFAULT '[]',
  extracts TEXT NOT NULL DEFAULT '[]',
  enabled INTEGER NOT NULL DEFAULT 1,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cases_interface ON cases(interface_id);
CREATE INDEX IF NOT EXISTS idx_cases_project ON cases(project_id);

CREATE TABLE IF NOT EXISTS runs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL DEFAULT '',
  env_id TEXT,
  config TEXT NOT NULL DEFAULT '{}',
  total INTEGER NOT NULL DEFAULT 0,
  passed INTEGER NOT NULL DEFAULT 0,
  failed INTEGER NOT NULL DEFAULT 0,
  errors INTEGER NOT NULL DEFAULT 0,
  duration_ms REAL NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_runs_project ON runs(project_id, created_at DESC);

CREATE TABLE IF NOT EXISTS run_items (
  id TEXT PRIMARY KEY,
  run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL DEFAULT 0,
  interface_id TEXT,
  case_id TEXT,
  name TEXT NOT NULL DEFAULT '',
  method TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL DEFAULT '',
  status INTEGER,
  ttfb_ms REAL NOT NULL DEFAULT 0,
  total_ms REAL NOT NULL DEFAULT 0,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  ok INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  assertions_json TEXT NOT NULL DEFAULT '[]',
  extracts_json TEXT NOT NULL DEFAULT '[]',
  request_json TEXT NOT NULL DEFAULT '{}',
  response_preview TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_run_items_run ON run_items(run_id, seq);

CREATE TABLE IF NOT EXISTS mock_rules (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL DEFAULT '',
  method TEXT NOT NULL DEFAULT 'GET',
  path TEXT NOT NULL DEFAULT '/',
  match_query TEXT NOT NULL DEFAULT '',
  match_headers TEXT NOT NULL DEFAULT '[]',
  status_code INTEGER NOT NULL DEFAULT 200,
  headers TEXT NOT NULL DEFAULT '[]',
  body TEXT NOT NULL DEFAULT '',
  delay_ms INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mock_rules_project ON mock_rules(project_id);
"#;

/// v5: 第 4 步「测试深度」—— 测试数据集 / 测试场景 / 定时套件 / 公共脚本库。
const MIGRATION_V5: &str = r#"
CREATE TABLE IF NOT EXISTS test_datasets (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  columns TEXT NOT NULL DEFAULT '[]',
  rows TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_test_datasets_project ON test_datasets(project_id);

CREATE TABLE IF NOT EXISTS scenarios (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  env_id TEXT REFERENCES environments(id) ON DELETE SET NULL,
  dataset_id TEXT REFERENCES test_datasets(id) ON DELETE SET NULL,
  stop_on_failure INTEGER NOT NULL DEFAULT 1,
  steps TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_scenarios_project ON scenarios(project_id);

CREATE TABLE IF NOT EXISTS schedules (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  scenario_id TEXT NOT NULL REFERENCES scenarios(id) ON DELETE CASCADE,
  env_id TEXT REFERENCES environments(id) ON DELETE SET NULL,
  dataset_id TEXT REFERENCES test_datasets(id) ON DELETE SET NULL,
  trigger_type TEXT NOT NULL DEFAULT 'interval',
  interval_minutes INTEGER NOT NULL DEFAULT 60,
  daily_time TEXT NOT NULL DEFAULT '09:00',
  enabled INTEGER NOT NULL DEFAULT 1,
  last_run_at INTEGER,
  last_status TEXT NOT NULL DEFAULT '',
  last_run_id TEXT,
  next_run_at INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_schedules_project ON schedules(project_id);
CREATE INDEX IF NOT EXISTS idx_schedules_due ON schedules(enabled, next_run_at);

CREATE TABLE IF NOT EXISTS common_scripts (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  code TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_common_scripts_project ON common_scripts(project_id);
"#;

/// v6: 多维环境叠加（environments.kind: base/overlay）与用例渠道/参数变体（cases.channel / variants）。
const MIGRATION_V6: &str = r#"
ALTER TABLE environments ADD COLUMN kind TEXT NOT NULL DEFAULT 'base';
ALTER TABLE cases ADD COLUMN channel TEXT NOT NULL DEFAULT '';
ALTER TABLE cases ADD COLUMN variants TEXT NOT NULL DEFAULT '[]';
"#;

/// v7: 自测报告模块（selftest_reports / selftest_items 两张表）。
const MIGRATION_V7: &str = r#"
CREATE TABLE IF NOT EXISTS selftest_reports (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  version TEXT NOT NULL DEFAULT '',
  env_label TEXT NOT NULL DEFAULT '',
  author TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft',
  summary_note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_selftest_reports_project ON selftest_reports(project_id);

CREATE TABLE IF NOT EXISTS selftest_items (
  id TEXT PRIMARY KEY,
  report_id TEXT NOT NULL REFERENCES selftest_reports(id) ON DELETE CASCADE,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  category TEXT NOT NULL DEFAULT '未分类',
  title TEXT NOT NULL,
  priority TEXT NOT NULL DEFAULT 'P1',
  status TEXT NOT NULL DEFAULT 'pending',
  precondition TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  steps TEXT NOT NULL DEFAULT '[]',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_selftest_items_report ON selftest_items(report_id);
CREATE INDEX IF NOT EXISTS idx_selftest_items_project ON selftest_items(project_id);
"#;

/// v8: 接口设计请求参数结构（interfaces.design_params）与参考响应数据结构（response_examples.schema_json）。
const MIGRATION_V8: &str = r#"
ALTER TABLE interfaces ADD COLUMN design_params TEXT NOT NULL DEFAULT '';
ALTER TABLE response_examples ADD COLUMN schema_json TEXT NOT NULL DEFAULT '';
"#;

/// v9: 用例分类分组（category，默认正向）与多标签（tags JSON 数组）；旧 channel / group_name 自动迁移。
const MIGRATION_V9: &str = r#"
ALTER TABLE cases ADD COLUMN category TEXT NOT NULL DEFAULT '正向';
ALTER TABLE cases ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
UPDATE cases SET category = group_name WHERE trim(group_name) <> '';
UPDATE cases SET tags = '["' || REPLACE(REPLACE(trim(channel), char(92), char(92)||char(92)), char(34), char(92)||char(34)) || '"]' WHERE trim(channel) <> '';
"#;

/// v10: 自测报告评审元数据（分支/Commit/改动说明/遗留风险/结论/变更接口范围，JSON 存 meta_json）。
const MIGRATION_V10: &str = r#"
ALTER TABLE selftest_reports ADD COLUMN meta_json TEXT NOT NULL DEFAULT '{}';
"#;

/// v11: 敏感变量标记（variables.secret）、收藏夹、目录级 Auth/脚本继承（folders 三列）、
/// Mock 数据生成模式（gen_mode / gen_rules / script）与历史筛选复合索引。
const MIGRATION_V11: &str = r#"
ALTER TABLE variables ADD COLUMN secret INTEGER NOT NULL DEFAULT 0;

ALTER TABLE folders ADD COLUMN auth_json TEXT NOT NULL DEFAULT '';
ALTER TABLE folders ADD COLUMN pre_script TEXT NOT NULL DEFAULT '';
ALTER TABLE folders ADD COLUMN post_script TEXT NOT NULL DEFAULT '';

ALTER TABLE mock_rules ADD COLUMN gen_mode TEXT NOT NULL DEFAULT 'static';
ALTER TABLE mock_rules ADD COLUMN gen_rules TEXT NOT NULL DEFAULT '[]';
ALTER TABLE mock_rules ADD COLUMN script TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS favorites (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  kind TEXT NOT NULL DEFAULT 'request',
  ref_id TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL DEFAULT '',
  group_name TEXT NOT NULL DEFAULT '',
  method TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL DEFAULT '',
  payload_json TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_favorites_project ON favorites(project_id, group_name, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_history_project_created ON history(project_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_history_project_status ON history(project_id, status, created_at DESC);
"#;

/// v12: 接口变更记录表（保存/删除接口时记录字段级差异）与参考响应公共响应引用列。
const MIGRATION_V12: &str = r#"
ALTER TABLE response_examples ADD COLUMN common_ref TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS interface_changes (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  interface_id TEXT NOT NULL,
  interface_name TEXT NOT NULL DEFAULT '',
  action TEXT NOT NULL DEFAULT 'update',
  summary TEXT NOT NULL DEFAULT '',
  detail_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_interface_changes_interface ON interface_changes(interface_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_interface_changes_project ON interface_changes(project_id, created_at DESC);
"#;

/// v13: 历史记录保存本次实际发送快照（动态变量已解析的 URL / 请求头（敏感头脱敏）/ 请求体文本）。
const MIGRATION_V13: &str = r#"
ALTER TABLE history ADD COLUMN resolved_request_json TEXT NOT NULL DEFAULT '';
"#;

/// Create baseline tables if missing and run pending migrations.
pub fn init(conn: &Connection) -> PulseResult<()> {
    conn.execute_batch(BASELINE)?;
    migrate(conn)
}

pub fn user_version(conn: &Connection) -> PulseResult<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// True when this database already holds MVP data but predates the schema expected by this binary.
pub fn needs_backup(conn: &Connection) -> PulseResult<bool> {
    if user_version(conn)? >= SCHEMA_VERSION {
        return Ok(false);
    }
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'projects'",
        [],
        |r| r.get(0),
    )?;
    Ok(tables > 0)
}

/// Consistent snapshot of the whole database (safe with WAL) written to `dest`; replaces an older backup.
pub fn backup_to(conn: &Connection, dest: &Path) -> PulseResult<()> {
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    let dest_str = dest.to_string_lossy().to_string();
    conn.execute("VACUUM INTO ?1", params![dest_str])?;
    Ok(())
}

/// Apply every migration newer than the database's `user_version`, each inside its own transaction.
pub fn migrate(conn: &Connection) -> PulseResult<()> {
    let mut v = user_version(conn)?;
    while v < SCHEMA_VERSION {
        let sql = match v {
            0 => MIGRATION_V1,
            1 => MIGRATION_V2,
            2 => MIGRATION_V3,
            3 => MIGRATION_V4,
            4 => MIGRATION_V5,
            5 => MIGRATION_V6,
            6 => MIGRATION_V7,
            7 => MIGRATION_V8,
            8 => MIGRATION_V9,
            9 => MIGRATION_V10,
            10 => MIGRATION_V11,
            11 => MIGRATION_V12,
            12 => MIGRATION_V13,
            _ => return Ok(()),
        };
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let step = conn.execute_batch(sql).and_then(|_| {
            conn.pragma_update(None, "user_version", v + 1).map_err(rusqlite::Error::from)
        });
        match step {
            Ok(()) => conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(e.into());
            }
        }
        v += 1;
    }
    Ok(())
}

pub(crate) fn with_tx<T>(conn: &Connection, f: impl FnOnce(&Connection) -> PulseResult<T>) -> PulseResult<T> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    match f(conn) {
        Ok(v) => {
            conn.execute_batch("COMMIT")?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

// ---------- settings ----------

const SETTINGS_TIMEOUT_KEY: &str = "request_timeout_ms";
const SETTINGS_FOLLOW_KEY: &str = "follow_redirects";
const SETTINGS_SSL_KEY: &str = "ssl_verify";
const SETTINGS_NODE_PATH_KEY: &str = "node_path";
const SETTINGS_JSON_COMMENTS_KEY: &str = "json_comments";

fn parse_setting_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

/// Read global app settings; missing or malformed rows fall back to defaults.
pub fn get_settings(conn: &Connection) -> PulseResult<AppSettings> {
    let mut settings = AppSettings::default();
    let read = |key: &str| -> PulseResult<Option<String>> {
        Ok(conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get::<_, String>(0))
            .optional()?)
    };
    if let Some(raw) = read(SETTINGS_TIMEOUT_KEY)? {
        if let Ok(v) = raw.trim().parse::<i64>() {
            settings.request_timeout_ms = v;
        }
    }
    settings.request_timeout_ms = settings.request_timeout_ms.clamp(0, 600_000);
    if let Some(raw) = read(SETTINGS_FOLLOW_KEY)? {
        if let Some(v) = parse_setting_bool(&raw) {
            settings.follow_redirects = v;
        }
    }
    if let Some(raw) = read(SETTINGS_SSL_KEY)? {
        if let Some(v) = parse_setting_bool(&raw) {
            settings.ssl_verify = v;
        }
    }
    if let Some(raw) = read(SETTINGS_NODE_PATH_KEY)? {
        settings.node_path = raw.trim().to_string();
    }
    if let Some(raw) = read(SETTINGS_JSON_COMMENTS_KEY)? {
        if let Some(v) = parse_setting_bool(&raw) {
            settings.json_comments = v;
        }
    }
    Ok(settings)
}

/// Persist global app settings (timeout clamped to 0..=600000).
pub fn save_settings(conn: &Connection, settings: &AppSettings) -> PulseResult<()> {
    let timeout = settings.request_timeout_ms.clamp(0, 600_000).to_string();
    let follow = if settings.follow_redirects { "1" } else { "0" }.to_string();
    let ssl = if settings.ssl_verify { "1" } else { "0" }.to_string();
    let node_path = settings.node_path.trim().to_string();
    let json_comments = if settings.json_comments { "1" } else { "0" }.to_string();
    for (key, value) in [
        (SETTINGS_TIMEOUT_KEY, timeout),
        (SETTINGS_FOLLOW_KEY, follow),
        (SETTINGS_SSL_KEY, ssl),
        (SETTINGS_NODE_PATH_KEY, node_path),
        (SETTINGS_JSON_COMMENTS_KEY, json_comments),
    ] {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
    }
    Ok(())
}

/// 后台/最小化时是否自动把 WebView2 切到低内存目标模式（默认开启，存 settings KV，默认 "1"）。
pub fn get_background_low_memory(conn: &Connection) -> PulseResult<bool> {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'background_low_memory'", [], |r| r.get(0))
        .optional()?;
    Ok(raw.map(|s| parse_setting_bool(&s).unwrap_or(true)).unwrap_or(true))
}

pub fn set_background_low_memory(conn: &Connection, enabled: bool) -> PulseResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('background_low_memory', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![if enabled { "1" } else { "0" }],
    )?;
    Ok(())
}

// ---------- projects ----------

fn row_to_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
        interface_count: row.get(5)?,
        environment_count: row.get(6)?,
        icon: row.get(7)?,
    })
}

const PROJECT_SELECT: &str = "SELECT p.id, p.name, p.description, p.created_at, p.updated_at,     (SELECT COUNT(*) FROM interfaces i WHERE i.project_id = p.id),     (SELECT COUNT(*) FROM environments e WHERE e.project_id = p.id),     p.icon FROM projects p ";

pub fn list_projects(conn: &Connection) -> PulseResult<Vec<Project>> {
    let sql = format!("{PROJECT_SELECT} ORDER BY p.updated_at DESC, p.created_at DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_project)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_project(conn: &Connection, id: &str) -> PulseResult<Project> {
    let sql = format!("{PROJECT_SELECT} WHERE p.id = ?1");
    conn.query_row(&sql, params![id], row_to_project)
        .map_err(|_| PulseError::NotFound(format!("项目 {id}")))
}

pub fn insert_project(conn: &Connection, p: &Project) -> PulseResult<()> {
    conn.execute(
        "INSERT INTO projects (id, name, description, icon, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![p.id, p.name, p.description, p.icon, p.created_at, p.updated_at],
    )?;
    Ok(())
}

pub fn update_project(conn: &Connection, u: &ProjectUpdate, now: i64) -> PulseResult<Project> {
    let name = u.name.trim();
    if name.is_empty() {
        return Err(PulseError::BadInput("项目名称不能为空".into()));
    }
    let changed = conn.execute(
        "UPDATE projects SET name = ?1, description = ?2, icon = ?3, updated_at = ?4 WHERE id = ?5",
        params![name, u.description.trim(), u.icon, now, u.id],
    )?;
    if changed == 0 {
        return Err(PulseError::NotFound(format!("项目 {}", u.id)));
    }
    get_project(conn, &u.id)
}

pub fn delete_project(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM history WHERE project_id = ?1", params![id])?;
    conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn touch_project(conn: &Connection, id: &str, now: i64) {
    let _ = conn.execute("UPDATE projects SET updated_at = ?1 WHERE id = ?2", params![now, id]);
}

// ---------- folders ----------

fn row_to_folder(row: &Row<'_>) -> rusqlite::Result<Folder> {
    Ok(Folder {
        id: row.get(0)?,
        project_id: row.get(1)?,
        parent_id: row.get(2)?,
        name: row.get(3)?,
        sort_order: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

const FOLDER_SELECT: &str = "SELECT id, project_id, parent_id, name, sort_order, created_at, updated_at FROM folders ";

pub fn list_folders(conn: &Connection, project_id: &str) -> PulseResult<Vec<Folder>> {
    let sql = format!("{FOLDER_SELECT} WHERE project_id = ?1 ORDER BY sort_order ASC, created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_folder)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_folder(conn: &Connection, id: &str) -> PulseResult<Folder> {
    let sql = format!("{FOLDER_SELECT} WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_folder)
        .map_err(|_| PulseError::NotFound(format!("目录 {id}")))
}

/// All folder ids in the subtree rooted at `root_id` (root included). UNION dedups so pre-existing
/// cycles can never make the recursion loop forever.
fn descendant_folder_ids(conn: &Connection, root_id: &str) -> PulseResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE sub(id) AS (
           SELECT id FROM folders WHERE id = ?1
           UNION
           SELECT f.id FROM folders f JOIN sub ON f.parent_id = sub.id
         ) SELECT id FROM sub",
    )?;
    let rows = stmt.query_map(params![root_id], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Would making `new_parent` the parent of `folder_id` create a cycle?
pub fn would_cycle(conn: &Connection, folder_id: &str, new_parent: Option<&str>) -> PulseResult<bool> {
    let Some(pid) = new_parent.filter(|s| !s.is_empty()) else {
        return Ok(false);
    };
    if pid == folder_id {
        return Ok(true);
    }
    Ok(descendant_folder_ids(conn, folder_id)?.iter().any(|id| id == pid))
}

fn next_folder_order(conn: &Connection, project_id: &str, parent_id: Option<&str>) -> PulseResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM folders WHERE project_id = ?1 AND parent_id IS ?2",
        params![project_id, parent_id],
        |r| r.get(0),
    )?)
}

/// Insert a new folder (sort_order assigned at the end of its parent) or update name / parent.
pub fn upsert_folder(conn: &Connection, folder: &mut Folder) -> PulseResult<()> {
    if folder.id.is_empty() {
        return Err(PulseError::BadInput("目录 ID 不能为空".into()));
    }
    if folder.project_id.is_empty() {
        return Err(PulseError::BadInput("目录必须归属于某个项目".into()));
    }
    folder.parent_id = folder.parent_id.take().filter(|s| !s.is_empty());
    if let Some(pid) = folder.parent_id.as_deref() {
        let parent = get_folder(conn, pid).map_err(|_| PulseError::BadInput("父目录不存在".into()))?;
        if parent.project_id != folder.project_id {
            return Err(PulseError::BadInput("父目录不属于当前项目".into()));
        }
        if parent.id == folder.id {
            return Err(PulseError::BadInput("目录不能成为自己的子目录".into()));
        }
    }
    let existing: Option<(Option<String>, i64)> = conn
        .query_row("SELECT parent_id, sort_order FROM folders WHERE id = ?1", params![folder.id], |r| {
            Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?))
        })
        .optional()?;

    match existing {
        None => {
            folder.sort_order = next_folder_order(conn, &folder.project_id, folder.parent_id.as_deref())?;
            conn.execute(
                "INSERT INTO folders (id, project_id, parent_id, name, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    folder.id, folder.project_id, folder.parent_id, folder.name, folder.sort_order,
                    folder.created_at, folder.updated_at
                ],
            )?;
        }
        Some((old_parent, old_order)) => {
            if would_cycle(conn, &folder.id, folder.parent_id.as_deref())? {
                return Err(PulseError::BadInput("不能把目录移动到它自己的子目录下".into()));
            }
            if old_parent != folder.parent_id {
                folder.sort_order = next_folder_order(conn, &folder.project_id, folder.parent_id.as_deref())?;
            } else {
                folder.sort_order = old_order;
            }
            conn.execute(
                "UPDATE folders SET name = ?1, parent_id = ?2, sort_order = ?3, updated_at = ?4 WHERE id = ?5",
                params![folder.name, folder.parent_id, folder.sort_order, folder.updated_at, folder.id],
            )?;
        }
    }
    touch_project(conn, &folder.project_id, folder.updated_at);
    Ok(())
}

/// Delete a folder and all of its descendants. Interfaces inside the subtree are either moved back
/// to the project root (`delete_interfaces = false`) or deleted together with the folders.
pub fn delete_folder(conn: &Connection, id: &str, delete_interfaces: bool, now: i64) -> PulseResult<FolderDeleteResult> {
    let folder = get_folder(conn, id)?;
    let ids = descendant_folder_ids(conn, id)?;
    if ids.is_empty() {
        return Ok(FolderDeleteResult { folders_deleted: 0, interfaces_moved: 0, interfaces_deleted: 0 });
    }
    // count from the collected subtree: ON DELETE CASCADE may remove descendants before their own row
    // is reached, so the DELETE statement's own row count is not a reliable total
    let folders_deleted = ids.len();
    let placeholders = std::iter::repeat("?").take(ids.len()).collect::<Vec<_>>().join(",");
    with_tx(conn, |c| {
        let mut moved = 0usize;
        let mut deleted = 0usize;
        if delete_interfaces {
            deleted = c.execute(
                &format!("DELETE FROM interfaces WHERE folder_id IN ({placeholders})"),
                rusqlite::params_from_iter(ids.iter()),
            )?;
        } else {
            moved = c.execute(
                &format!("UPDATE interfaces SET folder_id = NULL WHERE folder_id IN ({placeholders})"),
                rusqlite::params_from_iter(ids.iter()),
            )?;
        }
        c.execute(
            &format!("DELETE FROM folders WHERE id IN ({placeholders})"),
            rusqlite::params_from_iter(ids.iter()),
        )?;
        touch_project(c, &folder.project_id, now);
        Ok(FolderDeleteResult { folders_deleted, interfaces_moved: moved, interfaces_deleted: deleted })
    })
}

/// Drop a sibling list (folders first, then interfaces) into `parent_id` in the given order.
/// Every listed node is re-parented to `parent_id`; cycles are rejected up front.
pub fn reorder_nodes(
    conn: &Connection,
    project_id: &str,
    parent_id: Option<&str>,
    folders: &[String],
    interfaces: &[String],
    now: i64,
) -> PulseResult<()> {
    let parent_id = parent_id.filter(|s| !s.is_empty());
    if let Some(pid) = parent_id {
        let parent = get_folder(conn, pid).map_err(|_| PulseError::BadInput("目标目录不存在".into()))?;
        if parent.project_id != project_id {
            return Err(PulseError::BadInput("目标目录不属于当前项目".into()));
        }
    }
    for fid in folders {
        let f = get_folder(conn, fid).map_err(|_| PulseError::BadInput(format!("目录 {fid} 不存在")))?;
        if f.project_id != project_id {
            return Err(PulseError::BadInput("目录不属于当前项目".into()));
        }
        if would_cycle(conn, fid, parent_id)? {
            return Err(PulseError::BadInput("不能把目录移动到它自己的子目录下".into()));
        }
    }
    for iid in interfaces {
        let pid: String = conn
            .query_row("SELECT project_id FROM interfaces WHERE id = ?1", params![iid], |r| r.get(0))
            .map_err(|_| PulseError::BadInput(format!("接口 {iid} 不存在")))?;
        if pid != project_id {
            return Err(PulseError::BadInput("接口不属于当前项目".into()));
        }
    }
    with_tx(conn, |c| {
        for (idx, fid) in folders.iter().enumerate() {
            c.execute(
                "UPDATE folders SET parent_id = ?1, sort_order = ?2, updated_at = ?3 WHERE id = ?4",
                params![parent_id, idx as i64, now, fid],
            )?;
        }
        for (idx, iid) in interfaces.iter().enumerate() {
            c.execute(
                "UPDATE interfaces SET folder_id = ?1, sort_order = ?2 WHERE id = ?3",
                params![parent_id, idx as i64, iid],
            )?;
        }
        touch_project(c, project_id, now);
        Ok(())
    })
}

pub fn list_tree(conn: &Connection, project_id: &str) -> PulseResult<ProjectTree> {
    Ok(ProjectTree {
        folders: list_folders(conn, project_id)?,
        interfaces: list_interfaces(conn, project_id)?,
    })
}

// ---------- interfaces ----------

fn parse_json_vec<T: serde::de::DeserializeOwned + Default>(raw: &str) -> T {
    serde_json::from_str(raw).unwrap_or_default()
}

fn row_to_spec(row: &Row<'_>) -> rusqlite::Result<ApiSpec> {
    let params_raw: String = row.get(6)?;
    let headers_raw: String = row.get(7)?;
    let auth_raw: String = row.get(8)?;
    let body_fields_raw: String = row.get(15)?;
    let tags_raw: String = row.get(22)?;
    Ok(ApiSpec {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        method: row.get(3)?,
        url: row.get(4)?,
        params: parse_json_vec::<Vec<KV>>(&params_raw),
        headers: parse_json_vec::<Vec<KV>>(&headers_raw),
        auth: serde_json::from_str::<AuthConfig>(&auth_raw).unwrap_or_default(),
        body_type: row.get(5)?,
        body: row.get(9)?,
        body_raw_lang: row.get(14)?,
        body_fields: parse_json_vec::<Vec<BodyField>>(&body_fields_raw),
        body_file: row.get(16)?,
        graphql_variables: row.get(17)?,
        description: row.get(10)?,
        req_timeout_ms: row.get(18)?,
        req_follow_redirects: row.get::<_, Option<i64>>(19)?.map(|v| v != 0),
        req_ssl_verify: row.get::<_, Option<i64>>(20)?.map(|v| v != 0),
        status: row.get(21)?,
        tags: parse_json_vec::<Vec<String>>(&tags_raw),
        owner: row.get(23)?,
        design_params: serde_json::from_str(&row.get::<_, Option<String>>(24)?.unwrap_or_default()).unwrap_or_default(),
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        folder_id: row.get(13)?,
    })
}

const SPEC_SELECT: &str = "SELECT id, project_id, name, method, url, body_type, params, headers, auth, body, description, created_at, updated_at, folder_id, body_raw_lang, body_fields, body_file, graphql_variables, req_timeout_ms, req_follow_redirects, req_ssl_verify, status, tags, owner, design_params FROM interfaces ";

pub fn list_interfaces(conn: &Connection, project_id: &str) -> PulseResult<Vec<ApiSpec>> {
    let sql = format!("{SPEC_SELECT} WHERE project_id = ?1 ORDER BY sort_order ASC, created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_spec)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_interface(conn: &Connection, id: &str) -> PulseResult<ApiSpec> {
    let sql = format!("{SPEC_SELECT} WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_spec)
        .map_err(|_| PulseError::NotFound(format!("接口 {id}")))
}

fn validate_folder_for_project(conn: &Connection, folder_id: Option<&str>, project_id: &str) -> PulseResult<()> {
    if let Some(fid) = folder_id {
        let folder = get_folder(conn, fid).map_err(|_| PulseError::BadInput("目录不存在".into()))?;
        if folder.project_id != project_id {
            return Err(PulseError::BadInput("目录不属于当前项目".into()));
        }
    }
    Ok(())
}

pub fn upsert_interface(conn: &Connection, spec: &mut ApiSpec) -> PulseResult<()> {
    spec.folder_id = spec.folder_id.take().filter(|s| !s.is_empty());
    validate_folder_for_project(conn, spec.folder_id.as_deref(), &spec.project_id)?;
    let params_json = serde_json::to_string(&spec.params).unwrap_or_else(|_| "[]".into());
    let headers_json = serde_json::to_string(&spec.headers).unwrap_or_else(|_| "[]".into());
    let auth_json = serde_json::to_string(&spec.auth).unwrap_or_else(|_| "{}".into());
    let body_fields_json = serde_json::to_string(&spec.body_fields).unwrap_or_else(|_| "[]".into());
    let tags_json = serde_json::to_string(&spec.tags).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO interfaces (id, project_id, name, method, url, params, headers, auth, body_type, body, body_raw_lang, body_fields, body_file, graphql_variables, description, folder_id, req_timeout_ms, req_follow_redirects, req_ssl_verify, status, tags, owner, sort_order, created_at, updated_at, design_params)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?19, ?20, ?21, ?22, ?23, ?24,
           COALESCE((SELECT MAX(sort_order) + 1 FROM interfaces WHERE project_id = ?2), 0), ?17, ?18, ?25)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           method = excluded.method,
           url = excluded.url,
           params = excluded.params,
           headers = excluded.headers,
           auth = excluded.auth,
           body_type = excluded.body_type,
           body = excluded.body,
           body_raw_lang = excluded.body_raw_lang,
           body_fields = excluded.body_fields,
           body_file = excluded.body_file,
           graphql_variables = excluded.graphql_variables,
           description = excluded.description,
           req_timeout_ms = excluded.req_timeout_ms,
           req_follow_redirects = excluded.req_follow_redirects,
           req_ssl_verify = excluded.req_ssl_verify,
           status = excluded.status,
           tags = excluded.tags,
           owner = excluded.owner,
           updated_at = excluded.updated_at,
           design_params = excluded.design_params",
        params![
            spec.id, spec.project_id, spec.name, spec.method, spec.url, params_json, headers_json, auth_json,
            spec.body_type, spec.body, spec.body_raw_lang, body_fields_json, spec.body_file, spec.graphql_variables,
            spec.description, spec.folder_id, spec.created_at, spec.updated_at,
            spec.req_timeout_ms, spec.req_follow_redirects.map(|b| b as i64), spec.req_ssl_verify.map(|b| b as i64),
            spec.status, tags_json, spec.owner, serde_json::to_string(&spec.design_params).unwrap_or_else(|_| "{}".into())
        ],
    )?;
    touch_project(conn, &spec.project_id, spec.updated_at);
    Ok(())
}

pub fn delete_interface(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM interfaces WHERE id = ?1", params![id])?;
    Ok(())
}

/// Move one interface into `folder_id` (None = project root), appended at the end of the target list.
pub fn move_interface(conn: &Connection, id: &str, folder_id: Option<&str>, now: i64) -> PulseResult<()> {
    let project_id: String = conn
        .query_row("SELECT project_id FROM interfaces WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|_| PulseError::NotFound(format!("接口 {id}")))?;
    let folder_id = folder_id.filter(|s| !s.is_empty());
    validate_folder_for_project(conn, folder_id, &project_id)?;
    let order: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM interfaces WHERE project_id = ?1 AND folder_id IS ?2",
        params![project_id, folder_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE interfaces SET folder_id = ?1, sort_order = ?2 WHERE id = ?3",
        params![folder_id, order, id],
    )?;
    touch_project(conn, &project_id, now);
    Ok(())
}

/// Copy an interface (same folder, name suffixed with " 副本").
pub fn duplicate_interface(conn: &Connection, id: &str, new_id: &str, now: i64) -> PulseResult<ApiSpec> {
    let src = get_interface(conn, id)?;
    let mut copy = ApiSpec {
        id: new_id.to_string(),
        name: format!("{} 副本", src.name),
        created_at: now,
        updated_at: now,
        ..src
    };
    upsert_interface(conn, &mut copy)?;
    Ok(copy)
}

// ---------- environments ----------

fn row_to_env(row: &Row<'_>) -> rusqlite::Result<Environment> {
    let vars_raw: String = row.get(4)?;
    let kind: String = row.get::<_, Option<String>>(6)?.unwrap_or_default();
    Ok(Environment {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        kind: if kind.trim().is_empty() { "base".into() } else { kind.trim().to_string() },
        variables: parse_json_vec::<Vec<KV>>(&vars_raw),
        created_at: row.get(3)?,
        updated_at: row.get(5)?,
    })
}

pub fn list_environments(conn: &Connection, project_id: &str) -> PulseResult<Vec<Environment>> {
    let mut stmt = conn.prepare(
        "SELECT id, project_id, name, created_at, variables, updated_at, kind FROM environments WHERE project_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map(params![project_id], row_to_env)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_environment(conn: &Connection, id: &str) -> PulseResult<Environment> {
    conn.query_row(
        "SELECT id, project_id, name, created_at, variables, updated_at, kind FROM environments WHERE id = ?1",
        params![id],
        row_to_env,
    )
    .map_err(|_| PulseError::NotFound(format!("环境 {id}")))
}

pub fn upsert_environment(conn: &Connection, env: &mut Environment) -> PulseResult<()> {
    let vars_json = serde_json::to_string(&env.variables).unwrap_or_else(|_| "[]".into());
    if env.kind.trim().is_empty() {
        env.kind = "base".into();
    }
    conn.execute(
        "INSERT INTO environments (id, project_id, name, created_at, variables, updated_at, kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, variables = excluded.variables, updated_at = excluded.updated_at, kind = excluded.kind",
        params![env.id, env.project_id, env.name, env.created_at, vars_json, env.updated_at, env.kind],
    )?;
    touch_project(conn, &env.project_id, env.updated_at);
    Ok(())
}

pub fn delete_environment(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM environments WHERE id = ?1", params![id])?;
    Ok(())
}

/// Load enabled variables of an environment into a flat map.
pub fn env_vars(conn: &Connection, env_id: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(env) = get_environment(conn, env_id) {
        for kv in env.variables {
            if kv.enabled && !kv.key.trim().is_empty() {
                map.insert(kv.key.trim().to_string(), kv.value);
            }
        }
    }
    map
}

/// Create or update a single variable of an environment (used by OAuth2 token write-back).
/// Keeps existing variables untouched and keeps the enabled flag of an updated variable.
pub fn set_env_var(conn: &Connection, env_id: &str, key: &str, value: &str) -> PulseResult<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(PulseError::BadInput("环境变量名不能为空".into()));
    }
    let mut env = get_environment(conn, env_id)?;
    let now = chrono::Utc::now().timestamp_millis();
    if let Some(kv) = env.variables.iter_mut().find(|kv| kv.key.trim() == key) {
        kv.value = value.to_string();
    } else {
        env.variables.push(KV {
            key: key.to_string(),
            value: value.to_string(),
            description: String::new(),
            enabled: true,
            secret: false,
        });
    }
    env.updated_at = now;
    upsert_environment(conn, &mut env)
}

// ---------- cookies ----------

fn row_to_cookie(row: &Row<'_>) -> rusqlite::Result<Cookie> {
    Ok(Cookie {
        id: row.get(0)?,
        project_id: row.get(1)?,
        domain: row.get(2)?,
        name: row.get(3)?,
        value: row.get(4)?,
        path: row.get(5)?,
        expires_at: row.get(6)?,
        http_only: row.get::<_, i64>(7)? != 0,
        secure: row.get::<_, i64>(8)? != 0,
        same_site: row.get(9)?,
        enabled: row.get::<_, i64>(10)? != 0,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

const COOKIE_SELECT: &str = "SELECT id, project_id, domain, name, value, path, expires_at, http_only, secure, same_site, enabled, created_at, updated_at FROM cookies ";

pub fn list_cookies(conn: &Connection, project_id: &str) -> PulseResult<Vec<Cookie>> {
    let sql = format!("{COOKIE_SELECT} WHERE project_id = ?1 ORDER BY domain ASC, name ASC, path ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_cookie)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Insert or update a cookie identified by (project_id, domain, name, path).
///
/// An existing row keeps its id and created_at (any id supplied by the caller is ignored for the
/// update), while value/expires_at/flags/same_site/enabled/updated_at are refreshed.
pub fn upsert_cookie(conn: &Connection, cookie: &Cookie, now_ms: i64) -> PulseResult<Cookie> {
    let existing: Option<(String, i64)> = conn
        .query_row(
            "SELECT id, created_at FROM cookies WHERE project_id = ?1 AND domain = ?2 AND name = ?3 AND path = ?4",
            params![cookie.project_id, cookie.domain, cookie.name, cookie.path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let saved = match existing {
        Some((id, created_at)) => {
            let updated_at = now_ms;
            conn.execute(
                "UPDATE cookies SET value = ?1, expires_at = ?2, http_only = ?3, secure = ?4, same_site = ?5, enabled = ?6, updated_at = ?7 WHERE id = ?8",
                params![
                    cookie.value,
                    cookie.expires_at,
                    cookie.http_only as i64,
                    cookie.secure as i64,
                    cookie.same_site,
                    cookie.enabled as i64,
                    updated_at,
                    id
                ],
            )?;
            Cookie {
                id,
                project_id: cookie.project_id.clone(),
                domain: cookie.domain.clone(),
                name: cookie.name.clone(),
                value: cookie.value.clone(),
                path: cookie.path.clone(),
                expires_at: cookie.expires_at,
                http_only: cookie.http_only,
                secure: cookie.secure,
                same_site: cookie.same_site.clone(),
                enabled: cookie.enabled,
                created_at,
                updated_at,
            }
        }
        None => {
            let id = if cookie.id.trim().is_empty() {
                Uuid::new_v4().to_string()
            } else {
                cookie.id.clone()
            };
            conn.execute(
                "INSERT INTO cookies (id, project_id, domain, name, value, path, expires_at, http_only, secure, same_site, enabled, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    id,
                    cookie.project_id,
                    cookie.domain,
                    cookie.name,
                    cookie.value,
                    cookie.path,
                    cookie.expires_at,
                    cookie.http_only as i64,
                    cookie.secure as i64,
                    cookie.same_site,
                    cookie.enabled as i64,
                    now_ms,
                    now_ms
                ],
            )?;
            Cookie {
                id,
                project_id: cookie.project_id.clone(),
                domain: cookie.domain.clone(),
                name: cookie.name.clone(),
                value: cookie.value.clone(),
                path: cookie.path.clone(),
                expires_at: cookie.expires_at,
                http_only: cookie.http_only,
                secure: cookie.secure,
                same_site: cookie.same_site.clone(),
                enabled: cookie.enabled,
                created_at: now_ms,
                updated_at: now_ms,
            }
        }
    };
    Ok(saved)
}

pub fn delete_cookie(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM cookies WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn clear_cookies(conn: &Connection, project_id: &str) -> PulseResult<usize> {
    let n = conn.execute("DELETE FROM cookies WHERE project_id = ?1", params![project_id])?;
    Ok(n)
}

/// Delete one cookie by its natural key (used when a `Set-Cookie` marks a cookie as expired).
pub fn delete_cookie_by_key(
    conn: &Connection,
    project_id: &str,
    domain: &str,
    name: &str,
    path: &str,
) -> PulseResult<usize> {
    let n = conn.execute(
        "DELETE FROM cookies WHERE project_id = ?1 AND domain = ?2 AND name = ?3 AND path = ?4",
        params![project_id, domain, name, path],
    )?;
    Ok(n)
}

/// Candidate cookies for a request URL: enabled, unexpired, secure only over https, domain/path
/// matched in Rust (never via SQL wildcards), ordered by path length descending.
pub fn cookie_candidates_for_url(
    conn: &Connection,
    project_id: &str,
    host: &str,
    path: &str,
    is_https: bool,
    now_ms: i64,
) -> PulseResult<Vec<Cookie>> {
    let sql = format!(
        "{COOKIE_SELECT} WHERE project_id = ?1 AND enabled = 1 AND (expires_at IS NULL OR expires_at > ?2) AND secure <= ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id, now_ms, if is_https { 1i64 } else { 0i64 }], row_to_cookie)?;
    let request_path = if path.is_empty() { "/" } else { path };
    let mut out = Vec::new();
    for r in rows {
        let c = r?;
        if cookies::domain_matches(host, &c.domain) && cookies::path_matches(request_path, &c.path) {
            out.push(c);
        }
    }
    out.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

// ---------- history ----------

pub struct NewHistory<'a> {
    pub id: &'a str,
    pub project_id: Option<&'a str>,
    pub interface_id: Option<&'a str>,
    pub name: &'a str,
    pub method: &'a str,
    pub url: &'a str,
    pub request_json: &'a str,
    /// 本次实际发送快照的 JSON（空串表示不保存，如旧测试 / 导入数据）。
    pub resolved_request_json: &'a str,
    pub status: Option<i64>,
    pub ttfb_ms: f64,
    pub total_ms: f64,
    pub size_bytes: i64,
    pub error: Option<&'a str>,
    pub created_at: i64,
}

pub fn insert_history(conn: &Connection, h: &NewHistory<'_>) -> PulseResult<()> {
    conn.execute(
        "INSERT INTO history (id, project_id, interface_id, name, method, url, request_json, resolved_request_json, status, ttfb_ms, total_ms, size_bytes, error, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            h.id, h.project_id, h.interface_id, h.name, h.method, h.url, h.request_json, h.resolved_request_json, h.status,
            h.ttfb_ms, h.total_ms, h.size_bytes, h.error, h.created_at
        ],
    )?;
    // keep history bounded so the local database never balloons
    let _ = conn.execute(
        "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY created_at DESC LIMIT 2000)",
        [],
    );
    Ok(())
}

fn row_to_history(row: &Row<'_>) -> rusqlite::Result<HistoryItem> {
    let request_json: String = row.get(11)?;
    let resolved_json: String = row.get(13)?;
    let resolved = if resolved_json.trim().is_empty() {
        None
    } else {
        serde_json::from_str::<HistoryResolved>(&resolved_json).ok()
    };
    Ok(HistoryItem {
        id: row.get(0)?,
        project_id: row.get(1)?,
        interface_id: row.get(2)?,
        name: row.get(3)?,
        method: row.get(4)?,
        url: row.get(5)?,
        status: row.get::<_, Option<i64>>(6)?.map(|s| s as u16),
        ttfb_ms: row.get(7)?,
        total_ms: row.get(8)?,
        size_bytes: row.get(9)?,
        error: row.get(10)?,
        created_at: row.get(12)?,
        request: serde_json::from_str::<HistoryRequest>(&request_json).unwrap_or(HistoryRequest {
            method: String::new(),
            url: String::new(),
            headers: Vec::new(),
            auth: AuthConfig::default(),
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
            body_fields: Vec::new(),
            body_file: String::new(),
            graphql_variables: String::new(),
        }),
        resolved,
    })
}

const HISTORY_SELECT: &str = "SELECT id, project_id, interface_id, name, method, url, status, ttfb_ms, total_ms, size_bytes, error, request_json, created_at, resolved_request_json FROM history ";

pub fn list_history(conn: &Connection, project_id: Option<&str>, limit: u32) -> PulseResult<Vec<HistoryItem>> {
    let limit = limit.clamp(1, 2000) as i64;
    let mut out = Vec::new();
    if let Some(pid) = project_id {
        let sql = format!("{HISTORY_SELECT} WHERE project_id = ?1 ORDER BY created_at DESC LIMIT ?2");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![pid, limit], row_to_history)?;
        for r in rows {
            out.push(r?);
        }
    } else {
        let sql = format!("{HISTORY_SELECT} ORDER BY created_at DESC LIMIT ?1");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit], row_to_history)?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(out)
}

pub fn delete_history_item(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM history WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn clear_history(conn: &Connection, project_id: Option<&str>) -> PulseResult<usize> {
    let n = match project_id {
        Some(pid) => conn.execute("DELETE FROM history WHERE project_id = ?1", params![pid])?,
        None => conn.execute("DELETE FROM history", [])?,
    };
    Ok(n)
}

/// 历史服务端筛选条件（关键字 / 方法 / 状态段 / 失败请求 / 时间范围 / 分页）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryFilter {
    pub project_id: Option<String>,
    pub keyword: String,
    pub method: String,
    pub status_min: Option<u16>,
    pub status_max: Option<u16>,
    pub error_only: bool,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    pub total: u32,
}

fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// 把筛选条件编译成 WHERE 子句 + 绑定参数；关键字对名称 / URL / 方法 / 状态码做不区分大小写匹配。
fn history_where(filter: &HistoryFilter) -> (String, Vec<rusqlite::types::Value>) {
    use rusqlite::types::Value as V;
    let mut conds: Vec<String> = Vec::new();
    let mut args: Vec<V> = Vec::new();
    if let Some(pid) = filter.project_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        conds.push("project_id = ?".into());
        args.push(V::Text(pid.to_string()));
    }
    let method = filter.method.trim().to_ascii_uppercase();
    if !method.is_empty() {
        conds.push("UPPER(method) = ?".into());
        args.push(V::Text(method));
    }
    if filter.error_only {
        conds.push("status IS NULL".into());
    } else {
        if let Some(min) = filter.status_min {
            conds.push("status IS NOT NULL AND status >= ?".into());
            args.push(V::Integer(min as i64));
        }
        if let Some(max) = filter.status_max {
            conds.push("status IS NOT NULL AND status <= ?".into());
            args.push(V::Integer(max as i64));
        }
    }
    if let Some(from) = filter.from.filter(|v| *v > 0) {
        conds.push("created_at >= ?".into());
        args.push(V::Integer(from));
    }
    if let Some(to) = filter.to.filter(|v| *v > 0) {
        conds.push("created_at <= ?".into());
        args.push(V::Integer(to));
    }
    let kw = filter.keyword.trim().to_ascii_lowercase();
    if !kw.is_empty() {
        let like = format!("%{}%", escape_like(&kw));
        conds.push(
            "(LOWER(name) LIKE ? ESCAPE '\\' OR LOWER(url) LIKE ? ESCAPE '\\' OR LOWER(method) LIKE ? ESCAPE '\\' OR COALESCE(CAST(status AS TEXT), 'err') LIKE ? ESCAPE '\\')".into(),
        );
        for _ in 0..4 {
            args.push(V::Text(like.clone()));
        }
    }
    let clause = if conds.is_empty() { String::new() } else { format!("WHERE {}", conds.join(" AND ")) };
    (clause, args)
}

/// 服务端分页查询历史：避免前端一次性拉全量后自行过滤，万级历史也能稳定响应。
pub fn history_page(conn: &Connection, filter: &HistoryFilter) -> PulseResult<HistoryPage> {
    let (where_sql, args) = history_where(filter);
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM history {where_sql}"),
        rusqlite::params_from_iter(args.iter()),
        |r| r.get(0),
    )?;
    let limit = if filter.limit == 0 { 100 } else { filter.limit.min(2000) } as i64;
    let offset = filter.offset as i64;
    let sql = format!("{HISTORY_SELECT} {where_sql} ORDER BY created_at DESC, rowid DESC LIMIT ? OFFSET ?");
    let mut page_args = args;
    page_args.push(rusqlite::types::Value::Integer(limit));
    page_args.push(rusqlite::types::Value::Integer(offset));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(page_args.iter()), row_to_history)?;
    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }
    Ok(HistoryPage { items, total: total.max(0) as u32 })
}

/// 按当前筛选条件清空历史（不传筛选等价于清空项目全部历史）。
pub fn clear_history_filtered(conn: &Connection, filter: &HistoryFilter) -> PulseResult<usize> {
    let (where_sql, args) = history_where(filter);
    let n = conn.execute(
        &format!("DELETE FROM history {where_sql}"),
        rusqlite::params_from_iter(args.iter()),
    )?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        init(&conn).unwrap();
        conn
    }

    fn project(id: &str, name: &str) -> Project {
        Project {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        }
    }

    fn folder(id: &str, pid: &str, parent: Option<&str>, name: &str) -> Folder {
        Folder {
            id: id.into(),
            project_id: pid.into(),
            parent_id: parent.map(|s| s.to_string()),
            name: name.into(),
            sort_order: 0,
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
        }
    }

    #[test]
    fn crud_roundtrip_and_cascade() {
        let conn = setup();

        let p = project("p1", "Demo");
        insert_project(&conn, &p).unwrap();

        let mut s = spec("i1", "p1", None, "Get");
        s.params = vec![KV::pair("a", "1")];
        upsert_interface(&conn, &mut s).unwrap();
        let list = list_interfaces(&conn, "p1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].params[0].value, "1");
        assert_eq!(list_projects(&conn).unwrap()[0].interface_count, 1);

        let mut env = Environment {
            kind: "base".into(),
            id: "e1".into(),
            project_id: "p1".into(),
            name: "dev".into(),
            variables: vec![KV::pair("baseUrl", "http://x")],
            created_at: 1,
            updated_at: 1,
        };
        upsert_environment(&conn, &mut env).unwrap();
        assert_eq!(env_vars(&conn, "e1").get("baseUrl").map(String::as_str), Some("http://x"));

        s.name = "Renamed".into();
        upsert_interface(&conn, &mut s).unwrap();
        assert_eq!(list_interfaces(&conn, "p1").unwrap()[0].name, "Renamed");
        // editing an interface must not silently drop its folder assignment
        let mut s2 = get_interface(&conn, "i1").unwrap();
        s2.name = "Again".into();
        upsert_interface(&conn, &mut s2).unwrap();
        assert_eq!(get_interface(&conn, "i1").unwrap().folder_id, None);

        insert_history(
            &conn,
            &NewHistory {
                id: "h1",
                project_id: Some("p1"),
                interface_id: Some("i1"),
                name: "Renamed",
                method: "GET",
                url: "https://example.com",
                request_json: r#"{"method":"GET","url":"https://example.com","headers":[],"auth":{"kind":"none","token":"","username":"","password":""},"bodyType":"none","body":""}"#,
                resolved_request_json: "",
                status: Some(200),
                ttfb_ms: 1.0,
                total_ms: 2.0,
                size_bytes: 10,
                error: None,
                created_at: 5,
            },
        )
        .unwrap();
        let hist = list_history(&conn, Some("p1"), 10).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].status, Some(200));
        assert_eq!(hist[0].request.url, "https://example.com");

        delete_project(&conn, "p1").unwrap();
        assert_eq!(list_interfaces(&conn, "p1").unwrap().len(), 0);
        assert_eq!(list_environments(&conn, "p1").unwrap().len(), 0);
        assert_eq!(list_history(&conn, Some("p1"), 10).unwrap().len(), 0);
    }

    #[test]
    fn history_page_filters_and_clears_by_filter() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        insert_project(&conn, &project("p2", "Other")).unwrap();
        let req = r#"{"method":"GET","url":"https://example.com","headers":[],"auth":{"kind":"none"},"bodyType":"none","body":""}"#;
        let rows = [
            ("h1", "p1", "GET", "/api/order/create", Some(200), 100),
            ("h2", "p1", "POST", "/api/order/create", Some(500), 200),
            ("h3", "p1", "POST", "/api/stock", None, 300),
            ("h4", "p1", "DELETE", "/api/order/cancel", Some(404), 400),
            ("h5", "p2", "GET", "/api/order", Some(200), 500),
        ];
        for (id, pid, method, url, status, ts) in rows {
            insert_history(
                &conn,
                &NewHistory {
                    id,
                    project_id: Some(pid),
                    interface_id: None,
                    name: "x",
                    method,
                    url,
                    request_json: req,
                    resolved_request_json: "",
                    status,
                    ttfb_ms: 1.0,
                    total_ms: 1.0,
                    size_bytes: 1,
                    error: None,
                    created_at: ts,
                },
            )
            .unwrap();
        }
        let page = history_page(
            &conn,
            &HistoryFilter { project_id: Some("p1".into()), keyword: "order".into(), method: "POST".into(), ..Default::default() },
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, "h2");

        let page = history_page(
            &conn,
            &HistoryFilter { project_id: Some("p1".into()), status_min: Some(400), status_max: Some(599), ..Default::default() },
        )
        .unwrap();
        assert_eq!(page.total, 2);

        let page = history_page(
            &conn,
            &HistoryFilter { project_id: Some("p1".into()), error_only: true, ..Default::default() },
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, "h3");

        let page = history_page(
            &conn,
            &HistoryFilter { project_id: Some("p1".into()), limit: 2, offset: 1, ..Default::default() },
        )
        .unwrap();
        assert_eq!(page.total, 4);
        assert_eq!(page.items.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), vec!["h3", "h2"]);

        let n = clear_history_filtered(
            &conn,
            &HistoryFilter { project_id: Some("p1".into()), method: "POST".into(), ..Default::default() },
        )
        .unwrap();
        assert_eq!(n, 2);
        assert_eq!(history_page(&conn, &HistoryFilter { project_id: Some("p1".into()), ..Default::default() }).unwrap().total, 2);
        assert_eq!(history_page(&conn, &HistoryFilter { project_id: Some("p2".into()), ..Default::default() }).unwrap().total, 1);
    }

    #[test]
    fn keeps_folder_assignment_when_editing_interface() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        let mut f = folder("f1", "p1", None, "目录");
        upsert_folder(&conn, &mut f).unwrap();
        let mut s = spec("i1", "p1", Some("f1"), "接口");
        upsert_interface(&conn, &mut s).unwrap();
        // a stale editor copy carrying folder_id = None must not un-file the interface
        let mut stale = spec("i1", "p1", None, "接口改名");
        upsert_interface(&conn, &mut stale).unwrap();
        let saved = get_interface(&conn, "i1").unwrap();
        assert_eq!(saved.name, "接口改名");
        assert_eq!(saved.folder_id.as_deref(), Some("f1"));
    }

    #[test]
    fn migrates_legacy_v0_database_and_backs_up() {
        let base = std::env::temp_dir().join(format!("pulse-mig-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let db_path = base.join("pulse.db");
        let bak_path = base.join("pulse.db.bak");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(BASELINE).unwrap();
            conn.execute("INSERT INTO projects (id, name, description, created_at, updated_at) VALUES ('p1', 'Legacy', '', 1, 1)", []).unwrap();
            conn.execute(
                "INSERT INTO interfaces (id, project_id, name, method, url, sort_order, created_at, updated_at) VALUES ('i1', 'p1', 'Old API', 'GET', 'https://example.com', 0, 1, 1)",
                [],
            )
            .unwrap();
            assert_eq!(user_version(&conn).unwrap(), 0);
            assert!(needs_backup(&conn).unwrap());
            backup_to(&conn, &bak_path).unwrap();
            assert!(bak_path.exists());

            init(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
            assert!(!needs_backup(&conn).unwrap());

            // old rows survive, new columns default to empty / NULL
            let p = get_project(&conn, "p1").unwrap();
            assert_eq!(p.name, "Legacy");
            assert_eq!(p.icon, "");
            let specs = list_interfaces(&conn, "p1").unwrap();
            assert_eq!(specs.len(), 1);
            assert_eq!(specs[0].name, "Old API");
            assert_eq!(specs[0].folder_id, None);
            // v2 body 扩展列对旧行取默认值
            assert_eq!(specs[0].body_raw_lang, "");
            assert!(specs[0].body_fields.is_empty());
            assert_eq!(specs[0].body_file, "");
            assert_eq!(specs[0].graphql_variables, "");

            // the new schema is usable right away
            let mut f = folder("f1", "p1", None, "Root");
            upsert_folder(&conn, &mut f).unwrap();
            move_interface(&conn, "i1", Some("f1"), 10).unwrap();
            assert_eq!(get_interface(&conn, "i1").unwrap().folder_id.as_deref(), Some("f1"));
            // running init again is a no-op
            init(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
        }
        // the safety copy is a complete, readable database of the pre-migration state
        let bak = Connection::open(&bak_path).unwrap();
        let n: i64 = bak.query_row("SELECT COUNT(*) FROM interfaces", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(user_version(&bak).unwrap(), 0);
        drop(bak);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", db_path.to_string_lossy(), suffix));
        }
        let _ = std::fs::remove_file(&bak_path);
        let _ = std::fs::remove_dir(&base);
    }

    #[test]
    fn folder_tree_crud_validation_and_cascade() {
        let conn = setup();
        insert_project(&conn, &project("p1", "P1")).unwrap();
        insert_project(&conn, &project("p2", "P2")).unwrap();

        for mut f in [
            folder("a", "p1", None, "用户"),
            folder("b", "p1", Some("a"), "资料"),
            folder("c", "p1", Some("b"), "头像"),
            folder("x", "p1", None, "订单"),
            folder("z", "p2", None, "其他项目"),
        ] {
            upsert_folder(&conn, &mut f).unwrap();
        }
        let list = list_folders(&conn, "p1").unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(get_folder(&conn, "a").unwrap().sort_order, 0);
        assert_eq!(get_folder(&conn, "x").unwrap().sort_order, 1);
        assert_eq!(get_folder(&conn, "b").unwrap().parent_id.as_deref(), Some("a"));
        assert_eq!(get_folder(&conn, "c").unwrap().sort_order, 0);

        for mut s in [
            spec("i1", "p1", Some("c"), "头像1"),
            spec("i2", "p1", Some("b"), "资料1"),
            spec("i3", "p1", None, "根接口"),
            spec("i4", "p2", Some("z"), "别的项目"),
        ] {
            upsert_interface(&conn, &mut s).unwrap();
        }
        let tree = list_tree(&conn, "p1").unwrap();
        assert_eq!(tree.folders.len(), 4);
        assert_eq!(tree.interfaces.len(), 3);
        assert_eq!(tree.interfaces.iter().find(|s| s.id == "i1").unwrap().folder_id.as_deref(), Some("c"));

        // cross-project parent / folder is rejected
        let mut bad = folder("bad", "p1", Some("z"), "非法");
        assert!(upsert_folder(&conn, &mut bad).is_err());
        let mut bad_spec = spec("bad", "p1", Some("z"), "非法接口");
        assert!(upsert_interface(&conn, &mut bad_spec).is_err());

        // cycle: a under its grandchild c, and self-parenting
        let mut a = get_folder(&conn, "a").unwrap();
        a.parent_id = Some("c".into());
        assert!(upsert_folder(&conn, &mut a).is_err());
        assert!(would_cycle(&conn, "a", Some("c")).unwrap());
        assert!(would_cycle(&conn, "c", Some("c")).unwrap());
        assert!(!would_cycle(&conn, "a", Some("x")).unwrap());
        let mut selfp = get_folder(&conn, "x").unwrap();
        selfp.parent_id = Some("x".into());
        assert!(upsert_folder(&conn, &mut selfp).is_err());

        // rename keeps parent and order
        let mut x = get_folder(&conn, "x").unwrap();
        x.name = "订单中心".into();
        upsert_folder(&conn, &mut x).unwrap();
        assert_eq!(get_folder(&conn, "x").unwrap().name, "订单中心");
        assert_eq!(get_folder(&conn, "x").unwrap().sort_order, 1);
        assert_eq!(get_folder(&conn, "x").unwrap().parent_id, None);

        // delete middle folder: subtree (b + c) removed, its interfaces move back to root
        let res = delete_folder(&conn, "b", false, 99).unwrap();
        assert_eq!(res.folders_deleted, 2);
        assert_eq!(res.interfaces_moved, 2);
        assert_eq!(res.interfaces_deleted, 0);
        let remaining: Vec<String> = list_folders(&conn, "p1").unwrap().into_iter().map(|f| f.id).collect();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.contains(&"a".to_string()) && remaining.contains(&"x".to_string()));
        let after = list_tree(&conn, "p1").unwrap();
        assert_eq!(after.interfaces.iter().find(|s| s.id == "i1").unwrap().folder_id, None);
        assert_eq!(after.interfaces.iter().find(|s| s.id == "i2").unwrap().folder_id, None);
        // other project untouched
        assert_eq!(list_interfaces(&conn, "p2").unwrap()[0].folder_id.as_deref(), Some("z"));
        assert_eq!(list_folders(&conn, "p2").unwrap().len(), 1);

        // deleting a folder with delete_interfaces removes its interfaces
        let mut deep = folder("d1", "p1", None, "待删");
        upsert_folder(&conn, &mut deep).unwrap();
        let mut s9 = spec("i9", "p1", Some("d1"), "临时");
        upsert_interface(&conn, &mut s9).unwrap();
        let res2 = delete_folder(&conn, "d1", true, 100).unwrap();
        assert_eq!(res2.folders_deleted, 1);
        assert_eq!(res2.interfaces_deleted, 1);
        assert!(get_interface(&conn, "i9").is_err());

        // deleting the project cascades to folders
        delete_project(&conn, "p1").unwrap();
        assert_eq!(list_folders(&conn, "p1").unwrap().len(), 0);
    }

    #[test]
    fn reorder_move_and_duplicate() {
        let conn = setup();
        insert_project(&conn, &project("p1", "P1")).unwrap();
        insert_project(&conn, &project("p2", "P2")).unwrap();
        for mut f in [
            folder("a", "p1", None, "A"),
            folder("x", "p1", None, "X"),
            folder("a1", "p1", Some("a"), "A1"),
            folder("z", "p2", None, "Z"),
        ] {
            upsert_folder(&conn, &mut f).unwrap();
        }
        for mut s in [spec("i1", "p1", None, "一"), spec("i2", "p1", None, "二"), spec("i4", "p2", None, "四")] {
            upsert_interface(&conn, &mut s).unwrap();
        }

        // reorder roots: X before A; interfaces: i2 before i1
        reorder_nodes(&conn, "p1", None, &["x".into(), "a".into()], &["i2".into(), "i1".into()], 10).unwrap();
        assert_eq!(get_folder(&conn, "x").unwrap().sort_order, 0);
        assert_eq!(get_folder(&conn, "a").unwrap().sort_order, 1);
        let specs = list_interfaces(&conn, "p1").unwrap();
        assert_eq!(specs.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), vec!["i2", "i1"]);

        // re-parent via the ordered list: a1 stays under a, i1 + i2 move into folder a
        reorder_nodes(&conn, "p1", Some("a"), &["a1".into()], &["i1".into(), "i2".into()], 11).unwrap();
        let tree = list_tree(&conn, "p1").unwrap();
        assert!(tree.interfaces.iter().all(|s| s.folder_id.as_deref() == Some("a")));
        let in_a: Vec<&str> = tree.interfaces.iter().filter(|s| s.folder_id.as_deref() == Some("a")).map(|s| s.id.as_str()).collect();
        assert_eq!(in_a, vec!["i1", "i2"]);
        assert_eq!(get_folder(&conn, "a1").unwrap().parent_id.as_deref(), Some("a"));

        // cycles, foreign folders / interfaces and foreign parents are rejected without side effects
        assert!(reorder_nodes(&conn, "p1", Some("a1"), &["a".into()], &[], 12).is_err());
        assert!(reorder_nodes(&conn, "p1", Some("z"), &[], &[], 12).is_err());
        assert!(reorder_nodes(&conn, "p1", None, &["z".into()], &[], 12).is_err());
        assert!(reorder_nodes(&conn, "p1", None, &[], &["i4".into()], 12).is_err());
        assert_eq!(get_folder(&conn, "a").unwrap().parent_id, None);
        assert_eq!(get_interface(&conn, "i4").unwrap().folder_id, None);

        // move_interface: into folder X, back to root, cross-project rejected
        move_interface(&conn, "i1", Some("x"), 13).unwrap();
        assert_eq!(get_interface(&conn, "i1").unwrap().folder_id.as_deref(), Some("x"));
        move_interface(&conn, "i1", None, 14).unwrap();
        assert_eq!(get_interface(&conn, "i1").unwrap().folder_id, None);
        assert!(move_interface(&conn, "i1", Some("z"), 15).is_err());
        assert!(move_interface(&conn, "missing", None, 15).is_err());

        // duplicate keeps folder + payload and gets a fresh id/name
        let src = get_interface(&conn, "i2").unwrap();
        let copy = duplicate_interface(&conn, "i2", "i2-copy", 20).unwrap();
        assert_eq!(copy.id, "i2-copy");
        assert_eq!(copy.name, "二 副本");
        assert_eq!(copy.folder_id, src.folder_id);
        assert_eq!(copy.project_id, "p1");
        assert_eq!(list_interfaces(&conn, "p1").unwrap().len(), 3);
        assert_eq!(get_interface(&conn, "i2").unwrap().name, "二");
        assert!(duplicate_interface(&conn, "missing", "x", 20).is_err());
    }

    #[test]
    fn update_project_fields() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Old")).unwrap();
        let updated = update_project(
            &conn,
            &ProjectUpdate { id: "p1".into(), name: "  新名字 ".into(), description: " 描述 ".into(), icon: "🚀".into() },
            77,
        )
        .unwrap();
        assert_eq!(updated.name, "新名字");
        assert_eq!(updated.description, "描述");
        assert_eq!(updated.icon, "🚀");
        assert_eq!(updated.updated_at, 77);
        assert_eq!(list_projects(&conn).unwrap()[0].icon, "🚀");
        assert!(update_project(&conn, &ProjectUpdate { id: "p1".into(), name: "  ".into(), description: String::new(), icon: String::new() }, 78).is_err());
        assert!(update_project(&conn, &ProjectUpdate { id: "nope".into(), name: "x".into(), description: String::new(), icon: String::new() }, 78).is_err());
        assert_eq!(get_project(&conn, "p1").unwrap().updated_at, 77);
    }

    #[test]
    fn set_env_var_appends_and_updates_variables() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        let mut env = Environment {
            kind: "base".into(),
            id: "e1".into(),
            project_id: "p1".into(),
            name: "dev".into(),
            variables: vec![
                KV::pair("baseUrl", "http://x"),
                KV { key: "accessToken".into(), value: "old".into(), description: String::new(), enabled: true, secret: false },
                KV { key: "disabledFlag".into(), value: "1".into(), description: String::new(), enabled: false, secret: false },
            ],
            created_at: 1,
            updated_at: 1,
        };
        upsert_environment(&conn, &mut env).unwrap();

        // 更新已有变量值，保留其余变量与 enabled 状态
        set_env_var(&conn, "e1", "accessToken", "new-token").unwrap();
        let after = get_environment(&conn, "e1").unwrap();
        assert_eq!(after.variables.len(), 3);
        let updated = after.variables.iter().find(|kv| kv.key == "accessToken").unwrap();
        assert_eq!(updated.value, "new-token");
        assert!(updated.enabled);
        assert_eq!(after.variables.iter().find(|kv| kv.key == "baseUrl").unwrap().value, "http://x");
        assert!(!after.variables.iter().find(|kv| kv.key == "disabledFlag").unwrap().enabled);
        assert!(after.updated_at > 1);

        // 新增变量（默认 enabled，key 去除首尾空白）
        set_env_var(&conn, "e1", "  refreshToken  ", "ref-9").unwrap();
        let after2 = get_environment(&conn, "e1").unwrap();
        assert_eq!(after2.variables.len(), 4);
        let added = after2.variables.iter().find(|kv| kv.key == "refreshToken").expect("appended variable");
        assert_eq!(added.value, "ref-9");
        assert!(added.enabled);
        assert_eq!(env_vars(&conn, "e1").get("accessToken").map(String::as_str), Some("new-token"));
        assert_eq!(env_vars(&conn, "e1").get("refreshToken").map(String::as_str), Some("ref-9"));

        // 环境不存在 → NotFound
        let err = set_env_var(&conn, "missing-env", "k", "v").unwrap_err();
        assert!(matches!(err, PulseError::NotFound(_)));

        // 空变量名 → 参数错误
        assert!(set_env_var(&conn, "e1", "   ", "v").is_err());
    }

    fn cookie(pid: &str, domain: &str, name: &str, path: &str, value: &str) -> Cookie {
        Cookie {
            project_id: pid.into(),
            domain: domain.into(),
            name: name.into(),
            path: path.into(),
            value: value.into(),
            ..Default::default()
        }
    }

    #[test]
    fn migrates_v1_database_to_v2_preserving_data() {
        let base = std::env::temp_dir().join(format!("pulse-mig-v1-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let db_path = base.join("pulse.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(BASELINE).unwrap();
            conn.execute_batch(MIGRATION_V1).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, description, icon, created_at, updated_at) VALUES ('p1', 'V1', 'd', '🚀', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO interfaces (id, project_id, name, method, url, body_type, body, description, folder_id, sort_order, created_at, updated_at) VALUES ('i1', 'p1', 'Old API', 'POST', 'https://example.com', 'json', '{\"a\":1}', 'desc', NULL, 0, 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO environments (id, project_id, name, variables, created_at, updated_at) VALUES ('e1', 'p1', 'dev', '[]', 1, 1)",
                [],
            )
            .unwrap();
            assert_eq!(user_version(&conn).unwrap(), 1);
            assert!(needs_backup(&conn).unwrap());

            // 只跑 migrate：v1 → 当前最新版本
            migrate(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
            assert!(!needs_backup(&conn).unwrap());

            // 旧数据不丢、v2 新列取默认值
            let p = get_project(&conn, "p1").unwrap();
            assert_eq!(p.name, "V1");
            assert_eq!(p.icon, "🚀");
            let s = get_interface(&conn, "i1").unwrap();
            assert_eq!(s.name, "Old API");
            assert_eq!(s.body, "{\"a\":1}");
            assert_eq!(s.body_raw_lang, "");
            assert!(s.body_fields.is_empty());
            assert_eq!(s.body_file, "");
            assert_eq!(s.graphql_variables, "");
            assert_eq!(list_folders(&conn, "p1").unwrap().len(), 0);
            assert_eq!(list_environments(&conn, "p1").unwrap().len(), 1);

            // cookies 表立即可写
            let c = upsert_cookie(&conn, &cookie("p1", "example.com", "sid", "/", "v"), 50).unwrap();
            assert!(!c.id.is_empty());
            assert_eq!(list_cookies(&conn, "p1").unwrap().len(), 1);

            // 重复 init 是 no-op
            init(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", db_path.to_string_lossy(), suffix));
        }
        let _ = std::fs::remove_dir(&base);
    }

    #[test]
    fn interface_body_extensions_roundtrip_through_crud_and_duplicate() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        let mut s = spec("i1", "p1", None, "Form");
        s.body_type = "formData".into();
        s.body_raw_lang = "xml".into();
        s.body_file = "C:/tmp/payload.bin".into();
        s.graphql_variables = r#"{"id":1}"#.into();
        s.body_fields = vec![
            BodyField { key: "title".into(), value: "hello".into(), kind: "text".into(), files: vec![], enabled: true },
            BodyField {
                key: "avatar".into(),
                value: String::new(),
                kind: "file".into(),
                files: vec!["C:/a.png".into(), "C:/b.png".into()],
                enabled: false,
            },
        ];
        upsert_interface(&conn, &mut s).unwrap();

        let fetched = get_interface(&conn, "i1").unwrap();
        assert_eq!(fetched.body_type, "formData");
        assert_eq!(fetched.body_raw_lang, "xml");
        assert_eq!(fetched.body_file, "C:/tmp/payload.bin");
        assert_eq!(fetched.graphql_variables, r#"{"id":1}"#);
        assert_eq!(fetched.body_fields.len(), 2);
        assert_eq!(fetched.body_fields[0].key, "title");
        assert_eq!(fetched.body_fields[0].kind, "text");
        assert!(fetched.body_fields[0].enabled);
        assert_eq!(fetched.body_fields[1].kind, "file");
        assert_eq!(fetched.body_fields[1].files, vec!["C:/a.png".to_string(), "C:/b.png".to_string()]);
        assert!(!fetched.body_fields[1].enabled);

        // list_tree 也带上新字段
        let tree = list_tree(&conn, "p1").unwrap();
        assert_eq!(tree.interfaces[0].body_fields.len(), 2);
        assert_eq!(tree.interfaces[0].graphql_variables, r#"{"id":1}"#);

        // duplicate 复制新字段
        let copy = duplicate_interface(&conn, "i1", "i1-copy", 20).unwrap();
        assert_eq!(copy.body_raw_lang, "xml");
        assert_eq!(copy.body_fields.len(), 2);
        assert_eq!(copy.body_file, "C:/tmp/payload.bin");
        assert_eq!(copy.graphql_variables, r#"{"id":1}"#);
        assert_eq!(get_interface(&conn, "i1-copy").unwrap().body_fields[1].files.len(), 2);

        // 更新接口可覆盖/清空新字段
        let mut edited = get_interface(&conn, "i1").unwrap();
        edited.graphql_variables = "{}".into();
        edited.body_fields.clear();
        upsert_interface(&conn, &mut edited).unwrap();
        let after = get_interface(&conn, "i1").unwrap();
        assert_eq!(after.graphql_variables, "{}");
        assert!(after.body_fields.is_empty());
        assert_eq!(after.body_raw_lang, "xml");
    }

    #[test]
    fn cookie_crud_upsert_keeps_id_delete_clear_and_cascade() {
        let conn = setup();
        insert_project(&conn, &project("p1", "P1")).unwrap();
        insert_project(&conn, &project("p2", "P2")).unwrap();

        // 新增：空 id 生成 uuid，created_at/updated_at = now_ms
        let c1 = upsert_cookie(&conn, &cookie("p1", "example.com", "sid", "/", "v1"), 100).unwrap();
        assert!(!c1.id.is_empty());
        assert_eq!(c1.created_at, 100);
        assert_eq!(c1.updated_at, 100);
        assert!(c1.enabled);
        assert_eq!(c1.value, "v1");

        // 相同 (project, domain, name, path) 更新：保留原 id 与 created_at（忽略调用方传入的 id）
        let mut update = cookie("p1", "example.com", "sid", "/", "v2");
        update.id = "someone-elses-id".into();
        update.expires_at = Some(9999);
        update.http_only = true;
        update.secure = true;
        update.same_site = "Lax".into();
        update.enabled = false;
        update.created_at = 1;
        let c2 = upsert_cookie(&conn, &update, 200).unwrap();
        assert_eq!(c2.id, c1.id);
        assert_eq!(c2.created_at, 100);
        assert_eq!(c2.updated_at, 200);
        assert_eq!(c2.value, "v2");
        assert_eq!(c2.expires_at, Some(9999));
        assert!(c2.http_only && c2.secure);
        assert_eq!(c2.same_site, "Lax");
        assert!(!c2.enabled);
        assert_eq!(list_cookies(&conn, "p1").unwrap().len(), 1);

        // 不同 path 的同名 Cookie 是不同行；列表按 domain, name, path 排序
        let c3 = upsert_cookie(&conn, &cookie("p1", "example.com", "sid", "/api", "v3"), 300).unwrap();
        assert_ne!(c3.id, c1.id);
        upsert_cookie(&conn, &cookie("p1", "a.example.com", "z", "/", "vz"), 300).unwrap();
        upsert_cookie(&conn, &cookie("p1", "a.example.com", "a", "/", "va"), 300).unwrap();
        upsert_cookie(&conn, &cookie("p2", "example.com", "sid", "/", "other"), 300).unwrap();
        let listed = list_cookies(&conn, "p1").unwrap();
        let keys: Vec<(String, String, String)> =
            listed.iter().map(|c| (c.domain.clone(), c.name.clone(), c.path.clone())).collect();
        assert_eq!(
            keys,
            vec![
                ("a.example.com".into(), "a".into(), "/".into()),
                ("a.example.com".into(), "z".into(), "/".into()),
                ("example.com".into(), "sid".into(), "/".into()),
                ("example.com".into(), "sid".into(), "/api".into()),
            ]
        );

        // 按自然键删除（Set-Cookie 过期）
        assert_eq!(delete_cookie_by_key(&conn, "p1", "example.com", "sid", "/api").unwrap(), 1);
        assert_eq!(delete_cookie_by_key(&conn, "p1", "example.com", "sid", "/api").unwrap(), 0);
        assert_eq!(list_cookies(&conn, "p1").unwrap().len(), 3);

        // 按 id 删除
        delete_cookie(&conn, &c1.id).unwrap();
        assert_eq!(list_cookies(&conn, "p1").unwrap().len(), 2);

        // 清空只影响指定项目
        assert_eq!(clear_cookies(&conn, "p1").unwrap(), 2);
        assert!(list_cookies(&conn, "p1").unwrap().is_empty());
        assert_eq!(list_cookies(&conn, "p2").unwrap().len(), 1);

        // 删除项目级联删除其 Cookie
        upsert_cookie(&conn, &cookie("p2", "x.com", "t", "/", "1"), 400).unwrap();
        delete_project(&conn, "p2").unwrap();
        assert!(list_cookies(&conn, "p2").unwrap().is_empty());
    }

    #[test]
    fn cookie_candidates_match_domain_path_secure_and_expiry() {
        let conn = setup();
        insert_project(&conn, &project("p1", "P1")).unwrap();
        insert_project(&conn, &project("p2", "P2")).unwrap();
        let now = 10_000i64;
        let mut rows = vec![
            cookie("p1", "example.com", "parent", "/", "1"),
            cookie("p1", "api.example.com", "api", "/api", "2"),
            cookie("p1", "api.example.com", "sibling", "/apix", "3"),
            cookie("p1", "notexample.com", "other", "/", "4"),
            cookie("p1", "%", "wild", "/", "5"),
            cookie("p1", "api.example.com", "deep", "/api/users", "6"),
            Cookie { secure: true, ..cookie("p1", "api.example.com", "sec", "/", "7") },
            Cookie { expires_at: Some(now), ..cookie("p1", "api.example.com", "expired", "/", "8") },
            Cookie { expires_at: Some(now + 1), ..cookie("p1", "api.example.com", "future", "/", "9") },
            Cookie { enabled: false, ..cookie("p1", "api.example.com", "disabled", "/", "10") },
            cookie("p1", "api.example.com", "session", "/", "11"),
            cookie("p2", "api.example.com", "otherproject", "/api", "12"),
        ];
        for (i, c) in rows.iter_mut().enumerate() {
            upsert_cookie(&conn, c, i as i64 + 1).unwrap();
        }

        // https：精确域/子域匹配、路径边界、过期(<=now)与禁用跳过、其他项目排除；
        // path 长度降序（同长度按 name 升序）
        let https = cookie_candidates_for_url(&conn, "p1", "api.example.com", "/api/users", true, now).unwrap();
        let names: Vec<&str> = https.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["deep", "api", "future", "parent", "sec", "session"]);

        // http：secure Cookie 不发送；host 大小写不敏感
        let http = cookie_candidates_for_url(&conn, "p1", "API.Example.COM", "/api/users", false, now).unwrap();
        let http_names: Vec<&str> = http.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(http_names, vec!["deep", "api", "future", "parent", "session"]);

        // /api 不匹配 /apix，但 /apix 自己的 Cookie 匹配
        let apix = cookie_candidates_for_url(&conn, "p1", "api.example.com", "/apix", true, now).unwrap();
        let apix_names: Vec<&str> = apix.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(apix_names, vec!["sibling", "future", "parent", "sec", "session"]);

        // 子域边界：evilapi.example.com 不是 api.example.com 的子域，只匹配 example.com
        let evil = cookie_candidates_for_url(&conn, "p1", "evilapi.example.com", "/api/users", true, now).unwrap();
        let evil_names: Vec<&str> = evil.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(evil_names, vec!["parent"]);

        // 未知项目 → 空
        assert!(cookie_candidates_for_url(&conn, "missing", "api.example.com", "/", true, now).unwrap().is_empty());
    }

    #[test]
    fn migrates_v2_database_to_v3_preserving_data_and_new_column_defaults() {
        let base = std::env::temp_dir().join(format!("pulse-mig-v2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let db_path = base.join("pulse.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(BASELINE).unwrap();
            conn.execute_batch(MIGRATION_V1).unwrap();
            conn.execute_batch(MIGRATION_V2).unwrap();
            conn.pragma_update(None, "user_version", 2).unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, description, icon, created_at, updated_at) VALUES ('p1', 'V2', 'd', 'i', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO interfaces (id, project_id, name, method, url, body_type, body, body_raw_lang, body_fields, body_file, graphql_variables, description, folder_id, sort_order, created_at, updated_at)
                 VALUES ('i1', 'p1', 'Old API', 'POST', 'https://example.com', 'formData', '', 'json', '[]', 'C:/old.bin', '{}', 'desc', NULL, 0, 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO cookies (id, project_id, domain, name, value, path, expires_at, http_only, secure, same_site, enabled, created_at, updated_at)
                 VALUES ('c1', 'p1', 'example.com', 'sid', 'v', '/', NULL, 0, 0, '', 1, 1, 1)",
                [],
            )
            .unwrap();
            assert_eq!(user_version(&conn).unwrap(), 2);
            assert!(needs_backup(&conn).unwrap());

            migrate(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
            assert!(!needs_backup(&conn).unwrap());

            // old data survives and the new v3 columns fall back to defaults
            let p = get_project(&conn, "p1").unwrap();
            assert_eq!(p.name, "V2");
            let s = get_interface(&conn, "i1").unwrap();
            assert_eq!(s.name, "Old API");
            assert_eq!(s.body_type, "formData");
            assert_eq!(s.body_file, "C:/old.bin");
            assert_eq!(s.req_timeout_ms, None);
            assert_eq!(s.req_follow_redirects, None);
            assert_eq!(s.req_ssl_verify, None);
            assert_eq!(s.status, "");
            assert!(s.tags.is_empty());
            assert_eq!(s.owner, "");
            assert_eq!(list_cookies(&conn, "p1").unwrap().len(), 1);

            // settings table exists and starts with defaults
            assert_eq!(get_settings(&conn).unwrap(), AppSettings::default());
            save_settings(
                &conn,
                &AppSettings { request_timeout_ms: 12_345, follow_redirects: false, ssl_verify: false, ..AppSettings::default() },
            )
            .unwrap();
            assert_eq!(
                get_settings(&conn).unwrap(),
                AppSettings { request_timeout_ms: 12_345, follow_redirects: false, ssl_verify: false, ..AppSettings::default() }
            );
            // migration is idempotent
            init(&conn).unwrap();
            assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", db_path.to_string_lossy(), suffix));
        }
        let _ = std::fs::remove_dir(&base);
    }

    #[test]
    fn settings_defaults_roundtrip_clamp_and_invalid_fallback() {
        let conn = setup();
        assert_eq!(get_settings(&conn).unwrap(), AppSettings::default());

        // custom values roundtrip（含兼容带注释 JSON 开关）
        let custom = AppSettings {
            request_timeout_ms: 5_000,
            follow_redirects: false,
            ssl_verify: false,
            json_comments: true,
            ..AppSettings::default()
        };
        save_settings(&conn, &custom).unwrap();
        assert_eq!(get_settings(&conn).unwrap(), custom);

        // timeout clamped to 0..=600000
        save_settings(&conn, &AppSettings { request_timeout_ms: -50, ..AppSettings::default() }).unwrap();
        assert_eq!(get_settings(&conn).unwrap().request_timeout_ms, 0);
        save_settings(&conn, &AppSettings { request_timeout_ms: 9_999_999, ..AppSettings::default() }).unwrap();
        assert_eq!(get_settings(&conn).unwrap().request_timeout_ms, 600_000);

        // malformed / missing stored values fall back to defaults
        conn.execute("UPDATE settings SET value = 'oops' WHERE key = 'request_timeout_ms'", []).unwrap();
        conn.execute("UPDATE settings SET value = 'maybe' WHERE key = 'follow_redirects'", []).unwrap();
        conn.execute("DELETE FROM settings WHERE key = 'ssl_verify'", []).unwrap();
        let s = get_settings(&conn).unwrap();
        assert_eq!(s.request_timeout_ms, 30_000);
        assert!(s.follow_redirects);
        assert!(s.ssl_verify);
    }

    #[test]
    fn interface_extended_fields_roundtrip_through_crud_and_duplicate() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        let mut s = spec("i1", "p1", None, "扩展接口");
        s.req_timeout_ms = Some(0);
        s.req_follow_redirects = Some(false);
        s.req_ssl_verify = Some(false);
        s.status = "已发布".into();
        s.tags = vec!["用户".into(), "头像".into()];
        s.owner = "张三".into();
        upsert_interface(&conn, &mut s).unwrap();

        let fetched = get_interface(&conn, "i1").unwrap();
        assert_eq!(fetched.req_timeout_ms, Some(0));
        assert_eq!(fetched.req_follow_redirects, Some(false));
        assert_eq!(fetched.req_ssl_verify, Some(false));
        assert_eq!(fetched.status, "已发布");
        assert_eq!(fetched.tags, vec!["用户".to_string(), "头像".to_string()]);
        assert_eq!(fetched.owner, "张三");

        // None overrides stay NULL and read back as None
        let mut plain = spec("i2", "p1", None, "默认接口");
        upsert_interface(&conn, &mut plain).unwrap();
        let fetched_plain = get_interface(&conn, "i2").unwrap();
        assert_eq!(fetched_plain.req_timeout_ms, None);
        assert_eq!(fetched_plain.req_follow_redirects, None);
        assert_eq!(fetched_plain.req_ssl_verify, None);
        assert!(fetched_plain.tags.is_empty());

        // duplicate copies all extended fields
        let copy = duplicate_interface(&conn, "i1", "i1-copy", 20).unwrap();
        assert_eq!(copy.req_timeout_ms, Some(0));
        assert_eq!(copy.req_follow_redirects, Some(false));
        assert_eq!(copy.req_ssl_verify, Some(false));
        assert_eq!(copy.status, "已发布");
        assert_eq!(copy.tags.len(), 2);
        assert_eq!(copy.owner, "张三");

        // editing can clear overrides and tags
        let mut edited = get_interface(&conn, "i1").unwrap();
        edited.req_timeout_ms = None;
        edited.req_follow_redirects = Some(true);
        edited.tags.clear();
        upsert_interface(&conn, &mut edited).unwrap();
        let after = get_interface(&conn, "i1").unwrap();
        assert_eq!(after.req_timeout_ms, None);
        assert_eq!(after.req_follow_redirects, Some(true));
        assert_eq!(after.req_ssl_verify, Some(false));
        assert!(after.tags.is_empty());
    }

    #[test]
    fn design_params_persist_v8() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::init(&conn).unwrap();
        crate::db::insert_project(&conn, &crate::models::Project {
            id: "p1".into(), name: "P".into(), description: String::new(), icon: String::new(),
            created_at: 1, updated_at: 1, interface_count: 0, environment_count: 0,
        }).unwrap();
        let mut s = spec("i-design", "p1", None, "授信申请");
        s.design_params.query.push(crate::models::ApiDesignParam {
            key: "channel".into(), param_type: "string".into(), required: true, example: "比亚迪".into(), description: "车厂渠道".into(), enabled: true,
        });
        s.design_params.body_schema = r#"{"type":"object","properties":{"creditAmount":{"type":"number"}},"required":["creditAmount"]}"#.into();
        s.updated_at = 10;
        crate::db::upsert_interface(&conn, &mut s).unwrap();
        let loaded = crate::db::get_interface(&conn, "i-design").unwrap();
        assert_eq!(loaded.design_params.query.len(), 1);
        assert_eq!(loaded.design_params.query[0].example, "比亚迪");
        assert!(loaded.design_params.query[0].required);
        assert!(loaded.design_params.body_schema.contains("creditAmount"));
    }
    #[test]
    fn migrates_v8_database_to_v9_preserves_channel_and_group_into_tags_and_category() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(BASELINE).unwrap();
        for (v, sql) in [
            MIGRATION_V1, MIGRATION_V2, MIGRATION_V3, MIGRATION_V4,
            MIGRATION_V5, MIGRATION_V6, MIGRATION_V7, MIGRATION_V8,
        ].iter().enumerate() {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", (v as i64) + 1).unwrap();
        }
        assert_eq!(user_version(&conn).unwrap(), 8);
        let now = 100i64;
        conn.execute(
            "INSERT INTO projects (id, name, description, created_at, updated_at) VALUES ('p9', '迁移项目', '', ?1, ?1)",
            rusqlite::params![now],
        ).unwrap();
        // 通过接口表最小插入（直接使用完整 init 后的新库对比迁移列结构）
        let fresh = Connection::open_in_memory().unwrap();
        fresh.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        init(&fresh).unwrap();
        assert_eq!(user_version(&fresh).unwrap(), SCHEMA_VERSION);

        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute(
            "INSERT INTO cases (id, project_id, interface_id, name, group_name, note, request_override, assertions, extracts, enabled, sort_order, created_at, updated_at, channel, variants)
             VALUES ('c9', 'p9', 'i9', '比亚迪成功', '冒烟组', '', '{}', '[]', '[]', 1, 1, ?1, ?1, 'BYD', '[]')",
            rusqlite::params![now],
        ).unwrap();
        conn.execute(
            "INSERT INTO cases (id, project_id, interface_id, name, group_name, note, request_override, assertions, extracts, enabled, sort_order, created_at, updated_at, channel, variants)
             VALUES ('c10', 'p9', 'i9', '无名分组用例', '', '', '{}', '[]', '[]', 1, 2, ?1, ?1, '', '[]')",
            rusqlite::params![now],
        ).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
        let (cat1, tags1): (String, String) = conn.query_row("SELECT category, tags FROM cases WHERE id = 'c9'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(cat1, "冒烟组");
        assert_eq!(serde_json::from_str::<Vec<String>>(&tags1).unwrap(), vec!["BYD".to_string()]);
        let (cat2, tags2): (String, String) = conn.query_row("SELECT category, tags FROM cases WHERE id = 'c10'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(cat2, "正向");
        assert_eq!(tags2, "[]");
    }

    #[test]
    fn migrates_v12_history_to_v13_with_resolved_snapshot_column() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(BASELINE).unwrap();
        for (v, sql) in [
            MIGRATION_V1, MIGRATION_V2, MIGRATION_V3, MIGRATION_V4, MIGRATION_V5, MIGRATION_V6,
            MIGRATION_V7, MIGRATION_V8, MIGRATION_V9, MIGRATION_V10, MIGRATION_V11, MIGRATION_V12,
        ]
        .iter()
        .enumerate()
        {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", (v as i64) + 1).unwrap();
        }
        assert_eq!(user_version(&conn).unwrap(), 12);
        // v12 的 history 没有 resolved_request_json 列，先写入一条旧记录
        conn.execute(
            "INSERT INTO projects (id, name, description, created_at, updated_at) VALUES ('p1', '旧项目', '', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO history (id, project_id, interface_id, name, method, url, request_json, status, ttfb_ms, total_ms, size_bytes, error, created_at)
             VALUES ('old', 'p1', NULL, '旧记录', 'POST', 'https://example.com/{{id}}', '{}', 200, 1.0, 2.0, 10, NULL, 5)",
            [],
        )
        .unwrap();

        migrate(&conn).unwrap();
        assert_eq!(user_version(&conn).unwrap(), SCHEMA_VERSION);
        let old = list_history(&conn, Some("p1"), 10).unwrap();
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].url, "https://example.com/{{id}}");
        assert!(old[0].resolved.is_none(), "旧记录没有实际快照");

        // 新记录写入 resolved_request_json → 列表与分页都能读出解析后的快照
        let resolved_json = r#"{"url":"https://example.com/u-1","finalUrl":"https://example.com/u-1","headers":[{"key":"Authorization","value":"Bearer ***","description":"","enabled":true,"secret":false}],"body":"{\"id\":\"u-1\"}","bodyTruncated":false,"bodySize":12,"bodyBinary":false}"#;
        insert_history(
            &conn,
            &NewHistory {
                id: "new",
                project_id: Some("p1"),
                interface_id: None,
                name: "新记录",
                method: "POST",
                url: "https://example.com/{{$uuid}}",
                request_json: r#"{"method":"POST","url":"https://example.com/{{$uuid}}","body":"{\"id\":\"{{$uuid}}\"}"}"#,
                resolved_request_json: resolved_json,
                status: Some(200),
                ttfb_ms: 1.0,
                total_ms: 2.0,
                size_bytes: 10,
                error: None,
                created_at: 6,
            },
        )
        .unwrap();
        let page = history_page(&conn, &HistoryFilter { project_id: Some("p1".into()), ..Default::default() }).unwrap();
        assert_eq!(page.total, 2);
        let fresh = page.items.iter().find(|h| h.id == "new").unwrap();
        let rv = fresh.resolved.as_ref().expect("新记录应有实际快照");
        assert_eq!(rv.url, "https://example.com/u-1");
        assert_eq!(rv.body, r#"{"id":"u-1"}"#);
        assert_eq!(rv.headers[0].value, "Bearer ***");
        assert!(!rv.body_truncated);
    }

    #[test]
    fn history_resolved_json_roundtrips_and_bad_json_is_ignored() {
        let conn = setup();
        insert_project(&conn, &project("p1", "Demo")).unwrap();
        let resolved = HistoryResolved {
            url: "https://example.com/api?ts=1700".into(),
            final_url: "https://cdn.example.com/api?ts=1700".into(),
            headers: vec![KV::pair("Content-Type", "application/json"), KV::pair("Cookie", "***")],
            body: r#"{"name":"张三"}"#.into(),
            body_truncated: true,
            body_size: 70000,
            body_binary: false,
        };
        let resolved_json = serde_json::to_string(&resolved).unwrap();
        for (id, resolved_json, ts) in [("h1", resolved_json.as_str(), 10i64), ("h2", "not-json", 20i64)] {
            insert_history(
                &conn,
                &NewHistory {
                    id,
                    project_id: Some("p1"),
                    interface_id: None,
                    name: "x",
                    method: "POST",
                    url: "https://example.com/api?ts={{$timestamp}}",
                    request_json: r#"{"method":"POST","url":"https://example.com/api?ts={{$timestamp}}"}"#,
                    resolved_request_json: resolved_json,
                    status: Some(200),
                    ttfb_ms: 1.0,
                    total_ms: 1.0,
                    size_bytes: 1,
                    error: None,
                    created_at: ts,
                },
            )
            .unwrap();
        }
        let list = list_history(&conn, Some("p1"), 10).unwrap();
        assert_eq!(list.len(), 2);
        let good = list.iter().find(|h| h.id == "h1").unwrap();
        assert_eq!(good.resolved.as_ref().unwrap(), &resolved);
        assert!(list.iter().find(|h| h.id == "h2").unwrap().resolved.is_none(), "坏 JSON 不应导致查询失败");
    }
}
