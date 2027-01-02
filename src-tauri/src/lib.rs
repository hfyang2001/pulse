mod auth;
mod backup;
mod cases;
mod changelog;
mod cli;
mod codegen;
mod commands;
mod commands_c;
mod commands_d;
mod commands_e;
mod commands_f;
mod cookies;
mod db;
mod docs_c;
mod error;
mod favorites;
mod folder_cfg;
mod http;
mod importexport;
mod js_engine;
mod json_engine;
mod mem_opt;
mod mock;
mod models;
mod netclient;
mod package;
mod realtime;
mod runner;
mod scheduler;
mod schema_check;
mod script;
mod secret;
mod selftest;
mod search;
mod state;
mod testing;
mod timing;
mod vars;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 无界面运行器：`pulse.exe run --scenario <id> ...`（CI 使用），不启动窗口。
    if let Some(code) = cli::maybe_run() {
        std::process::exit(code);
    }
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // 本地 UI 验收辅助：debug 构建下设置 PULSE_CDP_PORT=9223 可开启 WebView2 远程调试端口。
    #[cfg(debug_assertions)]
    if let Ok(port) = std::env::var("PULSE_CDP_PORT") {
        let p = port.trim();
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            for win in &mut context.config_mut().app.windows {
                win.additional_browser_args = Some(format!("--remote-debugging-port={p} --remote-allow-origins=*"));
            }
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::new(app.handle())?;
            app.manage(state);
            scheduler::spawn(app.handle().clone());
            Ok(())
        })
        .on_window_event(|win, event| match event {
            tauri::WindowEvent::Focused(focused) => mem_opt::on_window_focus(win.app_handle(), *focused),
            tauri::WindowEvent::Resized(_) => mem_opt::on_window_resized(win.app_handle()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_projects,
            commands::create_project,
            commands::delete_project,
            commands::update_project,
            commands::list_tree,
            commands::save_folder,
            commands::delete_folder,
            commands::reorder_nodes,
            commands::move_interface,
            commands::duplicate_interface,
            commands::list_interfaces,
            commands::save_interface,
            commands::delete_interface,
            commands::search_interfaces,
            changelog::list_interface_changes,
            commands::list_environments,
            commands::save_environment,
            commands::delete_environment,
            commands::get_env_stack,
            commands::save_env_stack,
            commands::preview_env_stack,
            commands::resolve_request_url,
            selftest::list_selftest_reports,
            selftest::save_selftest_report,
            selftest::delete_selftest_report,
            selftest::list_selftest_items,
            selftest::save_selftest_item,
            selftest::delete_selftest_item,
            selftest::save_selftest_image,
            selftest::get_selftest_image,
            selftest::export_selftest_html,
            selftest::export_selftest_csv,
            selftest::import_selftest_from_run,
            selftest::import_selftest_report,
            selftest::read_selftest_git_info,
            commands::send_request,
            commands::cancel_request,
            commands::clear_oauth_tokens,
            commands::get_settings,
            commands::save_settings,
            mem_opt::get_background_low_memory,
            mem_opt::set_background_low_memory,
            mem_opt::release_ui_memory,
            commands::build_curl,
            commands::build_code,
            commands::list_cookies,
            commands::save_cookie,
            commands::delete_cookie,
            commands::clear_cookies,
            commands::json_root,
            commands::json_children,
            commands::format_json,
            commands::read_blob,
            commands::save_response_body,
            commands::blob_base64,
            commands::search_json_doc,
            commands::list_history,
            commands::delete_history_item,
            commands::clear_history,
            commands::run_collection,
            commands::export_pulse,
            commands::import_pulse,
            commands_c::list_variables,
            commands_c::save_variable,
            commands_c::delete_variable,
            commands_c::list_project_common,
            commands_c::save_project_common,
            commands_c::list_data_models,
            commands_c::save_data_model,
            commands_c::delete_data_model,
            commands_c::list_model_references,
            commands_c::list_common_responses,
            commands_c::save_common_response,
            commands_c::delete_common_response,
            commands_c::list_common_response_refs,
            commands_c::list_response_examples,
            commands_c::save_response_example,
            commands_c::delete_response_example,
            commands_c::get_ext_settings,
            commands_c::save_ext_settings,
            commands_c::backup_database,
            commands_c::get_data_info,
            commands_c::parse_curl,
            commands_c::import_data,
            commands_c::export_data,
            commands_c::validate_json_schema,
            commands_d::get_interface_scripts,
            commands_d::save_interface_scripts,
            commands_d::get_node_status,
            commands_d::set_node_executable_path,
            commands_d::list_cases,
            commands_d::save_case,
            commands_d::sync_case_from_interface,
            commands_d::delete_case,
            commands_d::run_case,
            commands_d::run_test_plan,
            commands_d::list_runs,
            commands_d::get_run,
            commands_d::delete_run,
            commands_d::export_run_json,
            commands_d::list_mock_rules,
            commands_d::save_mock_rule,
            commands_d::delete_mock_rule,
            commands_d::start_mock_server,
            commands_d::stop_mock_server,
            commands_d::get_mock_status,
            commands_d::list_mock_logs,
            commands_d::preview_mock_rule,
            commands_e::list_project_cases,
            commands_e::export_run_junit,
            commands_e::list_scenarios,
            commands_e::save_scenario,
            commands_e::delete_scenario,
            commands_e::run_scenario,
            commands_e::list_datasets,
            commands_e::save_dataset,
            commands_e::delete_dataset,
            commands_e::list_schedules,
            commands_e::save_schedule,
            commands_e::delete_schedule,
            commands_e::list_common_scripts,
            commands_e::save_common_script,
            commands_e::delete_common_script,
            commands_f::list_history_page,
            commands_f::clear_history_filtered,
            commands_f::list_favorites,
            commands_f::save_favorite,
            commands_f::delete_favorite,
            commands_f::get_folder_config,
            commands_f::save_folder_config,
            commands_f::open_popout_window,
            commands_f::list_backups,
            commands_f::restore_database,
            commands_f::relaunch_app,
            commands_f::export_full_backup,
            commands_f::import_full_backup,
            realtime::start_realtime,
            realtime::stop_realtime,
            realtime::send_realtime_message,
        ])
        .run(context)
        .expect("error while running Pulse");
}
