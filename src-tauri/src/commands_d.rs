//! Phase D 命令层：接口脚本 / 测试用例 / 测试计划与报告 / Mock 服务。
use tauri::{AppHandle, State};

use crate::cases::{self, TestCase};
use crate::error::{PulseError, PulseResult};
use crate::mock::{self, MockLogEntry, MockRule, MockServerStatus};
use crate::runner::{self, CaseRunResult, RunPlanPayload, RunReportDetail, RunSummary};
use crate::script::{self, InterfaceScripts};
use crate::state::AppState;

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ===================== scripts =====================

#[tauri::command]
pub fn get_interface_scripts(state: State<'_, AppState>, interface_id: String) -> PulseResult<InterfaceScripts> {
    let conn = lock_db(&state)?;
    script::get_scripts(&conn, &interface_id)
}

#[tauri::command]
pub fn save_interface_scripts(state: State<'_, AppState>, scripts: InterfaceScripts) -> PulseResult<InterfaceScripts> {
    let conn = lock_db(&state)?;
    script::save_scripts(&conn, scripts, now_ms())
}

#[tauri::command]
pub async fn get_node_status(state: State<'_, AppState>) -> PulseResult<script::NodeStatus> {
    let configured = {
        let conn = lock_db(&state)?;
        crate::db::get_settings(&conn)?.node_path
    };
    Ok(script::detect_node_status(&configured).await)
}

#[tauri::command]
pub async fn set_node_executable_path(state: State<'_, AppState>, path: String) -> PulseResult<script::NodeStatus> {
    let trimmed = path.trim().to_string();
    if !trimmed.is_empty() {
        // 先校验该路径确实是可运行的 Node.js，避免保存错误路径后所有脚本都失败
        let mut cmd = tokio::process::Command::new(&trimmed);
        cmd.arg("--version")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        cmd.env_remove("ELECTRON_RUN_AS_NODE").env_remove("NODE_OPTIONS");
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let out = tokio::time::timeout(std::time::Duration::from_secs(4), cmd.output()).await;
        match out {
            Ok(Ok(o)) if o.status.success() => {}
            _ => {
                return Err(PulseError::BadInput(
                    "所选文件不是可运行的 Node.js，请选择 node.exe（例如绿色版解压目录中的 node.exe）".into(),
                ));
            }
        }
    }
    {
        let conn = lock_db(&state)?;
        let mut settings = crate::db::get_settings(&conn)?;
        settings.node_path = trimmed.clone();
        crate::db::save_settings(&conn, &settings)?;
    }
    script::set_custom_node_path(&trimmed);
    let configured = {
        let conn = lock_db(&state)?;
        crate::db::get_settings(&conn)?.node_path
    };
    Ok(script::detect_node_status(&configured).await)
}

// ===================== cases =====================

#[tauri::command]
pub fn list_cases(state: State<'_, AppState>, interface_id: String) -> PulseResult<Vec<TestCase>> {
    let conn = lock_db(&state)?;
    cases::list_cases(&conn, &interface_id)
}

#[tauri::command]
pub fn save_case(state: State<'_, AppState>, case: TestCase) -> PulseResult<TestCase> {
    let conn = lock_db(&state)?;
    cases::save_case(&conn, case, now_ms())
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCaseResult {
    pub case: TestCase,
    pub summary: cases::SyncCaseSummary,
}

/// 从接口配置（可选传入当前打开的接口草稿 interface_spec，否则读库）同步 URL/Params/Headers/Body 结构到用例，
/// 同步参数名与新增字段、保留用例已填的参数值；返回合并后的用例（不自动保存）。
#[tauri::command]
pub fn sync_case_from_interface(
    state: State<'_, AppState>,
    case: TestCase,
    options: Option<cases::SyncCaseOptions>,
    interface_spec: Option<crate::models::ApiSpec>,
) -> PulseResult<SyncCaseResult> {
    let opts = options.unwrap_or_default();
    let spec = match interface_spec.filter(|s| s.id.trim() == case.interface_id.trim()) {
        Some(s) => s,
        None => {
            let conn = lock_db(&state)?;
            crate::db::get_interface(&conn, case.interface_id.trim())?
        }
    };
    let mut next = case;
    let summary = cases::sync_case_from_spec(&mut next, &spec, &opts)?;
    Ok(SyncCaseResult { case: next, summary })
}

#[tauri::command]
pub fn delete_case(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    cases::delete_case(&conn, &id)
}

#[tauri::command]
pub async fn run_case(state: State<'_, AppState>, case_id: String, env_id: Option<String>) -> PulseResult<CaseRunResult> {
    let env = env_id.as_deref().filter(|s| !s.is_empty());
    runner::run_case_by_id(&state, case_id.trim(), env).await
}

// ===================== test plans & reports =====================

#[tauri::command]
pub async fn run_test_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: RunPlanPayload,
) -> PulseResult<RunReportDetail> {
    runner::run_plan(&state, Some(&app), &payload).await
}

#[tauri::command]
pub fn list_runs(state: State<'_, AppState>, project_id: String, limit: Option<u32>) -> PulseResult<Vec<RunSummary>> {
    let conn = lock_db(&state)?;
    runner::list_runs(&conn, &project_id, limit.unwrap_or(50))
}

#[tauri::command]
pub fn get_run(state: State<'_, AppState>, run_id: String) -> PulseResult<RunReportDetail> {
    let conn = lock_db(&state)?;
    runner::get_run(&conn, &run_id)
}

#[tauri::command]
pub fn delete_run(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    runner::delete_run(&conn, &id)
}

#[tauri::command]
pub fn export_run_json(state: State<'_, AppState>, run_id: String, path: String) -> PulseResult<String> {
    let conn = lock_db(&state)?;
    runner::export_run_json(&conn, &run_id, path.trim())
}

// ===================== mock server =====================

#[tauri::command]
pub fn list_mock_rules(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<MockRule>> {
    let conn = lock_db(&state)?;
    mock::list_rules(&conn, &project_id)
}

#[tauri::command]
pub fn save_mock_rule(state: State<'_, AppState>, rule: MockRule) -> PulseResult<MockRule> {
    let conn = lock_db(&state)?;
    let saved = mock::save_rule(&conn, rule, now_ms())?;
    let st = mock::status().unwrap_or_default();
    if st.running && st.project_id == saved.project_id {
        if let Ok(rules) = mock::list_rules(&conn, &saved.project_id) {
            mock::refresh_rules(&saved.project_id, rules);
        }
    }
    Ok(saved)
}

#[tauri::command]
pub fn delete_mock_rule(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    mock::delete_rule(&conn, &id)?;
    let st = mock::status().unwrap_or_default();
    if st.running && !st.project_id.is_empty() {
        if let Ok(rules) = mock::list_rules(&conn, &st.project_id) {
            mock::refresh_rules(&st.project_id, rules);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn start_mock_server(state: State<'_, AppState>, project_id: String, port: u16) -> PulseResult<MockServerStatus> {
    let rules = {
        let conn = lock_db(&state)?;
        mock::list_rules(&conn, &project_id)?
    };
    mock::start(&project_id, port, rules).await
}

#[tauri::command]
pub fn stop_mock_server() -> PulseResult<MockServerStatus> {
    mock::stop()
}

#[tauri::command]
pub fn get_mock_status() -> PulseResult<MockServerStatus> {
    mock::status()
}

#[tauri::command]
pub fn list_mock_logs(limit: Option<u32>) -> PulseResult<Vec<MockLogEntry>> {
    mock::logs(limit.unwrap_or(100))
}

/// 预览 Mock 响应体：按规则的生成模式连续产出 count 份样本（不消耗真实流水号）。
#[tauri::command]
pub fn preview_mock_rule(rule: MockRule, count: Option<u32>) -> PulseResult<Vec<String>> {
    Ok(mock::preview_rule(&rule, count.unwrap_or(3)))
}
