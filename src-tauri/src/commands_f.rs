//! 新增能力命令层：历史分页 / 收藏夹 / 备份恢复与迁移（P1-5、P0-2…）。
use tauri::{AppHandle, State};

use crate::backup::{self, BackupEntry, FullBackupManifest};
use crate::db::{self, HistoryFilter, HistoryPage};
use crate::error::{PulseError, PulseResult};
use crate::favorites::{self, Favorite};
use crate::state::AppState;

fn lock_db(state: &AppState) -> PulseResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ===================== 历史服务端筛选分页 (P1-5) =====================

#[tauri::command]
pub fn list_history_page(state: State<'_, AppState>, filter: HistoryFilter) -> PulseResult<HistoryPage> {
    let conn = lock_db(&state)?;
    db::history_page(&conn, &filter)
}

#[tauri::command]
pub fn clear_history_filtered(state: State<'_, AppState>, filter: HistoryFilter) -> PulseResult<usize> {
    let conn = lock_db(&state)?;
    db::clear_history_filtered(&conn, &filter)
}

// ===================== 收藏夹 (P1-5) =====================

#[tauri::command]
pub fn list_favorites(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<Favorite>> {
    let conn = lock_db(&state)?;
    favorites::list_favorites(&conn, &project_id)
}

#[tauri::command]
pub fn save_favorite(state: State<'_, AppState>, favorite: Favorite) -> PulseResult<Favorite> {
    let conn = lock_db(&state)?;
    favorites::save_favorite(&conn, favorite, now_ms())
}

#[tauri::command]
pub fn delete_favorite(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    favorites::delete_favorite(&conn, &id)
}

// ===================== 目录鉴权与脚本继承 (P1-3) =====================

#[tauri::command]
pub fn get_folder_config(state: State<'_, AppState>, folder_id: String) -> PulseResult<crate::folder_cfg::FolderConfig> {
    let conn = lock_db(&state)?;
    crate::folder_cfg::get_folder_config(&conn, &folder_id)
}

#[tauri::command]
pub fn save_folder_config(
    state: State<'_, AppState>,
    config: crate::folder_cfg::FolderConfig,
) -> PulseResult<crate::folder_cfg::FolderConfig> {
    let conn = lock_db(&state)?;
    crate::folder_cfg::save_folder_config(&conn, config, now_ms())
}

// ===================== 多窗口 / 标签拖出 =====================

fn encode_query_component(raw: &str) -> String {
    let mut out = String::new();
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 把某个标签拖出为独立窗口：新窗口加载同一前端并以 `?popout=<tabKey>&project=<projectId>` 只恢复该标签。
/// 主窗口在调用前已把草稿快照持久化到本机存储，新窗口直接复用。
/// 在独立窗口中打开指定标签（popout 模式）。
/// 必须声明为 async：同步命令会在主线程执行，Windows 下构建 WebView2 窗口会阻塞等待事件循环导致命令永不返回。
#[tauri::command]
pub async fn open_popout_window(app: AppHandle, tab_key: String, project_id: String) -> PulseResult<String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let key = tab_key.trim();
    if key.is_empty() {
        return Err(PulseError::BadInput("标签 key 不能为空".into()));
    }
    let label = format!("popout-{}", uuid::Uuid::new_v4().simple());
    let url = format!(
        "index.html?popout={}&project={}",
        encode_query_component(key),
        encode_query_component(project_id.trim())
    );
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
        .title("Pulse · 独立标签")
        .inner_size(1180.0, 760.0)
        .min_inner_size(720.0, 480.0);
    // debug 验收：主窗口通过 PULSE_CDP_PORT 开启了远程调试参数；
    // 多 WebView 共享同一 WebView2 用户数据目录时浏览器参数必须一致，否则创建会报 0x8007139F。
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("PULSE_CDP_PORT") {
        let p = port.trim();
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            builder = builder
                .additional_browser_args(&format!("--remote-debugging-port={p} --remote-allow-origins=*"));
        }
    }
    let window = builder
        .build()
        .map_err(|e| PulseError::Other(format!("创建独立窗口失败：{e}")))?;
    let _ = window.set_focus();
    Ok(label)
}

// ===================== 备份恢复与全量迁移 (P0-2) =====================

/// 列出数据目录下的可恢复备份（升级前 / 启动自动 / 恢复前保护 / 手动放入的 *.bak）。
#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> PulseResult<Vec<BackupEntry>> {
    Ok(backup::list_backups(&state.data_dir))
}

/// 用指定备份文件替换当前数据库；替换前自动保留当前库到 `pulse.db.before-restore.bak`。
/// 成功后由前端调用 `relaunch_app` 重启应用让新库生效。
#[tauri::command]
pub fn restore_database(state: State<'_, AppState>, path: String) -> PulseResult<String> {
    let source = path.trim();
    if source.is_empty() {
        return Err(PulseError::BadInput("备份文件路径不能为空".into()));
    }
    {
        let mut conn = lock_db(&state)?;
        backup::restore_database_live(&mut *conn, &state.data_dir, std::path::Path::new(source))?;
    }
    Ok(format!("已恢复备份：{source}"))
}

/// 重启应用（恢复备份 / 导入全量包后让新数据库生效）。
#[tauri::command]
pub fn relaunch_app(_app: AppHandle) -> PulseResult<()> {
    let exe = std::env::current_exe().map_err(|e| PulseError::Other(format!("无法定位程序路径：{e}")))?;
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::Command::new(exe)
        .args(args)
        .spawn()
        .map_err(|e| PulseError::Other(format!("重新启动失败：{e}")))?;
    // 稍等片刻让新进程完成初始化，再退出当前实例（避免两个实例同时写同一个 WAL）
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        std::process::exit(0);
    });
    Ok(())
}

/// 导出全量数据包到指定目录（pulse.db 快照 + blobs/ + selftest-images/ + 清单）。
#[tauri::command]
pub fn export_full_backup(state: State<'_, AppState>, target_dir: String, include_history: Option<bool>) -> PulseResult<FullBackupManifest> {
    let conn = lock_db(&state)?;
    backup::export_full_backup(
        &conn,
        &state.data_dir,
        std::path::Path::new(target_dir.trim()),
        include_history.unwrap_or(true),
        env!("CARGO_PKG_VERSION"),
    )
}

/// 从全量数据包目录导入并覆盖本机数据（先保留当前库备份；成功后由前端重启应用）。
#[tauri::command]
pub fn import_full_backup(state: State<'_, AppState>, source_dir: String) -> PulseResult<FullBackupManifest> {
    let mut conn = lock_db(&state)?;
    backup::import_full_backup(&mut *conn, &state.data_dir, std::path::Path::new(source_dir.trim()))
}
