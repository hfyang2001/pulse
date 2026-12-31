//! 第 4 步：本地定时调度器。每 15 秒检查到期定时任务并顺序运行对应测试场景。
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::runner;
use crate::state::AppState;
use crate::testing;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRanPayload {
    pub id: String,
    pub status: String,
    pub run_id: Option<String>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 启动后台调度循环（应用运行期间生效）。启动后等待 5 秒再首次检查，避免与窗口初始化争抢数据库。
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        loop {
            run_due(&app).await;
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    });
}

/// 检查并顺序执行所有到期的定时任务；返回本轮执行的（任务 ID, 状态, 报告 ID）。
pub async fn run_due(app: &AppHandle) -> Vec<ScheduleRanPayload> {
    let now = now_ms();
    let due = {
        let state = app.state::<AppState>();
        let conn = match state.db.lock() {
            Ok(c) => c,
            Err(_) => return Vec::new(),
        };
        testing::due_schedules(&conn, now).unwrap_or_default()
    };
    let mut ran: Vec<ScheduleRanPayload> = Vec::new();
    for schedule in due {
        let (status, run_id) = {
            let state = app.state::<AppState>();
            match runner::run_scenario(
                &state,
                Some(app),
                &schedule.scenario_id,
                schedule.env_id.as_deref(),
                schedule.dataset_id.as_deref(),
            )
            .await
            {
                Ok(detail) => {
                    let status = if detail.run.errors > 0 {
                        "error"
                    } else if detail.run.failed > 0 || detail.run.passed < detail.run.total {
                        "failed"
                    } else {
                        "passed"
                    };
                    (status.to_string(), Some(detail.run.id.clone()))
                }
                Err(_) => ("error".to_string(), None),
            }
        };
        let finished = now_ms();
        let next_run = testing::compute_next_run(
            &schedule.trigger_type,
            schedule.interval_minutes,
            &schedule.daily_time,
            finished,
        );
        {
            let state = app.state::<AppState>();
            if let Ok(conn) = state.db.lock() {
                let _ = testing::record_schedule_run(&conn, &schedule.id, run_id.as_deref(), &status, finished, next_run);
            };
        }
        let payload = ScheduleRanPayload { id: schedule.id.clone(), status, run_id };
        let _ = app.emit("pulse://schedule-ran", payload.clone());
        ran.push(payload);
    }
    ran
}
