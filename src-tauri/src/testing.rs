//! 第 4 步「测试深度」：测试场景、测试数据集、定时套件与公共脚本库。
use std::collections::{HashMap, HashSet};

use chrono::{Duration as ChronoDuration, Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::cases;
use crate::db;
use crate::error::{PulseError, PulseResult};

fn default_true() -> bool {
    true
}

pub const MAX_SCRIPT_CHARS: usize = 200_000;
const MAX_NAME_CHARS: usize = 200;
const MAX_STEPS: usize = 200;
const MAX_COLUMNS: usize = 100;
const MAX_ROWS: usize = 5000;

// ===================== 模型 =====================

/// 场景步骤：引用一个用例（kind=case）或直接运行接口基础请求（kind=interface）。
/// P1-4：每个步骤都可附加最简控制流 —— 执行条件（if）、重复次数（loop）、ForEach 遍历，以及步骤级绑定用例变体。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScenarioStep {
    pub id: String,
    pub kind: String,
    pub ref_id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 执行条件（空 = 总是执行）：支持 `{{var}}` / 变量名 / 字面量；运算符 == != > < >= <= contains，逻辑 && || !
    pub condition: String,
    /// 重复执行次数（0/1 = 单次；2..=100 = 循环）
    pub loop_count: u32,
    /// ForEach 数据表达式：JSON 数组字面量或 `{{变量}}`（变量值为 JSON 数组）
    pub for_each: String,
    /// ForEach 当前项变量名（默认 item）
    pub item_var: String,
    /// ForEach / 循环的当前下标变量名（默认 index）
    pub index_var: String,
    /// 步骤级绑定用例变体 ID（kind=case 时生效；空 = 默认）
    pub variant_id: String,
}

impl Default for ScenarioStep {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: "case".into(),
            ref_id: String::new(),
            name: String::new(),
            enabled: true,
            condition: String::new(),
            loop_count: 0,
            for_each: String::new(),
            item_var: String::new(),
            index_var: String::new(),
            variant_id: String::new(),
        }
    }
}

/// 测试场景：顺序执行多个步骤，临时变量（提取 / 脚本 pm.variables.set）在步骤间传递。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scenario {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub env_id: Option<String>,
    pub dataset_id: Option<String>,
    #[serde(default = "default_true")]
    pub stop_on_failure: bool,
    pub steps: Vec<ScenarioStep>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            description: String::new(),
            env_id: None,
            dataset_id: None,
            stop_on_failure: true,
            steps: Vec::new(),
            created_at: 0,
            updated_at: 0,
        }
    }
}

/// 测试数据集：columns 为列名，rows 每行与 columns 下标一一对应。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TestDataset {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 定时套件：按固定间隔或每天固定时间自动运行测试场景。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Schedule {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub scenario_id: String,
    pub env_id: Option<String>,
    pub dataset_id: Option<String>,
    pub trigger_type: String,
    pub interval_minutes: i64,
    pub daily_time: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub last_run_at: Option<i64>,
    pub last_status: String,
    pub last_run_id: Option<String>,
    pub next_run_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            scenario_id: String::new(),
            env_id: None,
            dataset_id: None,
            trigger_type: "interval".into(),
            interval_minutes: 60,
            daily_time: "09:00".into(),
            enabled: true,
            last_run_at: None,
            last_status: String::new(),
            last_run_id: None,
            next_run_at: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

/// 公共脚本：启用后按顺序拼接在接口前置/后置脚本之前，在同一沙箱执行。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CommonScript {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub code: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for CommonScript {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            description: String::new(),
            code: String::new(),
            enabled: true,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

// ===================== 通用校验 =====================

fn trim_opt(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn check_name(raw: &str, label: &str) -> PulseResult<String> {
    let name = raw.trim().to_string();
    if name.is_empty() {
        return Err(PulseError::BadInput(format!("{label}不能为空")));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(PulseError::BadInput(format!("{label}不能超过 {MAX_NAME_CHARS} 个字符")));
    }
    Ok(name)
}

fn check_env(conn: &Connection, project_id: &str, env_id: &Option<String>) -> PulseResult<Option<String>> {
    let Some(eid) = env_id else { return Ok(None) };
    if eid.is_empty() {
        return Ok(None);
    }
    let env = db::get_environment(conn, eid)?;
    if env.project_id != project_id {
        return Err(PulseError::BadInput("环境不属于当前项目".into()));
    }
    Ok(Some(eid.clone()))
}

fn check_dataset_ref(conn: &Connection, project_id: &str, dataset_id: &Option<String>) -> PulseResult<Option<String>> {
    let Some(ds) = dataset_id else { return Ok(None) };
    if ds.is_empty() {
        return Ok(None);
    }
    let d = get_dataset(conn, ds)?;
    if d.project_id != project_id {
        return Err(PulseError::BadInput("数据集不属于当前项目".into()));
    }
    Ok(Some(ds.clone()))
}

// ===================== 测试场景 =====================

const SCENARIO_COLUMNS: &str = "id, project_id, name, description, env_id, dataset_id, stop_on_failure, steps, created_at, updated_at";

fn row_to_scenario(row: &rusqlite::Row<'_>) -> rusqlite::Result<Scenario> {
    let steps_raw: String = row.get(7)?;
    let stop_on_failure: i64 = row.get(6)?;
    Ok(Scenario {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        env_id: row.get(4)?,
        dataset_id: row.get(5)?,
        stop_on_failure: stop_on_failure != 0,
        steps: serde_json::from_str(&steps_raw).unwrap_or_default(),
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

pub fn list_scenarios(conn: &Connection, project_id: &str) -> PulseResult<Vec<Scenario>> {
    let sql = format!("SELECT {SCENARIO_COLUMNS} FROM scenarios WHERE project_id = ?1 ORDER BY created_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_scenario)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_scenario(conn: &Connection, id: &str) -> PulseResult<Scenario> {
    let sql = format!("SELECT {SCENARIO_COLUMNS} FROM scenarios WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_scenario)
        .map_err(|_| PulseError::NotFound(format!("场景 {id}")))
}

pub fn save_scenario(conn: &Connection, scenario: Scenario, now: i64) -> PulseResult<Scenario> {
    let project_id = scenario.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, &project_id)?;
    let name = check_name(&scenario.name, "场景名称")?;
    let description = scenario.description.trim().to_string();
    let env_id = check_env(conn, &project_id, &trim_opt(&scenario.env_id))?;
    let dataset_id = check_dataset_ref(conn, &project_id, &trim_opt(&scenario.dataset_id))?;

    if scenario.steps.len() > MAX_STEPS {
        return Err(PulseError::BadInput(format!("场景步骤不能超过 {MAX_STEPS} 个")));
    }
    let mut steps: Vec<ScenarioStep> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for raw in &scenario.steps {
        let kind = raw.kind.trim().to_lowercase();
        if kind != "case" && kind != "interface" {
            return Err(PulseError::BadInput(format!("步骤类型无效：{}", raw.kind)));
        }
        let ref_id = raw.ref_id.trim().to_string();
        if ref_id.is_empty() {
            return Err(PulseError::BadInput("场景步骤缺少引用 ID".into()));
        }
        let step_name = raw.name.trim().to_string();
        if step_name.chars().count() > MAX_NAME_CHARS {
            return Err(PulseError::BadInput(format!("步骤名称不能超过 {MAX_NAME_CHARS} 个字符")));
        }
        let mut variant_id = raw.variant_id.trim().to_string();
        if kind == "case" {
            let c = cases::get_case(conn, &ref_id)?;
            if c.project_id != project_id {
                return Err(PulseError::BadInput("步骤引用的用例不属于当前项目".into()));
            }
            // P1-4：步骤级变体绑定必须存在
            if !variant_id.is_empty() && !c.variants.iter().any(|v| v.id == variant_id) {
                return Err(PulseError::BadInput(format!("步骤引用的用例变体不存在：{variant_id}")));
            }
        } else {
            let spec = db::get_interface(conn, &ref_id)?;
            if spec.project_id != project_id {
                return Err(PulseError::BadInput("步骤引用的接口不属于当前项目".into()));
            }
            variant_id.clear();
        }
        let condition = raw.condition.trim().to_string();
        if condition.chars().count() > 500 {
            return Err(PulseError::BadInput("步骤执行条件不能超过 500 个字符".into()));
        }
        let for_each = raw.for_each.trim().to_string();
        if for_each.chars().count() > 2000 {
            return Err(PulseError::BadInput("ForEach 表达式不能超过 2000 个字符".into()));
        }
        let item_var = raw.item_var.trim().chars().take(60).collect::<String>();
        let index_var = raw.index_var.trim().chars().take(60).collect::<String>();
        let loop_count = raw.loop_count.min(100);
        let mut id = raw.id.trim().to_string();
        if id.is_empty() || !seen_ids.insert(id.clone()) {
            id = uuid::Uuid::new_v4().to_string();
            seen_ids.insert(id.clone());
        }
        steps.push(ScenarioStep {
            id,
            kind,
            ref_id,
            name: step_name,
            enabled: raw.enabled,
            condition,
            loop_count,
            for_each,
            item_var,
            index_var,
            variant_id,
        });
    }

    let id = scenario.id.trim().to_string();
    let id = if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id };
    let existing: Option<(String, i64)> = conn
        .query_row("SELECT project_id, created_at FROM scenarios WHERE id = ?1", params![id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    if let Some((existing_pid, _)) = &existing {
        if existing_pid != &project_id {
            return Err(PulseError::BadInput("场景不属于当前项目".into()));
        }
    }
    let created_at = existing.map(|(_, c)| c).unwrap_or(now);
    let steps_json = serde_json::to_string(&steps).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO scenarios (id, project_id, name, description, env_id, dataset_id, stop_on_failure, steps, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, description = excluded.description, env_id = excluded.env_id,
           dataset_id = excluded.dataset_id, stop_on_failure = excluded.stop_on_failure,
           steps = excluded.steps, updated_at = excluded.updated_at",
        params![
            id,
            project_id,
            name,
            description,
            env_id,
            dataset_id,
            if scenario.stop_on_failure { 1i64 } else { 0i64 },
            steps_json,
            created_at,
            now
        ],
    )?;
    Ok(Scenario {
        id,
        project_id,
        name,
        description,
        env_id,
        dataset_id,
        stop_on_failure: scenario.stop_on_failure,
        steps,
        created_at,
        updated_at: now,
    })
}

pub fn delete_scenario(conn: &Connection, id: &str) -> PulseResult<()> {
    let n = conn.execute("DELETE FROM scenarios WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(PulseError::NotFound(format!("场景 {id}")));
    }
    Ok(())
}

// ===================== 测试数据集 =====================

const DATASET_COLUMNS: &str = "id, project_id, name, description, columns, rows, created_at, updated_at";

fn row_to_dataset(row: &rusqlite::Row<'_>) -> rusqlite::Result<TestDataset> {
    let cols_raw: String = row.get(4)?;
    let rows_raw: String = row.get(5)?;
    Ok(TestDataset {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        columns: serde_json::from_str(&cols_raw).unwrap_or_default(),
        rows: serde_json::from_str(&rows_raw).unwrap_or_default(),
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

pub fn list_datasets(conn: &Connection, project_id: &str) -> PulseResult<Vec<TestDataset>> {
    let sql = format!("SELECT {DATASET_COLUMNS} FROM test_datasets WHERE project_id = ?1 ORDER BY created_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_dataset)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_dataset(conn: &Connection, id: &str) -> PulseResult<TestDataset> {
    let sql = format!("SELECT {DATASET_COLUMNS} FROM test_datasets WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_dataset)
        .map_err(|_| PulseError::NotFound(format!("数据集 {id}")))
}

pub fn save_dataset(conn: &Connection, dataset: TestDataset, now: i64) -> PulseResult<TestDataset> {
    let project_id = dataset.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, &project_id)?;
    let name = check_name(&dataset.name, "数据集名称")?;
    let description = dataset.description.trim().to_string();

    if dataset.columns.is_empty() {
        return Err(PulseError::BadInput("数据集至少需要一列".into()));
    }
    if dataset.columns.len() > MAX_COLUMNS {
        return Err(PulseError::BadInput(format!("数据集列数不能超过 {MAX_COLUMNS}")));
    }
    let mut columns: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw in &dataset.columns {
        let col = raw.trim().to_string();
        if col.is_empty() {
            return Err(PulseError::BadInput("列名不能为空".into()));
        }
        if col.chars().count() > MAX_NAME_CHARS {
            return Err(PulseError::BadInput(format!("列名不能超过 {MAX_NAME_CHARS} 个字符")));
        }
        if !seen.insert(col.clone()) {
            return Err(PulseError::BadInput(format!("列名重复：{col}")));
        }
        columns.push(col);
    }
    if dataset.rows.len() > MAX_ROWS {
        return Err(PulseError::BadInput(format!("数据行不能超过 {MAX_ROWS} 行")));
    }
    let width = columns.len();
    let rows: Vec<Vec<String>> = dataset
        .rows
        .iter()
        .map(|row| {
            let mut cells: Vec<String> = (0..width).map(|i| row.get(i).cloned().unwrap_or_default()).collect();
            cells.truncate(width);
            cells
        })
        .collect();

    let id = dataset.id.trim().to_string();
    let id = if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id };
    let existing: Option<(String, i64)> = conn
        .query_row("SELECT project_id, created_at FROM test_datasets WHERE id = ?1", params![id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    if let Some((existing_pid, _)) = &existing {
        if existing_pid != &project_id {
            return Err(PulseError::BadInput("数据集不属于当前项目".into()));
        }
    }
    let created_at = existing.map(|(_, c)| c).unwrap_or(now);
    let cols_json = serde_json::to_string(&columns).map_err(|e| PulseError::Json(e.to_string()))?;
    let rows_json = serde_json::to_string(&rows).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO test_datasets (id, project_id, name, description, columns, rows, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, description = excluded.description, columns = excluded.columns,
           rows = excluded.rows, updated_at = excluded.updated_at",
        params![id, project_id, name, description, cols_json, rows_json, created_at, now],
    )?;
    Ok(TestDataset { id, project_id, name, description, columns, rows, created_at, updated_at: now })
}

pub fn delete_dataset(conn: &Connection, id: &str) -> PulseResult<()> {
    let n = conn.execute("DELETE FROM test_datasets WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(PulseError::NotFound(format!("数据集 {id}")));
    }
    Ok(())
}

/// 把数据集转换为逐行变量表（列名 -> 单元格值），供计划/场景按行迭代。
pub fn dataset_rows(conn: &Connection, project_id: &str, dataset_id: &str) -> PulseResult<Vec<HashMap<String, String>>> {
    let ds = get_dataset(conn, dataset_id)?;
    if ds.project_id != project_id {
        return Err(PulseError::BadInput("数据集不属于当前项目".into()));
    }
    if ds.columns.is_empty() {
        return Err(PulseError::BadInput("数据集缺少列定义".into()));
    }
    Ok(ds
        .rows
        .iter()
        .map(|row| {
            let mut map: HashMap<String, String> = HashMap::new();
            for (i, col) in ds.columns.iter().enumerate() {
                let key = col.trim();
                if key.is_empty() {
                    continue;
                }
                map.insert(key.to_string(), row.get(i).cloned().unwrap_or_default());
            }
            map
        })
        .collect())
}

// ===================== 定时套件 =====================

const SCHEDULE_COLUMNS: &str = "id, project_id, name, scenario_id, env_id, dataset_id, trigger_type, interval_minutes, daily_time, enabled, last_run_at, last_status, last_run_id, next_run_at, created_at, updated_at";

pub fn parse_daily_time(raw: &str) -> Option<(u32, u32)> {
    let text = raw.trim();
    let (h, m) = text.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.chars().all(|c| c.is_ascii_digit()) || !m.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hh: u32 = h.parse().ok()?;
    let mm: u32 = m.parse().ok()?;
    if hh > 23 || mm > 59 {
        return None;
    }
    Some((hh, mm))
}

/// 根据触发配置计算下一次运行时间（毫秒时间戳）。daily 使用本地时区的 HH:MM。
pub fn compute_next_run(trigger_type: &str, interval_minutes: i64, daily_time: &str, from_ms: i64) -> i64 {
    if trigger_type == "daily" {
        let (hh, mm) = parse_daily_time(daily_time).unwrap_or((9, 0));
        let from = Local.timestamp_millis_opt(from_ms).single().unwrap_or_else(Local::now);
        let date = from.date_naive();
        for offset in 0..=1i64 {
            let d = date + ChronoDuration::days(offset);
            if let Some(naive) = d.and_hms_opt(hh, mm, 0) {
                if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
                    let ms = dt.timestamp_millis();
                    if ms > from_ms {
                        return ms;
                    }
                }
            }
        }
        return from_ms + 86_400_000;
    }
    let mins = interval_minutes.clamp(1, 10_080);
    from_ms + mins * 60_000
}

fn row_to_schedule(row: &rusqlite::Row<'_>) -> rusqlite::Result<Schedule> {
    let enabled: i64 = row.get(9)?;
    Ok(Schedule {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        scenario_id: row.get(3)?,
        env_id: row.get(4)?,
        dataset_id: row.get(5)?,
        trigger_type: row.get(6)?,
        interval_minutes: row.get(7)?,
        daily_time: row.get(8)?,
        enabled: enabled != 0,
        last_run_at: row.get(10)?,
        last_status: row.get(11)?,
        last_run_id: row.get(12)?,
        next_run_at: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}

pub fn list_schedules(conn: &Connection, project_id: &str) -> PulseResult<Vec<Schedule>> {
    let sql = format!("SELECT {SCHEDULE_COLUMNS} FROM schedules WHERE project_id = ?1 ORDER BY created_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_schedule)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_schedule(conn: &Connection, id: &str) -> PulseResult<Schedule> {
    let sql = format!("SELECT {SCHEDULE_COLUMNS} FROM schedules WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_schedule)
        .map_err(|_| PulseError::NotFound(format!("定时任务 {id}")))
}

pub fn save_schedule(conn: &Connection, schedule: Schedule, now: i64) -> PulseResult<Schedule> {
    let project_id = schedule.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, &project_id)?;
    let name = check_name(&schedule.name, "定时任务名称")?;
    let scenario_id = schedule.scenario_id.trim().to_string();
    if scenario_id.is_empty() {
        return Err(PulseError::BadInput("请选择要运行的场景".into()));
    }
    let scenario = get_scenario(conn, &scenario_id)?;
    if scenario.project_id != project_id {
        return Err(PulseError::BadInput("场景不属于当前项目".into()));
    }
    let env_id = check_env(conn, &project_id, &trim_opt(&schedule.env_id))?;
    let dataset_id = check_dataset_ref(conn, &project_id, &trim_opt(&schedule.dataset_id))?;

    let trigger_type = schedule.trigger_type.trim().to_lowercase();
    if trigger_type != "interval" && trigger_type != "daily" {
        return Err(PulseError::BadInput("触发方式无效，仅支持 interval / daily".into()));
    }
    let interval_minutes = schedule.interval_minutes;
    if trigger_type == "interval" && !(1..=10_080).contains(&interval_minutes) {
        return Err(PulseError::BadInput("间隔分钟数需在 1–10080 之间".into()));
    }
    let daily_time = schedule.daily_time.trim().to_string();
    if trigger_type == "daily" && parse_daily_time(&daily_time).is_none() {
        return Err(PulseError::BadInput("每日时间格式应为 HH:MM（00:00–23:59）".into()));
    }
    let normalized_interval = if trigger_type == "interval" { interval_minutes } else { schedule.interval_minutes.clamp(1, 10_080) };
    let normalized_time = if parse_daily_time(&daily_time).is_some() { daily_time } else { "09:00".to_string() };

    let id = schedule.id.trim().to_string();
    let id = if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id };
    let existing = get_schedule(conn, &id).ok();
    if let Some(old) = &existing {
        if old.project_id != project_id {
            return Err(PulseError::BadInput("定时任务不属于当前项目".into()));
        }
    }
    let (created_at, last_run_at, last_status, last_run_id, next_run_at) = match &existing {
        Some(old) => {
            let same_trigger = old.trigger_type == trigger_type
                && old.interval_minutes == normalized_interval
                && old.daily_time == normalized_time;
            let next = if same_trigger && old.next_run_at > now {
                old.next_run_at
            } else {
                compute_next_run(&trigger_type, normalized_interval, &normalized_time, now)
            };
            (old.created_at, old.last_run_at, old.last_status.clone(), old.last_run_id.clone(), next)
        }
        None => (
            now,
            None,
            String::new(),
            None,
            compute_next_run(&trigger_type, normalized_interval, &normalized_time, now),
        ),
    };
    conn.execute(
        "INSERT INTO schedules (id, project_id, name, scenario_id, env_id, dataset_id, trigger_type, interval_minutes, daily_time, enabled, last_run_at, last_status, last_run_id, next_run_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, scenario_id = excluded.scenario_id, env_id = excluded.env_id,
           dataset_id = excluded.dataset_id, trigger_type = excluded.trigger_type,
           interval_minutes = excluded.interval_minutes, daily_time = excluded.daily_time,
           enabled = excluded.enabled, next_run_at = excluded.next_run_at, updated_at = excluded.updated_at",
        params![
            id,
            project_id,
            name,
            scenario_id,
            env_id,
            dataset_id,
            trigger_type,
            normalized_interval,
            normalized_time,
            if schedule.enabled { 1i64 } else { 0i64 },
            last_run_at,
            last_status,
            last_run_id,
            next_run_at,
            created_at,
            now
        ],
    )?;
    Ok(Schedule {
        id,
        project_id,
        name,
        scenario_id,
        env_id,
        dataset_id,
        trigger_type,
        interval_minutes: normalized_interval,
        daily_time: normalized_time,
        enabled: schedule.enabled,
        last_run_at,
        last_status,
        last_run_id,
        next_run_at,
        created_at,
        updated_at: now,
    })
}

pub fn delete_schedule(conn: &Connection, id: &str) -> PulseResult<()> {
    let n = conn.execute("DELETE FROM schedules WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(PulseError::NotFound(format!("定时任务 {id}")));
    }
    Ok(())
}

/// 到期且启用的定时任务（按 next_run_at 升序）。
pub fn due_schedules(conn: &Connection, now: i64) -> PulseResult<Vec<Schedule>> {
    let sql = format!("SELECT {SCHEDULE_COLUMNS} FROM schedules WHERE enabled = 1 AND next_run_at > 0 AND next_run_at <= ?1 ORDER BY next_run_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![now], row_to_schedule)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// 记录一次定时运行结果并推进 next_run_at。
pub fn record_schedule_run(
    conn: &Connection,
    id: &str,
    run_id: Option<&str>,
    status: &str,
    last_run_at: i64,
    next_run_at: i64,
) -> PulseResult<()> {
    conn.execute(
        "UPDATE schedules SET last_run_at = ?2, last_status = ?3, last_run_id = ?4, next_run_at = ?5, updated_at = ?2 WHERE id = ?1",
        params![id, last_run_at, status, run_id, next_run_at],
    )?;
    Ok(())
}

// ===================== 公共脚本库 =====================

const SCRIPT_COLUMNS: &str = "id, project_id, name, description, code, enabled, sort_order, created_at, updated_at";

fn row_to_script(row: &rusqlite::Row<'_>) -> rusqlite::Result<CommonScript> {
    let enabled: i64 = row.get(5)?;
    Ok(CommonScript {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        code: row.get(4)?,
        enabled: enabled != 0,
        sort_order: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

pub fn list_common_scripts(conn: &Connection, project_id: &str) -> PulseResult<Vec<CommonScript>> {
    let sql = format!("SELECT {SCRIPT_COLUMNS} FROM common_scripts WHERE project_id = ?1 ORDER BY sort_order ASC, created_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_script)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_common_script(conn: &Connection, id: &str) -> PulseResult<CommonScript> {
    let sql = format!("SELECT {SCRIPT_COLUMNS} FROM common_scripts WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_script)
        .map_err(|_| PulseError::NotFound(format!("公共脚本 {id}")))
}

pub fn save_common_script(conn: &Connection, script: CommonScript, now: i64) -> PulseResult<CommonScript> {
    let project_id = script.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    db::get_project(conn, &project_id)?;
    let name = check_name(&script.name, "公共脚本名称")?;
    let description = script.description.trim().to_string();
    if script.code.chars().count() > MAX_SCRIPT_CHARS {
        return Err(PulseError::BadInput(format!("公共脚本不能超过 {MAX_SCRIPT_CHARS} 个字符")));
    }
    let code = script.code.clone();
    let id = script.id.trim().to_string();
    let id = if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id };
    let existing = get_common_script(conn, &id).ok();
    if let Some(old) = &existing {
        if old.project_id != project_id {
            return Err(PulseError::BadInput("公共脚本不属于当前项目".into()));
        }
    }
    let created_at = existing.as_ref().map(|c| c.created_at).unwrap_or(now);
    conn.execute(
        "INSERT INTO common_scripts (id, project_id, name, description, code, enabled, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, description = excluded.description, code = excluded.code,
           enabled = excluded.enabled, sort_order = excluded.sort_order, updated_at = excluded.updated_at",
        params![
            id,
            project_id,
            name,
            description,
            code,
            if script.enabled { 1i64 } else { 0i64 },
            script.sort_order,
            created_at,
            now
        ],
    )?;
    Ok(CommonScript {
        id,
        project_id,
        name,
        description,
        code,
        enabled: script.enabled,
        sort_order: script.sort_order,
        created_at,
        updated_at: now,
    })
}

pub fn delete_common_script(conn: &Connection, id: &str) -> PulseResult<()> {
    let n = conn.execute("DELETE FROM common_scripts WHERE id = ?1", params![id])?;
    if n == 0 {
        return Err(PulseError::NotFound(format!("公共脚本 {id}")));
    }
    Ok(())
}

/// 把项目内启用的公共脚本按顺序拼成一段源码（供接口前后置脚本前置执行）。
pub fn common_scripts_source(conn: &Connection, project_id: &str) -> PulseResult<String> {
    let list = list_common_scripts(conn, project_id)?;
    let parts: Vec<String> = list
        .into_iter()
        .filter(|s| s.enabled && !s.code.trim().is_empty())
        .map(|s| {
            let safe_name: String = s.name.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
            format!("// ---- Pulse 公共脚本：{safe_name} ----\n{}\n", s.code)
        })
        .collect();
    Ok(parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::TestCase;
    use crate::models::{ApiSpec, AuthConfig, Environment, Project};

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        db::insert_project(
            &conn,
            &Project {
                id: "p1".into(),
                name: "演示项目".into(),
                description: String::new(),
                icon: String::new(),
                created_at: 1,
                updated_at: 1,
                interface_count: 0,
                environment_count: 0,
            },
        )
        .unwrap();
        let mut env = Environment {
            kind: "base".into(),
            id: "e1".into(),
            project_id: "p1".into(),
            name: "开发".into(),
            variables: vec![],
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_environment(&conn, &mut env).unwrap();
        let mut spec = ApiSpec {
            design_params: Default::default(),
            id: "i1".into(),
            project_id: "p1".into(),
            folder_id: None,
            name: "接口".into(),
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
        };
        db::upsert_interface(&conn, &mut spec).unwrap();
        let case = TestCase {
            id: "c1".into(),
            project_id: "p1".into(),
            interface_id: "i1".into(),
            name: "用例 A".into(),
            enabled: true,
            ..Default::default()
        };
        cases::save_case(&conn, case, 1).unwrap();
        conn
    }

    fn new_scenario() -> Scenario {
        Scenario {
            project_id: "p1".into(),
            name: " 登录流程 ".into(),
            env_id: Some("e1".into()),
            steps: vec![
                ScenarioStep { id: "s1".into(), kind: "case".into(), ref_id: "c1".into(), name: "登录".into(), enabled: true, ..Default::default() },
                ScenarioStep { id: "s2".into(), kind: "interface".into(), ref_id: "i1".into(), name: "".into(), enabled: false, ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn scenario_crud_and_validation() {
        let conn = setup();
        let saved = save_scenario(&conn, new_scenario(), 100).unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(saved.name, "登录流程");
        assert_eq!(saved.created_at, 100);
        assert_eq!(saved.updated_at, 100);
        assert_eq!(saved.steps.len(), 2);
        assert_eq!(saved.steps[1].enabled, false);
        assert!(saved.stop_on_failure);

        let list = list_scenarios(&conn, "p1").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, saved.id);
        assert_eq!(get_scenario(&conn, &saved.id).unwrap().name, "登录流程");

        // 更新保持 created_at，允许空步骤 ID 自动生成
        let mut upd = get_scenario(&conn, &saved.id).unwrap();
        upd.name = "改名".into();
        upd.steps[1].id = "".into();
        upd.steps[1].enabled = true;
        let updated = save_scenario(&conn, upd, 200).unwrap();
        assert_eq!(updated.name, "改名");
        assert_eq!(updated.created_at, 100);
        assert_eq!(updated.updated_at, 200);
        assert!(!updated.steps[1].id.is_empty());
        assert_ne!(updated.steps[1].id, "s2");

        // 校验
        let mut bad = new_scenario();
        bad.name = "  ".into();
        assert!(save_scenario(&conn, bad, 1).unwrap_err().to_string().contains("场景名称不能为空"));
        let mut bad = new_scenario();
        bad.steps[0].ref_id = "ghost".into();
        assert!(save_scenario(&conn, bad, 1).is_err());
        let mut bad = new_scenario();
        bad.steps[0].kind = "video".into();
        assert!(save_scenario(&conn, bad, 1).unwrap_err().to_string().contains("步骤类型无效"));
        let mut bad = new_scenario();
        bad.env_id = Some("ghost".into());
        assert!(save_scenario(&conn, bad, 1).is_err());
        let mut bad = new_scenario();
        bad.project_id = "ghost".into();
        assert!(save_scenario(&conn, bad, 1).is_err());

        delete_scenario(&conn, &saved.id).unwrap();
        assert!(list_scenarios(&conn, "p1").unwrap().is_empty());
        assert!(matches!(delete_scenario(&conn, "missing").unwrap_err(), PulseError::NotFound(_)));
    }

    #[test]
    fn dataset_crud_normalizes_rows_and_maps_variables() {
        let conn = setup();
        let ds = TestDataset {
            project_id: "p1".into(),
            name: " 用户数据 ".into(),
            columns: vec!["name".into(), " age ".into()],
            rows: vec![vec!["张三".into()], vec!["李四".into(), "18".into(), "多余".into()]],
            ..Default::default()
        };
        let saved = save_dataset(&conn, ds, 10).unwrap();
        assert_eq!(saved.name, "用户数据");
        assert_eq!(saved.columns, vec!["name".to_string(), "age".to_string()]);
        assert_eq!(saved.rows.len(), 2);
        assert_eq!(saved.rows[0], vec!["张三".to_string(), String::new()]);
        assert_eq!(saved.rows[1], vec!["李四".to_string(), "18".to_string()]);
        assert_eq!(list_datasets(&conn, "p1").unwrap().len(), 1);

        let vars = dataset_rows(&conn, "p1", &saved.id).unwrap();
        assert_eq!(vars.len(), 2);
        assert_eq!(vars[0].get("name").map(String::as_str), Some("张三"));
        assert_eq!(vars[0].get("age").map(String::as_str), Some(""));
        assert_eq!(vars[1].get("age").map(String::as_str), Some("18"));
        assert!(dataset_rows(&conn, "p2", &saved.id).unwrap_err().to_string().contains("数据集不属于当前项目"));

        // 更新保留 created_at
        let mut upd = get_dataset(&conn, &saved.id).unwrap();
        upd.description = "说明".into();
        let updated = save_dataset(&conn, upd, 20).unwrap();
        assert_eq!(updated.created_at, 10);
        assert_eq!(updated.updated_at, 20);

        // 校验
        let bad = TestDataset { project_id: "p1".into(), name: "x".into(), columns: vec![], ..Default::default() };
        assert!(save_dataset(&conn, bad, 1).unwrap_err().to_string().contains("至少需要一列"));
        let bad = TestDataset {
            project_id: "p1".into(),
            name: "x".into(),
            columns: vec!["a".into(), " a ".into()],
            ..Default::default()
        };
        assert!(save_dataset(&conn, bad, 1).unwrap_err().to_string().contains("列名重复"));
        let bad = TestDataset { project_id: "p1".into(), name: " ".into(), columns: vec!["a".into()], ..Default::default() };
        assert!(save_dataset(&conn, bad, 1).unwrap_err().to_string().contains("数据集名称不能为空"));

        delete_dataset(&conn, &saved.id).unwrap();
        assert!(list_datasets(&conn, "p1").unwrap().is_empty());
    }

    #[test]
    fn schedule_crud_preserves_state_and_advances_next_run() {
        let conn = setup();
        let scenario = save_scenario(&conn, new_scenario(), 100).unwrap();
        let sch = Schedule {
            project_id: "p1".into(),
            name: "夜间回归".into(),
            scenario_id: scenario.id.clone(),
            env_id: Some("e1".into()),
            trigger_type: "interval".into(),
            interval_minutes: 5,
            enabled: true,
            ..Default::default()
        };
        let saved = save_schedule(&conn, sch, 1_000_000).unwrap();
        assert_eq!(saved.next_run_at, 1_000_000 + 5 * 60_000);
        assert_eq!(saved.last_status, "");
        assert!(saved.last_run_at.is_none());

        record_schedule_run(&conn, &saved.id, Some("run-1"), "passed", 1_100_000, 1_100_000 + 300_000).unwrap();
        let after = get_schedule(&conn, &saved.id).unwrap();
        assert_eq!(after.last_run_id.as_deref(), Some("run-1"));
        assert_eq!(after.last_status, "passed");
        assert_eq!(after.last_run_at, Some(1_100_000));

        // 仅改名且触发未变：保留 next_run_at 与最近运行状态
        let mut upd = after.clone();
        upd.name = "改名".into();
        let kept = save_schedule(&conn, upd, 1_200_000).unwrap();
        assert_eq!(kept.next_run_at, 1_400_000);
        assert_eq!(kept.created_at, 1_000_000);
        assert_eq!(kept.last_status, "passed");
        assert_eq!(kept.last_run_id.as_deref(), Some("run-1"));

        // 修改间隔：重新计算 next_run_at
        let mut upd = kept.clone();
        upd.interval_minutes = 10;
        let recomputed = save_schedule(&conn, upd, 2_000_000).unwrap();
        assert_eq!(recomputed.next_run_at, 2_000_000 + 600_000);

        // 到期查询
        due_schedules(&conn, 2_500_000).unwrap().is_empty().then_some(()).unwrap();
        assert!(due_schedules(&conn, 2_700_000).unwrap().iter().any(|s| s.id == saved.id));

        // 校验
        let mut bad = new_scenario_schedule(&scenario.id);
        bad.trigger_type = "cron".into();
        assert!(save_schedule(&conn, bad, 1).unwrap_err().to_string().contains("触发方式无效"));
        let mut bad = new_scenario_schedule(&scenario.id);
        bad.interval_minutes = 0;
        assert!(save_schedule(&conn, bad, 1).unwrap_err().to_string().contains("间隔分钟数"));
        let mut bad = new_scenario_schedule(&scenario.id);
        bad.daily_time = "9:00".into();
        bad.trigger_type = "daily".into();
        assert!(save_schedule(&conn, bad, 1).unwrap_err().to_string().contains("HH:MM"));
        let mut bad = new_scenario_schedule("ghost");
        bad.name = "x".into();
        assert!(save_schedule(&conn, bad, 1).is_err());

        // 删除场景级联删除定时任务
        delete_scenario(&conn, &scenario.id).unwrap();
        assert!(list_schedules(&conn, "p1").unwrap().is_empty());
    }

    fn new_scenario_schedule(scenario_id: &str) -> Schedule {
        Schedule {
            project_id: "p1".into(),
            name: "定时".into(),
            scenario_id: scenario_id.into(),
            trigger_type: "interval".into(),
            interval_minutes: 60,
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn daily_next_run_uses_local_hhmm() {
        let base = Local.with_ymd_and_hms(2026, 1, 15, 10, 0, 0).single().unwrap().timestamp_millis();
        let next = compute_next_run("daily", 0, "09:30", base);
        let dt = Local.timestamp_millis_opt(next).single().unwrap();
        assert_eq!(dt.format("%Y-%m-%d %H:%M").to_string(), "2026-01-16 09:30");

        let early = Local.with_ymd_and_hms(2026, 1, 15, 8, 0, 0).single().unwrap().timestamp_millis();
        let next2 = compute_next_run("daily", 0, "09:30", early);
        let dt2 = Local.timestamp_millis_opt(next2).single().unwrap();
        assert_eq!(dt2.format("%Y-%m-%d %H:%M").to_string(), "2026-01-15 09:30");

        assert_eq!(compute_next_run("interval", 2, "09:00", 1_000), 1_000 + 120_000);
        assert_eq!(compute_next_run("interval", 0, "09:00", 1_000), 1_000 + 60_000);
        assert_eq!(parse_daily_time("23:59"), Some((23, 59)));
        assert_eq!(parse_daily_time("24:00"), None);
        assert_eq!(parse_daily_time("9:00"), None);
    }

    #[test]
    fn common_scripts_order_and_prepend_source() {
        let conn = setup();
        let mk = |name: &str, code: &str, enabled: bool, sort_order: i64| CommonScript {
            project_id: "p1".into(),
            name: name.into(),
            description: String::new(),
            code: code.into(),
            enabled,
            sort_order,
            ..Default::default()
        };
        let a = save_common_script(&conn, mk("第二个", "function b(){ return 2; }", true, 2), 100).unwrap();
        let b = save_common_script(&conn, mk("第一个", "function a(){ return 1; }", true, 1), 200).unwrap();
        let c = save_common_script(&conn, mk("停用", "function c(){ return 3; }", false, 0), 300).unwrap();
        assert_eq!(a.created_at, 100);

        let list = list_common_scripts(&conn, "p1").unwrap();
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["停用", "第一个", "第二个"]);
        let src = common_scripts_source(&conn, "p1").unwrap();
        assert!(!src.contains("function c()"), "{src}");
        let pos_a = src.find("function a()").unwrap();
        let pos_b = src.find("function b()").unwrap();
        assert!(pos_a < pos_b, "{src}");
        assert!(src.contains("公共脚本：第一个"));

        let mut bad = mk(" ", "", true, 0);
        bad.project_id = "p1".into();
        assert!(save_common_script(&conn, bad, 1).unwrap_err().to_string().contains("公共脚本名称不能为空"));
        let bad = CommonScript { project_id: "p1".into(), name: "超长".into(), code: "x".repeat(MAX_SCRIPT_CHARS + 1), ..Default::default() };
        assert!(save_common_script(&conn, bad, 1).unwrap_err().to_string().contains("不能超过"));

        delete_common_script(&conn, &a.id).unwrap();
        delete_common_script(&conn, &b.id).unwrap();
        delete_common_script(&conn, &c.id).unwrap();
        assert!(list_common_scripts(&conn, "p1").unwrap().is_empty());
        assert!(common_scripts_source(&conn, "p1").unwrap().is_empty());
    }
}
