//! 界面内存优化：利用 WebView2 官方 `MemoryUsageTargetLevel`（Runtime 114+）做后台低内存压缩与手动缓存释放。
//! 该接口只调整 Chromium 的缓存回收/GC 积极程度，不刷新页面、不销毁 DOM 与应用状态，不中断后端 Rust 服务（Mock/定时器照常运行）。
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::Manager;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::state::AppState;

static WINDOW_FOCUSED: AtomicBool = AtomicBool::new(true);
static LOW_ACTIVE: AtomicBool = AtomicBool::new(false);

fn set_webview_low(win: &tauri::WebviewWindow, low: bool) {
    // 只在状态真实切换时下发，避免重复触发 GC 造成抖动
    let changed = if low {
        !LOW_ACTIVE.swap(true, Ordering::SeqCst)
    } else {
        LOW_ACTIVE.swap(false, Ordering::SeqCst)
    };
    if !changed {
        return;
    }
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL};
        use windows_core::Interface;
        let target = COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL(if low { 1 } else { 0 });
        let _ = win.with_webview(move |pw| {
            // SAFETY: with_webview 的闭包由 Tauri 事件循环在主线程执行，满足 WebView2 STA COM 线程要求
            unsafe {
                if let Ok(core) = pw.controller().CoreWebView2() {
                    if let Ok(v19) = core.cast::<ICoreWebView2_19>() {
                        let _ = v19.SetMemoryUsageTargetLevel(target);
                    }
                }
            }
        });
    }
}

fn background_low_enabled(state: &AppState) -> bool {
    if let Ok(conn) = state.db.lock() {
        db::get_background_low_memory(&conn).unwrap_or(true)
    } else {
        true
    }
}

/// 窗口失焦：延迟 10 秒若仍未回前台则进入低内存；重新聚焦立即恢复正常模式。
pub fn on_window_focus(app: &tauri::AppHandle, focused: bool) {
    let Some(win) = app.get_webview_window("main") else { return };
    if focused {
        WINDOW_FOCUSED.store(true, Ordering::SeqCst);
        set_webview_low(&win, false);
    } else {
        WINDOW_FOCUSED.store(false, Ordering::SeqCst);
        let win_bg = win.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let state = win_bg.app_handle().state::<AppState>();
            let still_bg = !WINDOW_FOCUSED.load(Ordering::SeqCst) && !win_bg.is_focused().unwrap_or(false);
            if still_bg && background_low_enabled(&state) {
                set_webview_low(&win_bg, true);
            }
        });
    }
}

/// 最小化窗口：即使偶发未触发失焦回调，也在 3 秒后进入低内存。
pub fn on_window_resized(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    if win.is_minimized().unwrap_or(false) {
        let win_bg = win.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if win_bg.is_minimized().unwrap_or(false) {
                let state = win_bg.app_handle().state::<AppState>();
                if background_low_enabled(&state) {
                    set_webview_low(&win_bg, true);
                }
            }
        });
    }
}

#[tauri::command]
pub fn get_background_low_memory(state: tauri::State<'_, AppState>) -> PulseResult<bool> {
    let conn = state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))?;
    db::get_background_low_memory(&conn)
}

#[tauri::command]
pub fn set_background_low_memory(app: tauri::AppHandle, state: tauri::State<'_, AppState>, enabled: bool) -> PulseResult<bool> {
    {
        let conn = state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))?;
        db::set_background_low_memory(&conn, enabled)?;
    }
    // 关闭开关且当前正处于低内存状态时，立刻恢复正常模式
    if !enabled && LOW_ACTIVE.load(Ordering::SeqCst) {
        if let Some(win) = app.get_webview_window("main") {
            set_webview_low(&win, false);
        }
    }
    Ok(enabled)
}

/// 手动立即释放一次界面缓存与 JS 垃圾：先切 Low 让 WebView2 主动回收 1.5 秒，若窗口在前台再恢复 Normal。
#[tauri::command]
pub async fn release_ui_memory(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> PulseResult<bool> {
    let Some(win) = app.get_webview_window("main") else {
        return Err(PulseError::NotFound("主窗口不存在".into()));
    };
    set_webview_low(&win, true);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // 若当前窗口仍在前台且未处于后台低内存状态，恢复 Normal 保证界面流畅度
    let focused = WINDOW_FOCUSED.load(Ordering::SeqCst) && win.is_focused().unwrap_or(true);
    if focused {
        set_webview_low(&win, false);
    }
    Ok(background_low_enabled(&state))
}
