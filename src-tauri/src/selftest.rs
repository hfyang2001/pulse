//! 自测报告模块：报告 / 场景条目（分类、优先级、场景步骤）CRUD、截图磁盘存取与单文件 HTML 报告导出。
use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};

fn default_step_status() -> String {
    "pending".into()
}
fn default_priority() -> String {
    "P1".into()
}
fn default_true_status() -> String {
    "draft".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SelfTestReportMeta {
    pub branch: String,
    pub commit_sha: String,
    /// 本次改动说明（写给评审的一句话）
    pub scope_note: String,
    /// 遗留问题 / 风险与规避说明（评审必看）
    pub risk_note: String,
    /// 提测结论覆盖："" 自动判定 | pass 可提测 | risk 有条件提测 | block 不建议提测
    pub verdict: String,
    /// 本次变更/涉及接口 ID 列表（用于计算自测覆盖度）
    pub scope_interface_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SelfTestReport {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version: String,
    pub env_label: String,
    pub author: String,
    /// draft | active | done
    pub status: String,
    pub summary_note: String,
    #[serde(default)]
    pub meta: SelfTestReportMeta,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SelfTestStep {
    pub id: String,
    /// 步骤操作 / 执行动作描述（手工或接口调用均可）
    pub action: String,
    pub expected: String,
    /// 实际执行结果文本（执行后自动写入简明实测结论；手工步骤为用户填写）
    pub actual: String,
    /// pending | pass | fail | skip | block
    pub status: String,
    pub note: String,
    /// 可选关联的接口 ID（为空表示纯手测步骤）
    pub interface_id: String,
    /// 关联的测试用例 ID（非空时执行该用例并跑断言/脚本，判定更可靠）
    pub case_id: String,
    /// 执行证据来源："" 手工填写 | "case" 用例实测 | "interface" 接口直跑
    pub exec_source: String,
    /// 最近一次自动执行时间（Unix ms，0 = 未自动执行过）
    pub last_run_at: i64,
    pub http_status: i64,
    pub duration_ms: f64,
    pub assert_total: i64,
    pub assert_pass: i64,
    pub assert_fail_msg: String,
    pub final_url: String,
    pub env_snapshot: String,
    /// 完整结构化执行证据（请求行、断言逐条结果、响应片段等），导出与详情折叠展示
    pub evidence: String,
    /// 截图文件名列表（存放于 data_dir/selftest-images/）
    pub images: Vec<String>,
}

impl Default for SelfTestStep {
    fn default() -> Self {
        Self {
            id: String::new(),
            action: String::new(),
            expected: String::new(),
            actual: String::new(),
            status: default_step_status(),
            note: String::new(),
            interface_id: String::new(),
            case_id: String::new(),
            exec_source: String::new(),
            last_run_at: 0,
            http_status: 0,
            duration_ms: 0.0,
            assert_total: 0,
            assert_pass: 0,
            assert_fail_msg: String::new(),
            final_url: String::new(),
            env_snapshot: String::new(),
            evidence: String::new(),
            images: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SelfTestItem {
    pub id: String,
    pub report_id: String,
    pub project_id: String,
    pub category: String,
    pub title: String,
    /// P0 | P1 | P2 | P3
    pub priority: String,
    /// pending | pass | partial | fail | block
    pub status: String,
    pub precondition: String,
    pub note: String,
    pub steps: Vec<SelfTestStep>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for SelfTestItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            report_id: String::new(),
            project_id: String::new(),
            category: String::new(),
            title: String::new(),
            priority: default_priority(),
            status: default_step_status(),
            precondition: String::new(),
            note: String::new(),
            steps: Vec::new(),
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn norm_status(s: &str, allowed: &[&str], default: &str) -> String {
    let t = s.trim().to_ascii_lowercase();
    if allowed.contains(&t.as_str()) {
        t
    } else {
        default.to_string()
    }
}

fn norm_priority(s: &str) -> String {
    let t = s.trim().to_ascii_uppercase();
    if matches!(t.as_str(), "P0" | "P1" | "P2" | "P3") {
        t
    } else {
        "P1".into()
    }
}

/// 仅允许纯文件名（防路径穿越）。
fn safe_file_name(name: &str) -> Option<String> {
    let t = name.trim();
    if t.is_empty() || t.len() > 100 || t.contains("..") || t.contains('/') || t.contains('\\') {
        return None;
    }
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
        return None;
    }
    Some(t.to_string())
}

fn image_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("selftest-images")
}

pub fn save_image_to(dir: &Path, data_base64: &str, ext: &str) -> PulseResult<String> {
    let raw = match data_base64.find(";base64,") {
        Some(i) => &data_base64[i + 8..],
        None => data_base64.trim(),
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|e| PulseError::BadInput(format!("图片 base64 解码失败：{e}")))?;
    if bytes.is_empty() {
        return Err(PulseError::BadInput("图片内容为空".into()));
    }
    if bytes.len() > 12 * 1024 * 1024 {
        return Err(PulseError::BadInput("单张图片不能超过 12 MB".into()));
    }
    let ext_clean = match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "gif" => "gif",
        "webp" => "webp",
        "bmp" => "bmp",
        _ => "png",
    };
    fs::create_dir_all(dir)?;
    let name = format!("{}.{}", Uuid::new_v4(), ext_clean);
    fs::write(dir.join(&name), &bytes)?;
    Ok(name)
}

fn mime_for_ext(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "image/png",
    }
}

pub fn read_image_data_url(dir: &Path, file_name: &str) -> PulseResult<String> {
    let safe = safe_file_name(file_name).ok_or_else(|| PulseError::BadInput("非法的图片文件名".into()))?;
    let path = dir.join(&safe);
    let bytes = fs::read(&path).map_err(|e| PulseError::NotFound(format!("截图读取失败（{safe}）：{e}")))?;
    Ok(format!("data:{};base64,{}", mime_for_ext(&safe), base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn remove_images_files(dir: &Path, names: &[String]) {
    for n in names {
        if let Some(safe) = safe_file_name(n) {
            let _ = fs::remove_file(dir.join(safe));
        }
    }
}

// ===================== Reports CRUD =====================

const REPORT_COLS: &str = "id, project_id, name, version, env_label, author, status, summary_note, created_at, updated_at, meta_json";

fn row_to_report(row: &Row<'_>) -> rusqlite::Result<SelfTestReport> {
    let meta_raw: String = row.get(10)?;
    Ok(SelfTestReport {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        version: row.get(3)?,
        env_label: row.get(4)?,
        author: row.get(5)?,
        status: row.get(6)?,
        summary_note: row.get(7)?,
        meta: serde_json::from_str(&meta_raw).unwrap_or_default(),
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

pub fn list_reports(conn: &Connection, project_id: &str) -> PulseResult<Vec<SelfTestReport>> {
    let sql = format!("SELECT {REPORT_COLS} FROM selftest_reports WHERE project_id = ?1 ORDER BY updated_at DESC, created_at DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_report)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_report(conn: &Connection, id: &str) -> PulseResult<SelfTestReport> {
    let sql = format!("SELECT {REPORT_COLS} FROM selftest_reports WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_report)
        .map_err(|_| PulseError::NotFound(format!("自测报告不存在：{id}")))
}

pub fn save_report(conn: &Connection, mut r: SelfTestReport, now: i64) -> PulseResult<SelfTestReport> {
    r.name = r.name.trim().to_string();
    if r.name.is_empty() {
        return Err(PulseError::BadInput("报告名称不能为空".into()));
    }
    if r.name.chars().count() > 120 {
        return Err(PulseError::BadInput("报告名称不能超过 120 个字符".into()));
    }
    db::get_project(conn, r.project_id.trim())?;
    r.project_id = r.project_id.trim().to_string();
    if r.id.trim().is_empty() {
        r.id = Uuid::new_v4().to_string();
    } else {
        r.id = r.id.trim().to_string();
    }
    let existing: Option<i64> = conn
        .query_row("SELECT created_at FROM selftest_reports WHERE id = ?1", params![r.id], |row| row.get(0))
        .optional()?;
    if let Some(ct) = existing {
        r.created_at = ct;
    } else {
        r.created_at = now;
    }
    r.updated_at = now;
    r.version = r.version.trim().to_string();
    r.env_label = r.env_label.trim().to_string();
    r.author = r.author.trim().to_string();
    r.summary_note = r.summary_note.trim().to_string();
    r.meta.branch = r.meta.branch.trim().to_string();
    r.meta.commit_sha = r.meta.commit_sha.trim().to_string();
    r.meta.scope_note = r.meta.scope_note.trim().to_string();
    r.meta.risk_note = r.meta.risk_note.trim().to_string();
    r.meta.verdict = match r.meta.verdict.trim() {
        "pass" | "risk" | "block" => r.meta.verdict.trim().to_string(),
        _ => String::new(),
    };
    r.meta.scope_interface_ids.retain(|id| !id.trim().is_empty());
    let meta_json = serde_json::to_string(&r.meta).map_err(|e| PulseError::Json(e.to_string()))?;
    r.status = match r.status.trim() {
        "active" | "done" => r.status.trim().to_string(),
        _ => default_true_status(),
    };
    conn.execute(
        "INSERT INTO selftest_reports (id, project_id, name, version, env_label, author, status, summary_note, created_at, updated_at, meta_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, version = excluded.version, env_label = excluded.env_label,
           author = excluded.author, status = excluded.status, summary_note = excluded.summary_note,
           updated_at = excluded.updated_at, meta_json = excluded.meta_json",
        params![r.id, r.project_id, r.name, r.version, r.env_label, r.author, r.status, r.summary_note, r.created_at, r.updated_at, meta_json],
    )?;
    Ok(r)
}

pub fn delete_report(conn: &Connection, dir: &Path, id: &str) -> PulseResult<()> {
    let items = list_items_by_report_unchecked(conn, id)?;
    for it in &items {
        let imgs: Vec<String> = it.steps.iter().flat_map(|s| s.images.clone()).collect();
        remove_images_files(dir, &imgs);
    }
    conn.execute("DELETE FROM selftest_reports WHERE id = ?1", params![id])?;
    Ok(())
}

// ===================== Items CRUD =====================

const ITEM_COLS: &str = "id, report_id, project_id, category, title, priority, status, precondition, note, steps, sort_order, created_at, updated_at";

fn row_to_item(row: &Row<'_>) -> rusqlite::Result<SelfTestItem> {
    let steps_raw: String = row.get(9)?;
    Ok(SelfTestItem {
        id: row.get(0)?,
        report_id: row.get(1)?,
        project_id: row.get(2)?,
        category: row.get(3)?,
        title: row.get(4)?,
        priority: row.get(5)?,
        status: row.get(6)?,
        precondition: row.get(7)?,
        note: row.get(8)?,
        steps: serde_json::from_str(&steps_raw).unwrap_or_default(),
        sort_order: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
    })
}

fn list_items_by_report_unchecked(conn: &Connection, report_id: &str) -> PulseResult<Vec<SelfTestItem>> {
    let sql = format!("SELECT {ITEM_COLS} FROM selftest_items WHERE report_id = ?1 ORDER BY sort_order ASC, created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![report_id], row_to_item)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_items(conn: &Connection, report_id: &str) -> PulseResult<Vec<SelfTestItem>> {
    let sql = format!(
        "SELECT {ITEM_COLS} FROM selftest_items WHERE report_id = ?1 ORDER BY category COLLATE NOCASE ASC, sort_order ASC, created_at ASC, id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![report_id], row_to_item)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_item(conn: &Connection, id: &str) -> PulseResult<SelfTestItem> {
    let sql = format!("SELECT {ITEM_COLS} FROM selftest_items WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_item)
        .map_err(|_| PulseError::NotFound(format!("自测场景不存在：{id}")))
}

pub fn save_item(conn: &Connection, mut it: SelfTestItem, now: i64) -> PulseResult<SelfTestItem> {
    it.title = it.title.trim().to_string();
    if it.title.is_empty() {
        return Err(PulseError::BadInput("场景名称不能为空".into()));
    }
    if it.title.chars().count() > 160 {
        return Err(PulseError::BadInput("场景名称不能超过 160 个字符".into()));
    }
    let report = get_report(conn, it.report_id.trim())?;
    it.report_id = report.id;
    it.project_id = report.project_id;
    if it.id.trim().is_empty() {
        it.id = Uuid::new_v4().to_string();
    } else {
        it.id = it.id.trim().to_string();
    }
    let existing: Option<i64> = conn
        .query_row("SELECT created_at FROM selftest_items WHERE id = ?1", params![it.id], |row| row.get(0))
        .optional()?;
    it.created_at = existing.unwrap_or(now);
    it.updated_at = now;
    it.category = it.category.trim().to_string();
    if it.category.is_empty() {
        it.category = "未分类".into();
    }
    it.priority = norm_priority(&it.priority);
    it.status = norm_status(&it.status, &["pending", "pass", "partial", "fail", "block"], "pending");
    it.precondition = it.precondition.trim().to_string();
    it.note = it.note.trim().to_string();
    if it.sort_order <= 0 {
        let max_s: i64 = conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM selftest_items WHERE report_id = ?1 AND id <> ?2",
            params![it.report_id, it.id],
            |r| r.get(0),
        )?;
        it.sort_order = max_s + 1;
    }
    for s in it.steps.iter_mut() {
        if s.id.trim().is_empty() {
            s.id = Uuid::new_v4().to_string();
        }
        s.status = norm_status(&s.status, &["pending", "pass", "fail", "skip", "block"], "pending");
        s.images.retain(|n| safe_file_name(n).is_some());
        s.interface_id = s.interface_id.trim().to_string();
        s.case_id = s.case_id.trim().to_string();
        s.exec_source = match s.exec_source.trim() {
            "case" => "case".into(),
            "interface" => "interface".into(),
            _ => String::new(),
        };
    }
    let steps_json = serde_json::to_string(&it.steps).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO selftest_items (id, report_id, project_id, category, title, priority, status, precondition, note, steps, sort_order, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(id) DO UPDATE SET
           report_id = excluded.report_id, project_id = excluded.project_id, category = excluded.category,
           title = excluded.title, priority = excluded.priority, status = excluded.status,
           precondition = excluded.precondition, note = excluded.note, steps = excluded.steps,
           sort_order = excluded.sort_order, updated_at = excluded.updated_at",
        params![
            it.id, it.report_id, it.project_id, it.category, it.title, it.priority, it.status,
            it.precondition, it.note, steps_json, it.sort_order, it.created_at, it.updated_at
        ],
    )?;
    Ok(it)
}

pub fn delete_item(conn: &Connection, dir: &Path, id: &str) -> PulseResult<()> {
    if let Ok(it) = get_item(conn, id) {
        let imgs: Vec<String> = it.steps.iter().flat_map(|s| s.images.clone()).collect();
        remove_images_files(dir, &imgs);
    }
    conn.execute("DELETE FROM selftest_items WHERE id = ?1", params![id])?;
    Ok(())
}

// ===================== HTML 单文件报告导出 =====================

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
        .replace('\n', "<br>")
}

fn esc_pre(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn fmt_ts(ms: i64) -> String {
    if ms <= 0 {
        return "未实测".into();
    }
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

pub fn compute_verdict(report: &SelfTestReport, items: &[SelfTestItem]) -> (&'static str, &'static str) {
    match report.meta.verdict.as_str() {
        "pass" => ("pass", "可提测（自测通过）"),
        "risk" => ("risk", "有条件提测（风险待评审确认）"),
        "block" => ("block", "不建议提测（阻塞/不通过）"),
        _ => {
            let total = items.len();
            let fail_n = items.iter().filter(|i| i.status == "fail" || i.status == "block").count();
            let pend_n = items.iter().filter(|i| i.status == "pending" || i.status == "partial").count();
            if fail_n > 0 {
                ("block", "不建议提测（存在失败或阻塞场景）")
            } else if total == 0 {
                ("risk", "暂无自测场景（需补充后提测）")
            } else if pend_n > 0 {
                ("risk", "有条件提测（存在部分通过或未执行场景）")
            } else {
                ("pass", "自测全部通过，可提测")
            }
        }
    }
}

fn item_status_label(st: &str) -> &'static str {
    match st {
        "pass" => "通过",
        "partial" => "部分通过",
        "fail" => "不通过",
        "block" => "阻塞",
        _ => "未执行",
    }
}

fn step_status_label(st: &str) -> &'static str {
    match st {
        "pass" => "通过",
        "fail" => "失败",
        "skip" => "跳过",
        "block" => "阻塞",
        _ => "未执行",
    }
}

#[cfg(test)]
pub fn build_selftest_html(report: &SelfTestReport, items: &[SelfTestItem], dir: &Path) -> String {
    build_selftest_html_with_scope(
        report,
        items,
        dir,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
    )
}

/// iface_labels: 接口 ID → 展示名（如 "POST /order/create 订单创建"）；case_iface_map: 用例 ID → 接口 ID。
pub fn build_selftest_html_with_scope(
    report: &SelfTestReport,
    items: &[SelfTestItem],
    dir: &Path,
    iface_labels: &std::collections::HashMap<String, String>,
    case_iface_map: &std::collections::HashMap<String, String>,
) -> String {
    let total = items.len();
    let pass_n = items.iter().filter(|i| i.status == "pass").count();
    let partial_n = items.iter().filter(|i| i.status == "partial").count();
    let fail_n = items.iter().filter(|i| i.status == "fail").count();
    let block_n = items.iter().filter(|i| i.status == "block").count();
    let pending_n = total - pass_n - partial_n - fail_n - block_n;
    let rate = if total > 0 { format!("{:.1}%", pass_n as f64 * 100.0 / total as f64) } else { "—".into() };

    let has_exec = |it: &SelfTestItem| it.steps.iter().any(|s| s.exec_source == "case" || s.exec_source == "interface");
    let auto_pass_n = items.iter().filter(|i| i.status == "pass" && has_exec(i)).count();
    let manual_pass_n = pass_n - auto_pass_n;
    let p0_items: Vec<&SelfTestItem> = items.iter().filter(|i| i.priority == "P0").collect();
    let p0_pass_n = p0_items.iter().filter(|i| i.status == "pass").count();
    let p0_text = if p0_items.is_empty() { "无 P0 场景".into() } else { format!("{} / {}", p0_pass_n, p0_items.len()) };
    let last_run = items.iter().flat_map(|i| i.steps.iter().map(|s| s.last_run_at)).max().unwrap_or(0);

    let (v_level, v_label) = compute_verdict(report, items);
    let v_class = match v_level {
        "pass" => "v-pass",
        "risk" => "v-risk",
        _ => "v-block",
    };
    let v_src = if report.meta.verdict.is_empty() { "系统按执行结果判定" } else { "负责人指定结论" };

    let report_status = match report.status.as_str() {
        "active" => "进行中",
        "done" => "已完成",
        _ => "草稿",
    };

    // 风险与未通过项清单（评审第一眼看到）
    let mut risk_items: Vec<&SelfTestItem> = items.iter().filter(|i| i.status != "pass").collect();
    let pri_rank = |p: &str| match p {
        "P0" => 0,
        "P1" => 1,
        "P2" => 2,
        _ => 3,
    };
    let st_rank = |s: &str| match s {
        "block" => 0,
        "fail" => 1,
        "partial" => 2,
        _ => 3,
    };
    risk_items.sort_by_key(|i| (pri_rank(&i.priority), st_rank(&i.status)));
    let mut risk_rows = String::new();
    for it in &risk_items {
        risk_rows.push_str(&format!(
            "<tr><td class=\"c\"><span class=\"pri pri-{}\">{}</span></td><td><b>{}</b></td><td>{}</td><td class=\"c\"><span class=\"st st-{}\">{}</span></td><td>{}</td></tr>",
            it.priority, it.priority, esc(&it.title), esc(&it.category), it.status, item_status_label(&it.status), esc(&it.note)
        ));
    }
    let risk_section = format!(
        "<div class=\"risk-box {}\"><div class=\"rb-title\">评审关注：风险与未通过项</div>{}</div>",
        if !risk_items.is_empty() || !report.meta.risk_note.is_empty() { "has-risk" } else { "no-risk" },
        format!(
            "{}",
            if risk_items.is_empty() {
                "<p class=\"ok-line\">✔ 当前所有场景均为通过状态，无失败 / 阻塞 / 部分通过 / 未执行场景。</p>".into()
            } else {
                format!("<table class=\"sum risk-tb\"><thead><tr><th>优先级</th><th>场景名称</th><th>分类</th><th>状态</th><th>备注 / 原因与处理说明</th></tr></thead><tbody>{risk_rows}</tbody></table>")
            }
        ) + &if report.meta.risk_note.is_empty() {
            if risk_items.is_empty() { String::new() } else { "<p class=\"warn-note\"><b>提示：</b>存在未通过场景，建议开发者在报告顶部「遗留风险与规避」中说明原因与影响面。</p>".into() }
        } else {
            format!("<div class=\"risk-note\"><b>遗留风险与规避说明：</b>{}</div>", esc(&report.meta.risk_note))
        }
    );

    // 变更接口覆盖表
    let mut scope_html = String::new();
    let scope_ids = &report.meta.scope_interface_ids;
    if !scope_ids.is_empty() {
        let mut cov_rows = String::new();
        let mut covered_n = 0usize;
        for id in scope_ids {
            let label = iface_labels.get(id).cloned().unwrap_or_else(|| format!("接口 {}", id));
            let matched: Vec<&SelfTestItem> = items
                .iter()
                .filter(|it| {
                    it.steps.iter().any(|s| {
                        (!s.interface_id.is_empty() && s.interface_id == *id)
                            || (!s.case_id.is_empty() && case_iface_map.get(&s.case_id).map(String::as_str) == Some(id.as_str()))
                    })
                })
                .collect();
            let covered = !matched.is_empty();
            if covered {
                covered_n += 1;
            }
            let (cst, ctext) = if !covered {
                ("fail", "未覆盖")
            } else if matched.iter().any(|m| m.status == "fail" || m.status == "block") {
                ("fail", "存在未通过")
            } else if matched.iter().all(|m| m.status == "pass") {
                ("pass", "已覆盖 · 通过")
            } else {
                ("partial", "已覆盖 · 未全通过")
            };
            let it_names = if matched.is_empty() {
                "（报告中暂无对应场景/用例）".to_string()
            } else {
                matched.iter().take(3).map(|m| esc(&m.title)).collect::<Vec<_>>().join("、")
                    + &if matched.len() > 3 { format!(" 等 {} 个场景", matched.len()) } else { String::new() }
            };
            cov_rows.push_str(&format!(
                "<tr class=\"{row_cls}\"><td>{}</td><td class=\"c\"><span class=\"st st-{cst}\">{ctext}</span></td><td>{it_names}</td></tr>",
                esc(&label),
                row_cls = if covered { "" } else { "uncov" }
            ));
        }
        scope_html = format!(
            "<div class=\"scope-box\"><div class=\"sb-title\">本次变更涉及接口覆盖情况：已覆盖 {covered_n} / {}（未覆盖 {}）</div>\
             <table class=\"sum\"><thead><tr><th style=\"width:34%\">涉及接口</th><th style=\"width:16%\">覆盖/实测状态</th><th>对应自测场景</th></tr></thead><tbody>{cov_rows}</tbody></table></div>",
            scope_ids.len(),
            scope_ids.len() - covered_n
        );
    }

    // 分类汇总与分组（保持 items 中的分类出现顺序）
    let mut categories: Vec<String> = Vec::new();
    for it in items {
        if !categories.contains(&it.category) {
            categories.push(it.category.clone());
        }
    }

    let mut cat_rows = String::new();
    for c in &categories {
        let sub: Vec<&SelfTestItem> = items.iter().filter(|i| &i.category == c).collect();
        let cp = sub.iter().filter(|i| i.status == "pass").count();
        let cf = sub.iter().filter(|i| i.status == "fail").count();
        let cb = sub.iter().filter(|i| i.status == "block").count();
        let cr = if sub.is_empty() { "—".into() } else { format!("{:.0}%", cp as f64 * 100.0 / sub.len() as f64) };
        cat_rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(c),
            sub.len(),
            cp,
            cf,
            cb,
            cr
        ));
    }

    let mut sections = String::new();
    for c in &categories {
        sections.push_str(&format!("<h2 class=\"cat-title\">分类：{}</h2>", esc(c)));
        for (idx, it) in items.iter().filter(|i| &i.category == c).enumerate() {
            let st = it.status.as_str();
            let item_ev = if it.steps.iter().any(|s| s.exec_source == "case") {
                "<span class=\"ev ev-case\">用例实测</span>"
            } else if it.steps.iter().any(|s| s.exec_source == "interface") {
                "<span class=\"ev ev-iface\">接口直跑</span>"
            } else if st == "pass" {
                "<span class=\"ev ev-manual\">手工确认</span>"
            } else {
                "<span class=\"ev ev-none\">未实测</span>"
            };
            let mut steps_html = String::new();
            for (si, s) in it.steps.iter().enumerate() {
                let mut imgs_html = String::new();
                for img_name in &s.images {
                    match read_image_data_url(dir, img_name) {
                        Ok(data_url) => imgs_html.push_str(&format!(
                            "<div class=\"img-wrap\"><img src=\"{}\" alt=\"验证截图 {}\"></div>",
                            data_url,
                            si + 1
                        )),
                        Err(_) => imgs_html.push_str("<div class=\"img-missing\">（截图文件缺失）</div>"),
                    }
                }
                let api_badge = if !s.case_id.trim().is_empty() {
                    "<span class=\"tag tag-api\">绑定用例</span>"
                } else if !s.interface_id.trim().is_empty() {
                    "<span class=\"tag tag-api\">接口步骤</span>"
                } else {
                    "<span class=\"tag tag-manual\">手工步骤</span>"
                };
                let ev_html = if s.exec_source == "case" || s.exec_source == "interface" {
                    let mut chips = format!(
                        "<div class=\"ev-chips\"><span class=\"ec\">HTTP {}</span><span class=\"ec\">{} ms</span>",
                        s.http_status,
                        s.duration_ms.round()
                    );
                    if s.assert_total > 0 {
                        let cls = if s.assert_pass == s.assert_total { "ec ok" } else { "ec bad" };
                        chips.push_str(&format!("<span class=\"{cls}\">断言 {}/{}</span>", s.assert_pass, s.assert_total));
                    } else {
                        chips.push_str("<span class=\"ec\">未配断言</span>");
                    }
                    chips.push_str("</div>");
                    let meta_t = format!(
                        "<div class=\"ev-time\">{} · 执行环境：{} · {}</div>",
                        if s.exec_source == "case" { "用例实测" } else { "接口直跑（仅校验状态码）" },
                        esc(&s.env_snapshot),
                        fmt_ts(s.last_run_at)
                    );
                    let det = if s.evidence.is_empty() {
                        String::new()
                    } else {
                        format!("<details class=\"ev-det\"><summary>查看实测证据与断言明细</summary><pre>{}</pre></details>", esc_pre(&s.evidence))
                    };
                    format!("{chips}{meta_t}{det}")
                } else if st == "pass" {
                    "<div class=\"manual-tag\">手工填写结果（无接口执行证据）</div>".to_string()
                } else {
                    String::new()
                };
                steps_html.push_str(&format!(
                    "<tr><td class=\"c-idx\">{}</td><td class=\"c-act\">{}<div>{}</div></td><td class=\"c-exp\">{}</td><td class=\"c-res\">{}{}{}</td><td class=\"c-st\"><span class=\"st st-{}\">{}</span></td><td class=\"c-note\">{}</td></tr>",
                    si + 1,
                    esc(&s.action),
                    api_badge,
                    esc(&s.expected),
                    esc(&s.actual),
                    ev_html,
                    imgs_html,
                    s.status,
                    step_status_label(&s.status),
                    esc(&s.note)
                ));
            }
            if it.steps.is_empty() {
                steps_html.push_str("<tr><td colspan=\"6\" class=\"empty-cell\">（未填写步骤）</td></tr>");
            }
            sections.push_str(&format!(
                "<div class=\"card st-{st_c}\"><div class=\"card-head\"><div class=\"card-title\"><span class=\"idx\">{idx_no}</span><span class=\"pri pri-{p}\">{p}</span><span class=\"ttl\">{title}</span></div><div>{item_ev} <span class=\"badge st-{st_c}\">{st_label}</span></div></div>\
                 {pre}\
                 <table class=\"steps\"><thead><tr><th style=\"width:40px\">序号</th><th style=\"width:22%\">操作步骤</th><th style=\"width:20%\">预期结果</th><th style=\"width:30%\">实际结果与实测证据</th><th style=\"width:72px\">状态</th><th>备注</th></tr></thead><tbody>{steps}</tbody></table>\
                 {note}\
                 </div>",
                st_c = st,
                idx_no = idx + 1,
                p = it.priority,
                title = esc(&it.title),
                st_label = item_status_label(st),
                pre = if it.precondition.is_empty() { String::new() } else { format!("<div class=\"meta-line\"><b>前置条件：</b>{}</div>", esc(&it.precondition)) },
                steps = steps_html,
                note = if it.note.is_empty() { String::new() } else { format!("<div class=\"meta-line\"><b>场景备注 / 风险说明：</b>{}</div>", esc(&it.note)) },
            ));
        }
    }

    let scope_note_show = if !report.meta.scope_note.is_empty() { &report.meta.scope_note } else { &report.summary_note };
    let git_meta = format!(
        "{}{}",
        if report.meta.branch.is_empty() { String::new() } else { format!("<span><b>Git 分支：</b><code>{}</code></span>", esc(&report.meta.branch)) },
        if report.meta.commit_sha.is_empty() { String::new() } else { format!("<span><b>Commit：</b><code>{}</code></span>", esc(&report.meta.commit_sha)) }
    );

    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN"><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{title} - 自测报告</title>
<style>
* {{ box-sizing: border-box; }}
body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Microsoft YaHei", sans-serif; color: #1f2937; background: #f5f7fa; margin: 0; padding: 28px 32px; line-height: 1.55; }}
.container {{ max-width: 1180px; margin: 0 auto; }}
header.rp {{ background: #fff; border: 1px solid #e5e7eb; border-radius: 10px; padding: 22px 26px; margin-bottom: 16px; }}
h1 {{ margin: 0 0 12px; font-size: 24px; }}
.meta {{ color: #4b5563; font-size: 13.5px; display: flex; flex-wrap: wrap; gap: 8px 22px; }}
code {{ font-family: ui-monospace, SFMono-Regular, Consolas, monospace; background: #f3f4f6; padding: 1px 5px; border-radius: 3px; font-size: 12.5px; }}
.v-banner {{ border-radius: 10px; padding: 14px 20px; margin-bottom: 16px; border: 1px solid; }}
.v-banner .v-head {{ font-size: 17px; font-weight: 700; display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; }}
.v-banner .v-sub {{ font-size: 12px; opacity: .8; font-weight: 400; }}
.v-banner p {{ margin: 8px 0 0; font-size: 13.5px; }}
.v-pass {{ background: #ecfdf5; border-color: #6ee7b7; color: #065f46; }}
.v-risk {{ background: #fffbeb; border-color: #fcd34d; color: #92400e; }}
.v-block {{ background: #fef2f2; border-color: #fca5a5; color: #991b1b; }}
.kpis {{ display: grid; grid-template-columns: repeat(6, 1fr); gap: 12px; margin-bottom: 16px; }}
.kpi {{ background: #fff; border: 1px solid #e5e7eb; border-radius: 8px; padding: 12px 14px; }}
.kpi .n {{ font-size: 22px; font-weight: 700; }}
.kpi .l {{ font-size: 12px; color: #6b7280; margin-top: 2px; }}
.summary-box, .risk-box, .scope-box {{ background: #fff; border: 1px solid #e5e7eb; border-radius: 10px; padding: 16px 20px; margin-bottom: 16px; }}
.risk-box.has-risk {{ border-color: #fca5a5; background: #fffafa; }}
.risk-box .rb-title, .scope-box .sb-title {{ font-weight: 700; font-size: 15px; margin-bottom: 8px; }}
.risk-note {{ margin-top: 10px; background: #fffbeb; border-left: 4px solid #f59e0b; padding: 9px 12px; font-size: 13.5px; color: #78350f; border-radius: 4px; }}
.ok-line {{ color: #059669; margin: 6px 0 0; font-size: 13.5px; }}
.warn-note {{ color: #92400e; font-size: 13px; margin: 8px 0 0; }}
table.sum {{ width: 100%; border-collapse: collapse; font-size: 13px; margin-top: 6px; }}
table.sum th, table.sum td {{ border: 1px solid #e5e7eb; padding: 7px 10px; text-align: left; }}
table.sum th {{ background: #f3f4f6; font-weight: 600; }}
table.sum td.c {{ text-align: center; }}
tr.uncov td {{ background: #fef2f2; color: #991b1b; }}
h2.cat-title {{ font-size: 18px; margin: 24px 0 10px; padding-left: 10px; border-left: 4px solid #4f46e5; }}
.card {{ background: #fff; border: 1px solid #e5e7eb; border-radius: 10px; padding: 16px 20px; margin-bottom: 14px; page-break-inside: avoid; break-inside: avoid; }}
.card-head {{ display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 8px; }}
.card-title {{ display: flex; align-items: center; gap: 10px; font-size: 16px; font-weight: 600; }}
.idx {{ color: #9ca3af; font-size: 13px; }}
.pri {{ font-size: 11px; font-weight: 700; padding: 2px 7px; border-radius: 4px; color: #fff; display: inline-block; }}
.pri-P0 {{ background: #dc2626; }} .pri-P1 {{ background: #ea580c; }} .pri-P2 {{ background: #2563eb; }} .pri-P3 {{ background: #6b7280; }}
.badge {{ font-size: 12px; font-weight: 600; padding: 3px 10px; border-radius: 999px; }}
.ev {{ display: inline-block; font-size: 11.5px; padding: 2px 8px; border-radius: 4px; margin-right: 6px; font-weight: 600; }}
.ev-case {{ background: #dbeafe; color: #1d4ed8; }} .ev-iface {{ background: #ede9fe; color: #6d28d9; }}
.ev-manual {{ background: #f3f4f6; color: #6b7280; border: 1px solid #d1d5db; }} .ev-none {{ background: #f9fafb; color: #9ca3af; }}
.st-pass {{ background: #ecfdf5; color: #059669; }} span.badge.st-pass {{ background: #d1fae5; color: #065f46; }}
.st-partial {{ background: #fffbeb; color: #d97706; }} span.badge.st-partial {{ background: #fef3c7; color: #92400e; }}
.st-fail {{ background: #fef2f2; color: #dc2626; }} span.badge.st-fail {{ background: #fee2e2; color: #991b1b; }}
.st-block {{ background: #fef2f2; color: #991b1b; }}
.st-pending {{ background: #f3f4f6; color: #6b7280; }}
.st-skip {{ background: #eff6ff; color: #2563eb; }}
.meta-line {{ font-size: 13px; color: #4b5563; margin: 4px 0 8px; }}
table.steps {{ width: 100%; border-collapse: collapse; table-layout: fixed; font-size: 13px; margin-top: 8px; }}
table.steps th {{ background: #f9fafb; border: 1px solid #e5e7eb; padding: 8px 10px; text-align: left; font-weight: 600; color: #374151; }}
table.steps td {{ border: 1px solid #e5e7eb; padding: 8px 10px; vertical-align: top; word-wrap: break-word; overflow-wrap: anywhere; }}
.c-idx {{ text-align: center; color: #6b7280; }}
.st {{ display: inline-block; padding: 2px 8px; border-radius: 4px; font-size: 12px; white-space: nowrap; }}
.tag {{ display: inline-block; font-size: 11px; padding: 0 6px; border-radius: 3px; margin-top: 4px; }}
.tag-api {{ background: #eef2ff; color: #4f46e5; }} .tag-manual {{ background: #f3f4f6; color: #6b7280; }}
.ev-chips {{ display: flex; flex-wrap: wrap; gap: 5px; margin-top: 6px; }}
.ec {{ font-size: 11px; padding: 1px 6px; border-radius: 4px; background: #f3f4f6; color: #374151; font-family: ui-monospace, Consolas, monospace; }}
.ec.ok {{ background: #dcfce7; color: #166534; }} .ec.bad {{ background: #fee2e2; color: #b91c1c; }}
.ev-time {{ font-size: 11px; color: #6b7280; margin-top: 4px; }}
.ev-det {{ margin-top: 5px; font-size: 12px; }} .ev-det summary {{ cursor: pointer; color: #4f46e5; }}
.ev-det pre {{ background: #111827; color: #e5e7eb; padding: 10px 12px; border-radius: 6px; font-size: 11.5px; overflow-x: auto; white-space: pre-wrap; word-break: break-all; }}
.manual-tag {{ font-size: 11px; color: #9ca3af; margin-top: 4px; }}
.img-wrap {{ margin-top: 6px; }} .img-wrap img {{ max-width: 100%; max-height: 320px; border: 1px solid #d1d5db; border-radius: 4px; display: block; }}
.empty-cell {{ text-align: center; color: #9ca3af; }}
.tip-bar {{ background: #eef2ff; color: #3730a3; padding: 10px 14px; border-radius: 6px; font-size: 13px; margin-bottom: 14px; }}
@media print {{ body {{ background: #fff; padding: 0; }} .tip-bar {{ display: none; }} .card {{ border-color: #d1d5db; }} details {{ open: true; }} }}
</style></head>
<body><div class="container">
<div class="tip-bar">本报告为 Pulse 本地导出的单文件 HTML（截图已内嵌、断言证据可展开，可直接转发分享）；在浏览器中按 Ctrl+P 可打印或另存为 PDF。</div>
<header class="rp">
<h1>{title}</h1>
<div class="meta"><span><b>版本：</b>{ver}</span><span><b>测试环境：</b>{env}</span><span><b>负责人：</b>{author}</span>{git_meta}<span><b>报告状态：</b>{rstatus}</span><span><b>最近实测：</b>{last_run}</span><span><b>导出时间：</b>{now}</span></div>
</header>
<div class="v-banner {v_class}"><div class="v-head"><span>自测结论：{v_label}</span><span class="v-sub">{v_src} · 场景通过率 {rate}</span></div>{scope_p}</div>
<div class="kpis">
<div class="kpi"><div class="n">{total}</div><div class="l">场景总数（P0 {p0_txt}）</div></div>
<div class="kpi"><div class="n" style="color:#059669">{pass}</div><div class="l">通过（实测 {auto_pass} · 手标 {manual_pass}）</div></div>
<div class="kpi"><div class="n" style="color:#2563eb">{auto_pass}</div><div class="l">接口/用例实测通过</div></div>
<div class="kpi"><div class="n" style="color:#d97706">{manual_pass} · {pend}</div><div class="l">手工标记通过 · 未执行</div></div>
<div class="kpi"><div class="n" style="color:#dc2626">{fail}</div><div class="l">不通过</div></div>
<div class="kpi"><div class="n" style="color:#991b1b">{block} · {partial}</div><div class="l">阻塞 · 部分通过</div></div>
</div>
{risk_section}
{scope_html}
<div class="summary-box">
<div style="font-weight:700;font-size:15px">分类汇总</div>
<table class="sum"><thead><tr><th>分类</th><th style="width:12%">场景数</th><th style="width:12%">通过</th><th style="width:12%">不通过</th><th style="width:12%">阻塞</th><th style="width:12%">通过率</th></tr></thead><tbody>{cat_rows}</tbody></table>
</div>
{sections}
</div></body></html>"#,
        title = esc(&report.name),
        ver = esc(if report.version.is_empty() { "-" } else { &report.version }),
        env = esc(if report.env_label.is_empty() { "-" } else { &report.env_label }),
        author = esc(if report.author.is_empty() { "-" } else { &report.author }),
        git_meta = git_meta,
        rstatus = report_status,
        last_run = fmt_ts(last_run),
        now = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        v_class = v_class,
        v_label = v_label,
        v_src = v_src,
        rate = rate,
        scope_p = if scope_note_show.is_empty() { String::new() } else { format!("<p><b>本次改动说明：</b>{}</p>", esc(scope_note_show)) },
        p0_txt = p0_text,
        total = total,
        pass = pass_n,
        auto_pass = auto_pass_n,
        manual_pass = manual_pass_n,
        pend = pending_n,
        fail = fail_n,
        block = block_n,
        partial = partial_n,
        risk_section = risk_section,
        scope_html = scope_html,
        cat_rows = if cat_rows.is_empty() { "<tr><td colspan=\"6\">暂无场景</td></tr>".into() } else { cat_rows },
        sections = if sections.is_empty() { "<p style=\"color:#6b7280\">暂无场景条目</p>".into() } else { sections },
    )
}

// ===================== Tauri Commands =====================

use tauri::State;

use crate::state::AppState;

fn lock_db<'a>(state: &'a AppState) -> PulseResult<std::sync::MutexGuard<'a, Connection>> {
    state.db.lock().map_err(|_| PulseError::Other("数据库锁异常".into()))
}

#[tauri::command]
pub fn list_selftest_reports(state: State<'_, AppState>, project_id: String) -> PulseResult<Vec<SelfTestReport>> {
    let conn = lock_db(&state)?;
    list_reports(&conn, project_id.trim())
}

#[tauri::command]
pub fn save_selftest_report(state: State<'_, AppState>, report: SelfTestReport) -> PulseResult<SelfTestReport> {
    let conn = lock_db(&state)?;
    save_report(&conn, report, now_ms())
}

#[tauri::command]
pub fn delete_selftest_report(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    let dir = image_dir(&state.data_dir);
    delete_report(&conn, &dir, id.trim())
}

#[tauri::command]
pub fn list_selftest_items(state: State<'_, AppState>, report_id: String) -> PulseResult<Vec<SelfTestItem>> {
    let conn = lock_db(&state)?;
    list_items(&conn, report_id.trim())
}

#[tauri::command]
pub fn save_selftest_item(state: State<'_, AppState>, item: SelfTestItem) -> PulseResult<SelfTestItem> {
    let conn = lock_db(&state)?;
    save_item(&conn, item, now_ms())
}

#[tauri::command]
pub fn delete_selftest_item(state: State<'_, AppState>, id: String) -> PulseResult<()> {
    let conn = lock_db(&state)?;
    let dir = image_dir(&state.data_dir);
    delete_item(&conn, &dir, id.trim())
}

#[tauri::command]
pub fn save_selftest_image(state: State<'_, AppState>, data_base64: String, ext: String) -> PulseResult<String> {
    save_image_to(&image_dir(&state.data_dir), &data_base64, &ext)
}

#[tauri::command]
pub fn get_selftest_image(state: State<'_, AppState>, file_name: String) -> PulseResult<String> {
    read_image_data_url(&image_dir(&state.data_dir), &file_name)
}

#[tauri::command]
pub fn export_selftest_html(state: State<'_, AppState>, report_id: String, path: String) -> PulseResult<String> {
    if path.trim().is_empty() {
        return Err(PulseError::BadInput("导出路径不能为空".into()));
    }
    let (report, items, dir, iface_labels, case_iface_map) = {
        let conn = lock_db(&state)?;
        let r = get_report(&conn, report_id.trim())?;
        let it = list_items(&conn, report_id.trim())?;
        let mut il = std::collections::HashMap::new();
        {
            let mut st = conn.prepare("SELECT id, method, name, url FROM interfaces WHERE project_id = ?1")?;
            let rows = st.query_map(params![r.project_id], |row| {
                let id: String = row.get(0)?;
                let method: String = row.get(1)?;
                let name: String = row.get(2)?;
                let url: String = row.get(3)?;
                let label = if name.trim().is_empty() {
                    format!("{} {}", method, url)
                } else {
                    format!("{} {} · {}", method, url, name)
                };
                Ok((id, label))
            })?;
            for pair in rows {
                let (id, label) = pair?;
                il.insert(id, label);
            }
        }
        let mut cm = std::collections::HashMap::new();
        {
            let mut st = conn.prepare("SELECT id, interface_id FROM cases WHERE project_id = ?1")?;
            let rows = st.query_map(params![r.project_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
            for pair in rows {
                let (cid, iid) = pair?;
                cm.insert(cid, iid);
            }
        }
        (r, it, image_dir(&state.data_dir), il, cm)
    };
    let html = build_selftest_html_with_scope(&report, &items, &dir, &iface_labels, &case_iface_map);
    let target = PathBuf::from(path.trim());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, html.as_bytes())?;
    Ok(target.to_string_lossy().into_owned())
}


fn csv_cell(raw: &str) -> String {
    let v = raw.replace("\r\n", "\n").replace('\r', "\n");
    if v.contains(',') || v.contains('"') || v.contains('\n') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

fn item_status_cn(st: &str) -> &str {
    match st {
        "pass" => "通过",
        "partial" => "部分通过",
        "fail" => "不通过",
        "block" => "阻塞",
        _ => "未执行",
    }
}

fn numbered_join(lines: &[String]) -> String {
    let non_empty: Vec<&String> = lines.iter().filter(|s| !s.trim().is_empty()).collect();
    if lines.len() == 1 && non_empty.len() <= 1 {
        return lines.first().cloned().unwrap_or_default();
    }
    lines
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.trim().is_empty() || lines.len() <= 1)
        .map(|(i, s)| format!("{}. {}", i + 1, s))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 生成带 UTF-8 BOM 的 CSV（Excel 可直接双击打开中文；多步内容按编号合并到同一单元格内）。
pub fn build_selftest_csv(items: &[SelfTestItem]) -> String {
    let mut out = String::from("\u{FEFF}");
    let header = ["序号", "分类", "优先级", "场景名称", "前置条件", "操作步骤", "预期结果", "实际结果", "执行结果", "备注", "截图数", "证据方式", "断言情况", "最近实测时间"];
    out.push_str(&header.iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for (i, it) in items.iter().enumerate() {
        let actions: Vec<String> = it.steps.iter().map(|s| s.action.clone()).collect();
        let expected: Vec<String> = it.steps.iter().map(|s| s.expected.clone()).collect();
        let actual: Vec<String> = it.steps.iter().map(|s| s.actual.clone()).collect();
        let img_count: usize = it.steps.iter().map(|s| s.images.len()).sum();
        let ev_kind = if it.steps.iter().any(|s| s.exec_source == "case") {
            "用例实测"
        } else if it.steps.iter().any(|s| s.exec_source == "interface") {
            "接口直跑"
        } else if it.status == "pass" {
            "手工标记通过"
        } else {
            "未实测"
        };
        let asserts = it.steps.iter().filter(|s| s.assert_total > 0).map(|s| format!("{}/{}", s.assert_pass, s.assert_total)).collect::<Vec<_>>().join(" / ");
        let last_at = it.steps.iter().map(|s| s.last_run_at).max().unwrap_or(0);
        let row = [
            (i + 1).to_string(),
            it.category.clone(),
            it.priority.clone(),
            it.title.clone(),
            it.precondition.clone(),
            numbered_join(&actions),
            numbered_join(&expected),
            numbered_join(&actual),
            item_status_cn(&it.status).to_string(),
            it.note.clone(),
            img_count.to_string(),
            ev_kind.to_string(),
            if asserts.is_empty() { "-".into() } else { asserts },
            if last_at > 0 { fmt_ts(last_at) } else { "-".into() },
        ];
        out.push_str(&row.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

#[tauri::command]
pub fn export_selftest_csv(state: State<'_, AppState>, report_id: String, path: String) -> PulseResult<String> {
    if path.trim().is_empty() {
        return Err(PulseError::BadInput("导出路径不能为空".into()));
    }
    let items = {
        let conn = lock_db(&state)?;
        list_items(&conn, report_id.trim())?
    };
    let csv = build_selftest_csv(&items);
    let target = PathBuf::from(path.trim());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, csv.as_bytes())?;
    Ok(target.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRepoInfo {
    pub branch: String,
    pub commit_sha: String,
    pub dirty_count: i64,
}

fn run_git(repo: &Path, args: &[&str]) -> PulseResult<String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).current_dir(repo);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW，避免桌面端调用 git 闪黑窗
    }
    let out = cmd.output().map_err(|e| PulseError::BadInput(format!("未找到 git 命令或无法启动：{e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(PulseError::BadInput(format!("git {} 执行失败：{}", args.join(" "), if err.is_empty() { "当前目录不是 git 仓库" } else { &err })));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[tauri::command]
pub fn read_selftest_git_info(repo_path: String) -> PulseResult<GitRepoInfo> {
    let p = Path::new(repo_path.trim());
    if !p.is_dir() {
        return Err(PulseError::BadInput(format!("仓库目录不存在：{}", repo_path.trim())));
    }
    let branch = run_git(p, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let commit_sha = run_git(p, &["rev-parse", "--short", "HEAD"])?;
    let porcelain = run_git(p, &["status", "--porcelain"])?;
    let dirty_count = porcelain.lines().filter(|l| !l.trim().is_empty()).count() as i64;
    Ok(GitRepoInfo { branch, commit_sha, dirty_count })
}

#[cfg(test)]
mod csv_tests {
    use super::*;

    #[test]
    fn csv_export_escapes_quotes_commas_and_newlines() {
        let items = vec![SelfTestItem {
            category: "支付,渠道".into(),
            title: "下单 \"正常\" 流程".into(),
            priority: "P0".into(),
            status: "pass".into(),
            steps: vec![
                SelfTestStep { action: "第一步\n换行".into(), expected: "返回 200".into(), actual: "成功, 扣款".into(), ..Default::default() },
                SelfTestStep { action: "第二步".into(), expected: "库存-1".into(), actual: "".into(), ..Default::default() },
            ],
            ..Default::default()
        }];
        let csv = build_selftest_csv(&items);
        assert!(csv.starts_with("\u{FEFF}序号,分类"));
        assert!(csv.contains("\"支付,渠道\""));
        assert!(csv.contains("\"下单 \"\"正常\"\" 流程\""));
        assert!(csv.contains("\"1. 第一步\n换行\n2. 第二步\""));
        assert!(csv.contains("通过"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Project;

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        db::insert_project(&conn, &Project {
            id: "p1".into(), name: "项目".into(), description: String::new(), icon: String::new(),
            created_at: 1, updated_at: 1, interface_count: 0, environment_count: 0,
        }).unwrap();
        conn
    }

    #[test]
    fn selftest_crud_and_cascade_work() {
        let conn = setup_db();
        let r = save_report(&conn, SelfTestReport {
            id: String::new(), project_id: "p1".into(), name: "订单模块自测".into(), version: "v1.2".into(),
            env_label: "SIT-07".into(), author: "张三".into(), status: "active".into(), summary_note: String::new(),
            meta: SelfTestReportMeta { branch: "feat/pay".into(), commit_sha: "abc1234".into(), scope_interface_ids: vec!["if-1".into()], ..Default::default() },
            created_at: 0, updated_at: 0,
        }, 100).unwrap();
        assert_eq!(r.status, "active");

        let item = save_item(&conn, SelfTestItem {
            id: String::new(), report_id: r.id.clone(), project_id: "p1".into(), category: "支付".into(),
            title: "微信支付下单".into(), priority: "p0".into(), status: "pass".into(), precondition: "已登录".into(),
            note: String::new(),
            steps: vec![
                SelfTestStep { action: "点击支付".into(), expected: "拉起收银台".into(), actual: "正常拉起".into(), status: "pass".into(), ..Default::default() },
                SelfTestStep { action: "接口校验".into(), interface_id: "if-1".into(), ..Default::default() },
            ],
            sort_order: 0, created_at: 0, updated_at: 0,
        }, 200).unwrap();
        assert_eq!(item.priority, "P0");
        assert_eq!(item.steps.len(), 2);

        let loaded = list_items(&conn, &r.id).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].steps[1].interface_id, "if-1");

        let tmp_dir = std::env::temp_dir().join(format!("pulse-st-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&tmp_dir).unwrap();
        let png_1px = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let fname = save_image_to(&tmp_dir, png_1px, "png").unwrap();
        let data_url = read_image_data_url(&tmp_dir, &fname).unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));
        assert!(read_image_data_url(&tmp_dir, "../escape.png").is_err());

        let mut with_img = item.clone();
        with_img.steps[0].images.push(fname.clone());
        save_item(&conn, with_img, 300).unwrap();
        let loaded_rep = get_report(&conn, &r.id).unwrap();
        assert_eq!(loaded_rep.meta.branch, "feat/pay");
        assert_eq!(loaded_rep.meta.commit_sha, "abc1234");
        assert_eq!(loaded_rep.meta.scope_interface_ids, vec!["if-1".to_string()]);

        // 带执行证据步骤：覆盖结果不堆叠、证据字段落库并在 HTML 展示
        let mut ev_it = item.clone();
        ev_it.steps[0].images.push(fname.clone());
        ev_it.steps[0].case_id = "c-100".into();
        ev_it.steps[0].exec_source = "case".into();
        ev_it.steps[0].last_run_at = 1710000000000;
        ev_it.steps[0].http_status = 200;
        ev_it.steps[0].assert_total = 3;
        ev_it.steps[0].assert_pass = 2;
        ev_it.steps[0].assert_fail_msg = "code 预期 0 实际 500".into();
        ev_it.steps[0].evidence = "断言 2: FAIL\n<script>alert(1)</script>".into();
        save_item(&conn, ev_it.clone(), 400).unwrap();
        let reloaded_ev = get_item(&conn, &item.id).unwrap();
        assert_eq!(reloaded_ev.steps[0].case_id, "c-100");
        assert_eq!(reloaded_ev.steps[0].assert_pass, 2);
        assert_eq!(reloaded_ev.steps[0].exec_source, "case");

        let mut meta_rep = loaded_rep.clone();
        meta_rep.meta.scope_note = "支持微信与支付宝双通道".into();
        meta_rep.meta.risk_note = "退款回调延迟超 3s 需关注".into();
        meta_rep.meta.scope_interface_ids = vec!["if-1".into(), "if-2".into()];
        save_report(&conn, meta_rep.clone(), 450).unwrap();
        let mut il = std::collections::HashMap::new();
        il.insert("if-1".to_string(), "POST /pay 微信支付".to_string());
        il.insert("if-2".to_string(), "POST /refund 退款".to_string());
        let mut cm = std::collections::HashMap::new();
        cm.insert("c-100".to_string(), "if-1".to_string());
        let html = build_selftest_html_with_scope(&meta_rep, &[ev_it], &tmp_dir, &il, &cm);
        assert!(html.contains("微信支付下单") && html.contains("data:image/png;base64,"));
        assert!(html.contains("分类：支付"));
        assert!(html.contains("评审关注：风险与未通过项"));
        assert!(html.contains("退款回调延迟超 3s 需关注"));
        assert!(html.contains("断言 2/3"));
        assert!(html.contains("未覆盖"));
        assert!(!html.contains("<script>alert(1)</script>"), "evidence script tag must be escaped in details pre");

        delete_report(&conn, &tmp_dir, &r.id).unwrap();
        assert!(list_reports(&conn, "p1").unwrap().is_empty());
        assert!(list_items(&conn, &r.id).unwrap().is_empty());
        assert!(!tmp_dir.join(&fname).exists(), "report deletion should clean image files");
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn html_export_escapes_xss_and_groups_categories() {
        let dir = std::env::temp_dir();
        let r = SelfTestReport { name: "测试 <script>alert(1)</script>".into(), status: "done".into(), ..Default::default() };
        let items = vec![
            SelfTestItem { category: "B类".into(), title: "场景<b>1</b>".into(), status: "pass".into(), priority: "P0".into(), steps: vec![SelfTestStep { action: "a&b".into(), expected: "ok".into(), actual: "ok".into(), status: "pass".into(), ..Default::default() }], ..Default::default() },
            SelfTestItem { category: "A类".into(), title: "场景2".into(), status: "pending".into(), priority: "P2".into(), ..Default::default() },
        ];
        let html = build_selftest_html(&r, &items, &dir);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("测试 &lt;script&gt;"));
        assert!(html.contains("分类：B类") && html.contains("分类：A类"));
        assert!(html.contains("pri-P0") && html.contains("pri-P2"));
    }
}
