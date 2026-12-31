//! 第 4 步命令层：测试深度（测试场景 / 测试数据 / 定时套件 / 公共脚本库 / JUnit 导出）。
use tauri::{AppHandle, State};

use crate::cases::{self, TestCase};
use crate::error::{PulseError, PulseResult};
use crate::runner::{self, RunReportDetail};
use crate::state::AppState;
use crate::testing::{self, CommonScript, Schedule, Scenario, TestDataset};

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ===================== 用例与报告 =====================

#[tauri::command]
pub fn list_project_cases(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<TestCase>> {
    let conn = lock_db(&state)?;
    cases::list_cases_by_project(&conn, project_id.trim())
}

#[tauri::command]
pub fn export_run_junit(state: State<'_, AppState>, run_id: String, path: String) -> PulseResult<String> {
    let conn = lock_db(&state)?;
    runner::export_run_junit(&conn, &run_id, path.trim())
}

// ===================== 测试场景 =====================

#[tauri::command]
pub fn list_scenarios(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Scenario>> {
    let conn = lock_db(&state)?;
    testing::list_scenarios(&conn, project_id.trim())
}

#[tauri::command]
pub fn save_scenario(state: State<'_, AppState>, scenario: Scenario) -> PulseResult<Scenario> {
    let conn = lock_db(&state)?;
    testing::save_scenario(&conn, scenario, now_ms())
}

#[tauri::command]
pub fn delete_scenario(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    testing::delete_scenario(&conn, &id)
}

#[tauri::command]
pub async fn run_scenario(
    app: AppHandle,
    state: State<'_, AppState>,
    scenario_id: String,
    env_id: Option<String>,
    dataset_id: Option<String>,
) -> PulseResult<RunReportDetail> {
    runner::run_scenario(
        &state,
        Some(&app),
        scenario_id.trim(),
        env_id.as_deref(),
        dataset_id.as_deref(),
    )
    .await
}

// ===================== 测试数据集 =====================

#[tauri::command]
pub fn list_datasets(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<TestDataset>> {
    let conn = lock_db(&state)?;
    testing::list_datasets(&conn, project_id.trim())
}

#[tauri::command]
pub fn save_dataset(state: State<'_, AppState>, dataset: TestDataset) -> PulseResult<TestDataset> {
    let conn = lock_db(&state)?;
    testing::save_dataset(&conn, dataset, now_ms())
}

#[tauri::command]
pub fn delete_dataset(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    testing::delete_dataset(&conn, &id)
}

// ===================== 定时套件 =====================

#[tauri::command]
pub fn list_schedules(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Schedule>> {
    let conn = lock_db(&state)?;
    testing::list_schedules(&conn, project_id.trim())
}

#[tauri::command]
pub fn save_schedule(state: State<'_, AppState>, schedule: Schedule) -> PulseResult<Schedule> {
    let conn = lock_db(&state)?;
    testing::save_schedule(&conn, schedule, now_ms())
}

#[tauri::command]
pub fn delete_schedule(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    testing::delete_schedule(&conn, &id)
}

// ===================== 公共脚本库 =====================

#[tauri::command]
pub fn list_common_scripts(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<CommonScript>> {
    let conn = lock_db(&state)?;
    testing::list_common_scripts(&conn, project_id.trim())
}

#[tauri::command]
pub fn save_common_script(state: State<'_, AppState>, script: CommonScript) -> PulseResult<CommonScript> {
    let conn = lock_db(&state)?;
    testing::save_common_script(&conn, script, now_ms())
}

#[tauri::command]
pub fn delete_common_script(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    testing::delete_common_script(&conn, &id)
}
