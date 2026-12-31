//! 无界面 CLI：`pulse.exe run --scenario <id> [...]` 供 CI 运行测试场景并输出报告。
use std::path::PathBuf;

use crate::runner;
use crate::state::AppState;

const USAGE: &str = "Pulse 无界面运行器

用法:
  pulse.exe run --scenario <场景ID> [--env <环境ID>] [--dataset <数据集ID>]
                 [--junit <报告.xml>] [--json <报告.json>] [--data-dir <数据目录>]

退出码: 0 全部通过 / 1 存在失败 / 2 执行出错";

struct CliArgs {
    scenario_id: String,
    env_id: Option<String>,
    dataset_id: Option<String>,
    junit: Option<String>,
    json: Option<String>,
    data_dir: Option<PathBuf>,
}

#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("dev.pulse.client");
            }
        }
        PathBuf::from(".").join("pulse-data")
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("dev.pulse.client");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".config").join("dev.pulse.client");
            }
        }
        PathBuf::from(".").join("pulse-data")
    }
}

fn next_arg(args: &[String], i: &mut usize, key: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i).cloned().ok_or_else(|| format!("参数 {key} 缺少值"))
}

fn parse_run_args(args: &[String]) -> Result<CliArgs, String> {
    let mut scenario_id: Option<String> = None;
    let mut env_id: Option<String> = None;
    let mut dataset_id: Option<String> = None;
    let mut junit: Option<String> = None;
    let mut json: Option<String> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        let key = args[i].as_str();
        match key {
            "--scenario" => scenario_id = Some(next_arg(args, &mut i, key)?),
            "--env" => env_id = Some(next_arg(args, &mut i, key)?),
            "--dataset" => dataset_id = Some(next_arg(args, &mut i, key)?),
            "--junit" => junit = Some(next_arg(args, &mut i, key)?),
            "--json" => json = Some(next_arg(args, &mut i, key)?),
            "--data-dir" => data_dir = Some(PathBuf::from(next_arg(args, &mut i, key)?)),
            other => return Err(format!("未知参数：{other}")),
        }
        i += 1;
    }
    let scenario_id = scenario_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "缺少必填参数 --scenario <场景ID>".to_string())?;
    Ok(CliArgs {
        scenario_id,
        env_id: env_id.map(|s| s.trim().to_string()),
        dataset_id: dataset_id.map(|s| s.trim().to_string()),
        junit: junit.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        json: json.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        data_dir: data_dir.filter(|p| !p.as_os_str().is_empty()),
    })
}

async fn run_async(args: CliArgs) -> i32 {
    let data_dir = args.data_dir.clone().unwrap_or_else(default_data_dir);
    let state = match AppState::with_data_dir(data_dir) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("初始化数据目录失败：{e}");
            return 2;
        }
    };
    let detail = match runner::run_scenario(
        &state,
        None,
        &args.scenario_id,
        args.env_id.as_deref(),
        args.dataset_id.as_deref(),
    )
    .await
    {
        Ok(d) => d,
        Err(e) => {
            eprintln!("运行场景失败：{e}");
            return 2;
        }
    };
    if let Ok(conn) = state.db.lock() {
        if let Some(path) = &args.junit {
            if let Err(e) = runner::export_run_junit(&conn, &detail.run.id, path) {
                eprintln!("写出 JUnit 报告失败：{e}");
                return 2;
            }
        }
        if let Some(path) = &args.json {
            if let Err(e) = runner::export_run_json(&conn, &detail.run.id, path) {
                eprintln!("写出 JSON 报告失败：{e}");
                return 2;
            }
        }
    } else {
        eprintln!("数据库锁异常");
        return 2;
    }
    let run = &detail.run;
    println!(
        "场景运行完成：共 {} 项，通过 {}，失败 {}，出错 {}，耗时 {:.0} ms",
        run.total, run.passed, run.failed, run.errors, run.duration_ms
    );
    if let Some(path) = &args.junit {
        println!("JUnit 报告：{path}");
    }
    if let Some(path) = &args.json {
        println!("JSON 报告：{path}");
    }
    if detail.items.iter().all(|i| i.ok) {
        0
    } else {
        1
    }
}

/// 若命令行是 `run ...` 子命令则执行无界面运行并返回退出码；否则返回 None（正常启动界面）。
pub fn maybe_run() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] != "run" {
        return None;
    }
    attach_console();
    let rest = &args[1..];
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Some(0);
    }
    let parsed = match parse_run_args(rest) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return Some(2);
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("创建运行时失败：{e}");
            return Some(2);
        }
    };
    Some(rt.block_on(run_async(parsed)))
}
