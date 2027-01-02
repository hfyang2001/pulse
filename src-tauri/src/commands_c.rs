//! Phase C 命令层：变量 / 全局参数 / 数据模型 / 公共响应 / 响应示例 / 扩展设置 / 备份 / 导入导出。
use tauri::State;

use crate::docs_c::{self, CommonResponse, DataModel, ResponseExample};
use crate::error::{PulseError, PulseResult};
use crate::importexport::{self, ImportResult, ParsedCurl};
use crate::netclient::{self, DataInfo, ExtSettings};
use crate::state::AppState;
use crate::vars::{self, ProjectCommon, Variable};

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[tauri::command]
pub fn list_variables(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Variable>> {
    let conn = lock_db(&state)?;
    vars::list_variables(&conn, &project_id)
}

#[tauri::command]
pub fn save_variable(state: State<'_, AppState>, variable: Variable) -> PulseResult<Variable> {
    let conn = lock_db(&state)?;
    let saved = vars::save_variable(&conn, variable, now_ms())?;
    state.invalidate_search();
    Ok(saved)
}

#[tauri::command]
pub fn delete_variable(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    vars::delete_variable(&conn, &id)
}

#[tauri::command]
pub fn list_project_common(state: State<'_, AppState>, project_id: String) -> PulseResult<ProjectCommon> {
    let conn = lock_db(&state)?;
    vars::get_project_common(&conn, &project_id)
}

#[tauri::command]
pub fn save_project_common(state: State<'_, AppState>, common: ProjectCommon) -> PulseResult<ProjectCommon> {
    let conn = lock_db(&state)?;
    vars::save_project_common(&conn, common, now_ms())
}

#[tauri::command]
pub fn list_data_models(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<DataModel>> {
    let conn = lock_db(&state)?;
    docs_c::list_data_models(&conn, &project_id)
}

#[tauri::command]
pub fn save_data_model(state: State<'_, AppState>, model: DataModel) -> PulseResult<DataModel> {
    let conn = lock_db(&state)?;
    let saved = docs_c::save_data_model(&conn, model, now_ms())?;
    drop(conn);
    state.invalidate_search();
    Ok(saved)
}

#[tauri::command]
pub fn delete_data_model(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    docs_c::delete_data_model(&conn, &id)?;
    drop(conn);
    state.invalidate_search();
    Ok(())
}

#[tauri::command]
pub fn list_model_references(state: State<'_, AppState>, project_id: String, model_id: String) -> PulseResult<Vec<docs_c::ModelReferenceItem>> {
    let conn = lock_db(&state)?;
    docs_c::list_model_references(&conn, &project_id, &model_id)
}

#[tauri::command]
pub fn list_common_responses(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<CommonResponse>> {
    let conn = lock_db(&state)?;
    docs_c::list_common_responses(&conn, &project_id)
}

#[tauri::command]
pub fn save_common_response(state: State<'_, AppState>, resp: CommonResponse) -> PulseResult<CommonResponse> {
    let conn = lock_db(&state)?;
    docs_c::save_common_response(&conn, resp, now_ms())
}

#[tauri::command]
pub fn delete_common_response(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    docs_c::delete_common_response(&conn, &id)
}

#[tauri::command]
pub fn list_common_response_refs(
    state: State<'_, AppState>,
    project_id: String,
    common_id: String,
) -> PulseResult<Vec<docs_c::CommonResponseRefItem>> {
    let conn = lock_db(&state)?;
    docs_c::list_common_response_refs(&conn, &project_id, &common_id)
}

#[tauri::command]
pub fn list_response_examples(state: State<'_, AppState>, interface_id: String) -> PulseResult<Vec<ResponseExample>> {
    let conn = lock_db(&state)?;
    docs_c::list_response_examples(&conn, &interface_id)
}

#[tauri::command]
pub fn save_response_example(state: State<'_, AppState>, example: ResponseExample) -> PulseResult<ResponseExample> {
    let conn = lock_db(&state)?;
    docs_c::save_response_example(&conn, example, now_ms())
}

#[tauri::command]
pub fn delete_response_example(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    docs_c::delete_response_example(&conn, &id)
}

#[tauri::command]
pub fn get_ext_settings(state: State<'_, AppState>) -> PulseResult<ExtSettings> {
    let conn = lock_db(&state)?;
    netclient::load_ext_settings(&conn)
}

#[tauri::command]
pub fn save_ext_settings(state: State<'_, AppState>, settings: ExtSettings) -> PulseResult<ExtSettings> {
    let conn = lock_db(&state)?;
    netclient::save_ext_settings(&conn, &settings)?;
    netclient::load_ext_settings(&conn)
}

#[tauri::command]
pub fn backup_database(state: State<'_, AppState>, target_path: String) -> PulseResult<String> {
    let conn = lock_db(&state)?;
    netclient::backup_database(&conn, target_path.trim())
}

#[tauri::command]
pub fn get_data_info(state: State<'_, AppState>) -> PulseResult<DataInfo> {
    let conn = lock_db(&state)?;
    netclient::data_info(&conn, &state.data_dir)
}

/// 用 JSON Schema（常用子集）校验一段响应体文本。
#[tauri::command]
pub fn validate_json_schema(
    schema: String,
    body: String,
) -> PulseResult<crate::schema_check::SchemaCheckResult> {
    crate::schema_check::validate_text(&schema, &body)
}

#[tauri::command]
pub fn parse_curl(content: String) -> PulseResult<ParsedCurl> {
    importexport::parse_curl(&content)
}

#[tauri::command]
pub fn import_data(
    state: State<'_, AppState>,
    project_id: String,
    format: String,
    content: String,
    conflict: Option<String>,
) -> PulseResult<ImportResult> {
    let result = {
        let conn = lock_db(&state)?;
        let conflict = conflict.as_deref().unwrap_or("skip");
        let result = importexport::import_data(&conn, &project_id, &format, &content, conflict, now_ms())?;
        crate::db::touch_project(&conn, &project_id, now_ms());
        result
    };
    state.invalidate_search();
    Ok(result)
}

#[tauri::command]
pub fn export_data(
    state: State<'_, AppState>,
    project_id: String,
    format: String,
    target_path: String,
    folder_id: Option<String>,
    interface_ids: Option<Vec<String>>,
) -> PulseResult<String> {
    let scope = importexport::ExportScope { folder_id, interface_ids };
    let content = {
        let conn = lock_db(&state)?;
        importexport::export_data_scoped(&conn, &project_id, &format, &scope)?
    };
    let path = target_path.trim();
    if path.is_empty() {
        return Err(PulseError::BadInput("导出路径不能为空".into()));
    }
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, content)?;
    Ok(path.to_string())
}
