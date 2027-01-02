//! Phase D/P2-1: 本地 Mock 服务（仅监听 127.0.0.1），规则匹配、模板响应、数据生成、延迟与请求日志。
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::KV;

fn default_true() -> bool {
    true
}

/// Mock 响应数据生成规则（P2-1）：针对响应体 JSON 的某个路径，按模式生成每次不同的值。
/// 例：`data.orderId` 用 sequence（流水号递增）、`status` 用 enum（固定枚举里随机）、
/// `channel` 用 fixed（固定不变）、`data.createdAt` 用 now、`data.user.name` 用 faker。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GenRule {
    /// JSON 路径：如 data.orderId / data.items[*].sku / $.status
    pub path: String,
    /// fixed | enum | sequence | randomInt | randomFloat | faker | now | uuid | template
    pub mode: String,
    /// fixed / template 的值，或 faker 的类型（name/phone/email/...）
    pub value: String,
    /// enum 的候选值列表（可为 JSON 字面量或普通字符串）
    pub values: Vec<String>,
    /// sequence 起始值 / 步长 / 前缀 / 格式（格式支持 {n} 占位）
    pub start: f64,
    pub step: f64,
    pub prefix: String,
    pub format: String,
    /// randomInt / randomFloat 范围与小数位数
    pub min: f64,
    pub max: f64,
    pub digits: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for GenRule {
    fn default() -> Self {
        Self {
            path: String::new(),
            mode: "fixed".into(),
            value: String::new(),
            values: Vec::new(),
            start: 1.0,
            step: 1.0,
            prefix: String::new(),
            format: String::new(),
            min: 0.0,
            max: 100.0,
            digits: 2,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MockRule {
    pub id: String,
    pub project_id: String,
    pub name: String,
    /// 请求方法，"ANY" 表示匹配任意方法
    pub method: String,
    /// 路径：精确匹配，支持末尾 * 通配（如 /api/users/*）
    pub path: String,
    /// 期望的查询串（如 a=1&b=2），空表示不校验
    pub match_query: String,
    /// 期望的请求头（KV 列表，全部匹配）
    pub match_headers: Vec<KV>,
    pub status_code: i64,
    pub headers: Vec<KV>,
    /// 响应体模板 / JSON 骨架：static 下支持 {{$timestamp}} 等模板变量；smart 下作为字段结构骨架
    pub body: String,
    pub delay_ms: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// 响应生成模式：static（静态模板） | smart（JSON 字段规则生成） | script（JS 脚本生成）
    pub gen_mode: String,
    pub gen_rules: Vec<GenRule>,
    /// gen_mode=script 时的 JS 脚本：可 return 字符串/对象；可用 request、faker()、seq()
    pub script: String,
}

impl Default for MockRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            method: "GET".into(),
            path: "/".into(),
            match_query: String::new(),
            match_headers: Vec::new(),
            status_code: 200,
            headers: Vec::new(),
            body: String::new(),
            delay_ms: 0,
            enabled: true,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
            gen_mode: "static".into(),
            gen_rules: Vec::new(),
            script: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MockServerStatus {
    pub running: bool,
    pub port: u16,
    pub project_id: String,
    pub request_count: u64,
    pub started_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MockLogEntry {
    pub ts: i64,
    pub method: String,
    pub path: String,
    pub query: String,
    pub status: u16,
    pub matched_rule: String,
    pub duration_ms: f64,
}

// ===================== 规则 CRUD =====================

const RULE_COLUMNS: &str = "id, project_id, name, method, path, match_query, match_headers, status_code, headers, body, delay_ms, enabled, sort_order, created_at, updated_at, gen_mode, gen_rules, script";

fn row_to_rule(row: &rusqlite::Row<'_>) -> rusqlite::Result<MockRule> {
    let match_headers_raw: String = row.get(6)?;
    let headers_raw: String = row.get(8)?;
    let enabled: i64 = row.get(11)?;
    let gen_rules_raw: String = row.get(16)?;
    Ok(MockRule {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        method: row.get(3)?,
        path: row.get(4)?,
        match_query: row.get(5)?,
        match_headers: serde_json::from_str(&match_headers_raw).unwrap_or_default(),
        status_code: row.get(7)?,
        headers: serde_json::from_str(&headers_raw).unwrap_or_default(),
        body: row.get(9)?,
        delay_ms: row.get(10)?,
        enabled: enabled != 0,
        sort_order: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        gen_mode: row.get::<_, String>(15).unwrap_or_else(|_| "static".into()),
        gen_rules: serde_json::from_str(&gen_rules_raw).unwrap_or_default(),
        script: row.get(17).unwrap_or_default(),
    })
}

fn normalize_gen_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "smart" => "smart".into(),
        "script" => "script".into(),
        _ => "static".into(),
    }
}

fn clean_gen_rules(rules: &[GenRule]) -> Vec<GenRule> {
    rules
        .iter()
        .map(|r| {
            let mut g = r.clone();
            g.path = g.path.trim().to_string();
            g.mode = g.mode.trim().to_ascii_lowercase();
            if g.mode.is_empty() {
                g.mode = "fixed".into();
            }
            g.values = g.values.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            g.prefix = g.prefix.trim().to_string();
            g.format = g.format.trim().to_string();
            g.digits = g.digits.min(6);
            if g.mode == "sequence" && g.step == 0.0 {
                g.step = 1.0;
            }
            g
        })
        .filter(|g| !g.path.is_empty())
        .collect()
}

pub fn list_rules(conn: &Connection, project_id: &str) -> PulseResult<Vec<MockRule>> {
    let sql = format!("SELECT {RULE_COLUMNS} FROM mock_rules WHERE project_id = ?1 ORDER BY sort_order ASC, created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_rule)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn clean_kvs(items: &[KV]) -> Vec<KV> {
    items
        .iter()
        .filter(|kv| !kv.key.trim().is_empty())
        .map(|kv| {
            let mut cleaned = kv.clone();
            cleaned.key = cleaned.key.trim().to_string();
            cleaned.value = cleaned.value.trim().to_string();
            cleaned
        })
        .collect()
}

pub fn save_rule(conn: &Connection, mut rule: MockRule, now: i64) -> PulseResult<MockRule> {
    let project_id = rule.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("Mock 规则必须归属于某个项目".into()));
    }
    db::get_project(conn, &project_id)?;
    rule.project_id = project_id;

    let name = rule.name.trim().to_string();
    rule.name = if name.is_empty() { "未命名规则".into() } else { name.chars().take(120).collect() };

    let method = rule.method.trim().to_ascii_uppercase();
    rule.method = if method.is_empty() { "GET".into() } else { method };

    let path = rule.path.trim().to_string();
    if path.is_empty() || !path.starts_with('/') {
        return Err(PulseError::BadInput("Mock 路径不能为空且必须以 / 开头".into()));
    }
    rule.path = path;

    rule.match_query = rule.match_query.trim().to_string();
    rule.match_headers = clean_kvs(&rule.match_headers);
    rule.headers = clean_kvs(&rule.headers);
    rule.status_code = rule.status_code.clamp(100, 599);
    rule.delay_ms = rule.delay_ms.clamp(0, 60_000);
    rule.gen_mode = normalize_gen_mode(&rule.gen_mode);
    rule.gen_rules = clean_gen_rules(&rule.gen_rules);
    if rule.script.chars().count() > 200_000 {
        return Err(PulseError::BadInput("Mock 脚本不能超过 200000 个字符".into()));
    }

    rule.id = rule.id.trim().to_string();
    if rule.id.is_empty() {
        rule.id = Uuid::new_v4().to_string();
    }
    let existing_created: Option<i64> = conn
        .query_row("SELECT created_at FROM mock_rules WHERE id = ?1", params![rule.id], |r| r.get(0))
        .optional()?;
    rule.created_at = existing_created.unwrap_or(now);
    rule.updated_at = now;
    if rule.sort_order <= 0 {
        let max: i64 = conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM mock_rules WHERE project_id = ?1 AND id <> ?2",
            params![rule.project_id, rule.id],
            |r| r.get(0),
        )?;
        rule.sort_order = max + 1;
    }
    let match_headers_json = serde_json::to_string(&rule.match_headers).map_err(|e| PulseError::Json(e.to_string()))?;
    let headers_json = serde_json::to_string(&rule.headers).map_err(|e| PulseError::Json(e.to_string()))?;
    let gen_rules_json = serde_json::to_string(&rule.gen_rules).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO mock_rules (id, project_id, name, method, path, match_query, match_headers, status_code, headers, body, delay_ms, enabled, sort_order, created_at, updated_at, gen_mode, gen_rules, script)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           name = excluded.name,
           method = excluded.method,
           path = excluded.path,
           match_query = excluded.match_query,
           match_headers = excluded.match_headers,
           status_code = excluded.status_code,
           headers = excluded.headers,
           body = excluded.body,
           delay_ms = excluded.delay_ms,
           enabled = excluded.enabled,
           sort_order = excluded.sort_order,
           created_at = excluded.created_at,
           updated_at = excluded.updated_at,
           gen_mode = excluded.gen_mode,
           gen_rules = excluded.gen_rules,
           script = excluded.script",
        params![
            rule.id,
            rule.project_id,
            rule.name,
            rule.method,
            rule.path,
            rule.match_query,
            match_headers_json,
            rule.status_code,
            headers_json,
            rule.body,
            rule.delay_ms,
            if rule.enabled { 1i64 } else { 0i64 },
            rule.sort_order,
            rule.created_at,
            rule.updated_at,
            rule.gen_mode,
            gen_rules_json,
            rule.script
        ],
    )?;
    // 规则更新后重置该规则的自增序列，避免旧计数影响预览/新期望
    clear_rule_sequences(&rule.id);
    Ok(rule)
}

pub fn delete_rule(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM mock_rules WHERE id = ?1", params![id])?;
    clear_rule_sequences(id);
    Ok(())
}

// ===================== 数据生成（P2-1） =====================

/// 自增序列计数（内存态）：键为 `ruleId::path`，跨请求保持递增，让「请求流水」类字段连续变化。
static SEQUENCES: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// 取下一个序列号：首次返回 start，之后每次 +step；新规则保存/删除时清理对应键。
pub fn next_sequence(key: &str, start: i64, step: i64) -> i64 {
    let mut guard = SEQUENCES.lock().unwrap_or_else(|e| e.into_inner());
    let cur = guard.get(key).copied().unwrap_or(start);
    let inc = if step == 0 { 1 } else { step };
    guard.insert(key.to_string(), cur.saturating_add(inc));
    cur
}

fn clear_rule_sequences(rule_id: &str) {
    if rule_id.is_empty() {
        return;
    }
    let prefix = format!("{rule_id}::");
    let mut guard = SEQUENCES.lock().unwrap_or_else(|e| e.into_inner());
    guard.retain(|k, _| !k.starts_with(&prefix));
}

/// 预览时的序列快照：预览结束后恢复，避免点一次「预览」消耗真实流水号。
struct SeqSnapshot(HashMap<String, i64>);
impl SeqSnapshot {
    /// 复制当前计数作为预览起点：预览从真实流水号继续演示，结束后由 Drop 恢复原计数。
    fn take() -> Self {
        let guard = SEQUENCES.lock().unwrap_or_else(|e| e.into_inner());
        Self(guard.clone())
    }
}
impl Drop for SeqSnapshot {
    fn drop(&mut self) {
        let mut guard = SEQUENCES.lock().unwrap_or_else(|e| e.into_inner());
        *guard = std::mem::take(&mut self.0);
    }
}

fn rand_u64() -> u64 {
    let b = *Uuid::new_v4().as_bytes();
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn pick<'a>(list: &'a [&'a str]) -> &'a str {
    list[(rand_u64() as usize) % list.len()]
}

const FAKE_SURNAMES: &[&str] = &["张", "王", "李", "赵", "刘", "陈", "杨", "黄", "周", "吴", "徐", "孙", "马", "朱", "胡", "郭", "何", "林"];
const FAKE_GIVEN: &[&str] = &["伟", "芳", "娜", "敏", "静", "强", "磊", "军", "洋", "勇", "艳", "杰", "涛", "明", "超", "秀英", "晓明", "思远", "雨桐", "子涵", "浩然", "嘉怡"];
const FAKE_CITIES: &[&str] = &["北京", "上海", "广州", "深圳", "杭州", "成都", "南京", "武汉", "西安", "苏州", "重庆", "天津", "长沙", "郑州", "青岛"];
const FAKE_COMPANY_PREFIX: &[&str] = &["华宇", "星河", "云帆", "智联", "恒通", "博远", "盛达", "嘉禾", "中科", "启明", "远航", "微光"];
const FAKE_COMPANY_SUFFIX: &[&str] = &["科技有限公司", "信息技术有限公司", "网络科技有限公司", "数据服务有限公司", "供应链管理有限公司"];
const FAKE_STREETS: &[&str] = &["人民路", "建设大道", "中山路", "解放街", "科技路", "滨江大道", "学院路", "工业园一路"];
const FAKE_WORDS: &[&str] = &["order", "stock", "user", "payment", "channel", "goods", "coupon", "member", "logistics"];
const FAKE_DOMAINS: &[&str] = &["example.com", "demo.local", "pulse.dev", "test.io"];

/// Faker 风格字段值生成（纯本地，无需联网）；返回的 JSON 值类型与字段语义匹配。
pub fn faker_value(kind: &str, _format: &str) -> serde_json::Value {
    let k = kind.trim().to_ascii_lowercase();
    match k.as_str() {
        "name" | "cname" | "姓名" => serde_json::json!(format!("{}{}", pick(FAKE_SURNAMES), pick(FAKE_GIVEN))),
        "firstname" | "surname" | "姓" => serde_json::json!(pick(FAKE_SURNAMES)),
        "phone" | "mobile" | "手机号" => {
            let prefix = pick(&["138", "139", "150", "158", "159", "186", "188", "177", "133", "199"]);
            let tail = format!("{:08}", rand_u64() % 100_000_000);
            serde_json::json!(format!("{prefix}{tail}"))
        }
        "email" | "邮箱" => {
            let name = format!("{}{}", pick(FAKE_WORDS), rand_u64() % 9000 + 1000);
            serde_json::json!(format!("{name}@{}", pick(FAKE_DOMAINS)))
        }
        "idcard" | "身份证" => {
            let region = pick(&["110101", "310101", "440301", "330101", "510101", "320101"]);
            let year = 1970 + (rand_u64() % 35);
            let month = 1 + (rand_u64() % 12);
            let day = 1 + (rand_u64() % 28);
            let seq = 100 + (rand_u64() % 900);
            let check = b"10X98765432"[(rand_u64() % 11) as usize];
            serde_json::json!(format!("{region}{year:04}{month:02}{day:02}{seq:03}{}", check as char))
        }
        "company" | "公司" => serde_json::json!(format!("{}{}{}", pick(FAKE_CITIES), pick(FAKE_COMPANY_PREFIX), pick(FAKE_COMPANY_SUFFIX))),
        "city" | "城市" => serde_json::json!(pick(FAKE_CITIES)),
        "address" | "地址" => serde_json::json!(format!("{}{}{}{}号", pick(FAKE_CITIES), pick(FAKE_STREETS), "", rand_u64() % 800 + 1)),
        "word" | "单词" => serde_json::json!(pick(FAKE_WORDS)),
        "sentence" | "句子" => serde_json::json!(format!("{} {} {}", pick(FAKE_WORDS), pick(FAKE_WORDS), pick(FAKE_WORDS))),
        "bool" | "boolean" | "布尔" => serde_json::json!(rand_u64() % 2 == 0),
        "int" | "integer" | "整数" => serde_json::json!((rand_u64() % 1000) as i64),
        "color" | "颜色" => serde_json::json!(format!("#{:06x}", rand_u64() % 0xFF_FFFF)),
        "ip" => serde_json::json!(format!("{}.{}.{}.{}", 10, 10 + rand_u64() % 200, rand_u64() % 255, 1 + rand_u64() % 254)),
        "domain" | "域名" => serde_json::json!(pick(FAKE_DOMAINS)),
        "url" => serde_json::json!(format!("https://{}/{}/{}", pick(FAKE_DOMAINS), pick(FAKE_WORDS), rand_u64() % 9000 + 1000)),
        "date" | "日期" => {
            let days = (rand_u64() % 365) as i64;
            serde_json::json!((chrono::Local::now() - chrono::Duration::days(days)).format("%Y-%m-%d").to_string())
        }
        "datetime" | "时间" => {
            let secs = (rand_u64() % 30 * 86_400) as i64;
            serde_json::json!((chrono::Local::now() - chrono::Duration::seconds(secs)).format("%Y-%m-%d %H:%M:%S").to_string())
        }
        "time" => {
            let secs = (rand_u64() % 86_400) as i64;
            serde_json::json!((chrono::Local::now() - chrono::Duration::seconds(secs)).format("%H:%M:%S").to_string())
        }
        "timestamp" | "时间戳" => serde_json::json!(chrono::Utc::now().timestamp_millis()),
        "uuid" => serde_json::json!(Uuid::new_v4().to_string()),
        _ => serde_json::json!(pick(FAKE_WORDS)),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum PathSeg {
    Key(String),
    Index(usize),
    Wildcard,
}

/// 解析生成规则的 JSON 路径：支持 `data.items[*].orderId`、`items[0].sku`、`$.status`、`items[].id`。
fn parse_gen_path(raw: &str) -> Vec<PathSeg> {
    let mut text = raw.trim();
    if let Some(rest) = text.strip_prefix('$') {
        text = rest;
    }
    let mut segs = Vec::new();
    let mut chars = text.chars().peekable();
    let mut buf = String::new();
    let flush_key = |buf: &mut String, segs: &mut Vec<PathSeg>| {
        let k = buf.trim().to_string();
        buf.clear();
        if !k.is_empty() {
            segs.push(PathSeg::Key(k));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '.' => flush_key(&mut buf, &mut segs),
            '[' => {
                flush_key(&mut buf, &mut segs);
                let mut inner = String::new();
                for c2 in chars.by_ref() {
                    if c2 == ']' {
                        break;
                    }
                    inner.push(c2);
                }
                let token = inner.trim();
                if token == "*" || token.is_empty() {
                    segs.push(PathSeg::Wildcard);
                } else if let Ok(idx) = token.parse::<usize>() {
                    segs.push(PathSeg::Index(idx));
                } else {
                    segs.push(PathSeg::Key(token.trim_matches(|c| c == '\'' || c == '"').to_string()));
                }
            }
            other => buf.push(other),
        }
    }
    flush_key(&mut buf, &mut segs);
    segs
}

fn apply_gen_path(node: &mut serde_json::Value, segs: &[PathSeg], value_fn: &mut dyn FnMut() -> serde_json::Value) {
    if segs.is_empty() {
        *node = value_fn();
        return;
    }
    match &segs[0] {
        PathSeg::Key(k) => {
            if let Some(map) = node.as_object_mut() {
                if segs.len() == 1 && !map.contains_key(k) {
                    map.insert(k.clone(), value_fn());
                } else if let Some(child) = map.get_mut(k) {
                    apply_gen_path(child, &segs[1..], value_fn);
                }
            }
        }
        PathSeg::Index(i) => {
            if let Some(arr) = node.as_array_mut() {
                if let Some(child) = arr.get_mut(*i) {
                    apply_gen_path(child, &segs[1..], value_fn);
                }
            }
        }
        PathSeg::Wildcard => {
            if let Some(arr) = node.as_array_mut() {
                for child in arr.iter_mut() {
                    apply_gen_path(child, &segs[1..], value_fn);
                }
            }
        }
    }
}

fn parse_literal_or_string(raw: &str) -> serde_json::Value {
    let t = raw.trim();
    if t.is_empty() {
        return serde_json::Value::String(String::new());
    }
    match serde_json::from_str::<serde_json::Value>(t) {
        Ok(v) => v,
        Err(_) => serde_json::Value::String(raw.to_string()),
    }
}

fn gen_rule_value(rule_id: &str, g: &GenRule, method: &str, path: &str, query: &str) -> serde_json::Value {
    let mode = g.mode.trim().to_ascii_lowercase();
    match mode.as_str() {
        // 固定值：支持直接写数字/布尔/JSON，否则按字符串
        "fixed" => parse_literal_or_string(&g.value),
        "enum" => {
            let vals: Vec<&String> = g.values.iter().filter(|s| !s.trim().is_empty()).collect();
            if vals.is_empty() {
                serde_json::Value::String(String::new())
            } else {
                parse_literal_or_string(vals[(rand_u64() as usize) % vals.len()])
            }
        }
        "sequence" => {
            let start = if g.start != 0.0 { g.start.round() as i64 } else { 1 };
            let step = if g.step != 0.0 { g.step.round() as i64 } else { 1 };
            let key = format!("{rule_id}::{}", g.path.trim());
            let n = next_sequence(&key, start, step);
            if g.prefix.is_empty() && g.format.is_empty() {
                serde_json::json!(n)
            } else if g.format.contains("{n}") {
                serde_json::json!(g.format.replace("{n}", &n.to_string()))
            } else {
                serde_json::json!(format!("{}{}", g.prefix, n))
            }
        }
        "randomint" | "random_int" => {
            let (lo, hi) = if g.max >= g.min { (g.min.round() as i64, g.max.round() as i64) } else { (0, 100) };
            let span = (hi - lo + 1).max(1) as u64;
            serde_json::json!(lo + (rand_u64() % span) as i64)
        }
        "randomfloat" | "random_float" => {
            let (lo, hi) = if g.max > g.min { (g.min, g.max) } else { (0.0, 100.0) };
            let r = (rand_u64() % 1_000_000) as f64 / 1_000_000.0;
            let digits = g.digits.min(6);
            let p = 10f64.powi(digits as i32);
            serde_json::json!((( (lo + (hi - lo) * r) * p).round()) / p)
        }
        "faker" => faker_value(&g.value, &g.format),
        "now" => match g.format.trim().to_ascii_lowercase().as_str() {
            "s" | "seconds" | "秒" => serde_json::json!(chrono::Utc::now().timestamp()),
            "iso" => serde_json::json!(chrono::Utc::now().to_rfc3339()),
            _ => serde_json::json!(chrono::Utc::now().timestamp_millis()),
        },
        "uuid" => serde_json::json!(Uuid::new_v4().to_string()),
        "template" => serde_json::json!(render_template(&g.value, method, path, query)),
        _ => parse_literal_or_string(&g.value),
    }
}

fn run_mock_script(
    source: &str,
    method: &str,
    path: &str,
    query: &str,
    headers: &[(String, String)],
    req_body: &str,
) -> Result<String, String> {
    let query_obj: serde_json::Map<String, serde_json::Value> = parse_query(query)
        .into_iter()
        .map(|(k, v)| (k, serde_json::Value::String(v)))
        .collect();
    let header_list: Vec<serde_json::Value> = headers
        .iter()
        .map(|(k, v)| serde_json::json!({ "key": k, "value": v }))
        .collect();
    let req_json = serde_json::json!({
        "method": method,
        "path": path,
        "query": query_obj,
        "queryString": query,
        "headers": header_list,
        "body": req_body,
    });
    let wrapped = format!(
        "(function() {{\nvar request = {req_json};\nfunction faker(kind, format) {{ return JSON.parse(__pulseHostCall('mock_faker', [String(kind || ''), String(format || '')])); }}\nfunction seq(key, start, step) {{ return Number(__pulseHostCall('seq', [String(key || 'seq'), Number(start || 1), Number(step || 1)])); }}\nvar __mock_out = (function() {{\n{source}\n}})();\nif (__mock_out !== undefined && __mock_out !== null) {{ pm.variables.set('__mock_body', typeof __mock_out === 'string' ? __mock_out : JSON.stringify(__mock_out)); }}\n}})();"
    );
    let payload = serde_json::json!({
        "stage": "mock",
        "script": wrapped,
        "request": {
            "method": method,
            "url": if query.is_empty() { path.to_string() } else { format!("{path}?{query}") },
            "headers": headers.iter().map(|(k, v)| serde_json::json!({ "key": k, "value": v })).collect::<Vec<_>>(),
            "body": req_body,
        },
        "response": null,
        "variables": {},
        "envVars": {},
        "globalVars": {},
    });
    let text = crate::js_engine::run(&payload).map_err(|e| e.to_string())?;
    let parsed: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("脚本结果解析失败：{e}"))?;
    let body = parsed
        .get("variables")
        .and_then(|v| v.get("__mock_body"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if body.is_empty() {
        return Err("Mock 脚本没有返回数据：请 return 字符串/对象，或手动 pm.variables.set('__mock_body', ...)".into());
    }
    Ok(body)
}

/// 根据规则的生成模式产出本次请求的响应体。
pub fn render_rule_body(
    rule: &MockRule,
    method: &str,
    path: &str,
    query: &str,
    headers: &[(String, String)],
    req_body: &str,
) -> String {
    match rule.gen_mode.as_str() {
        "smart" => {
            // 先展开请求上下文模板，再按字段规则改写 JSON 中的对应路径
            let raw = render_template(&rule.body, method, path, query);
            let mut value: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(_) => return raw,
            };
            for g in &rule.gen_rules {
                if !g.enabled || g.path.trim().is_empty() {
                    continue;
                }
                let segs = parse_gen_path(&g.path);
                if segs.is_empty() {
                    continue;
                }
                let mut f = || gen_rule_value(&rule.id, g, method, path, query);
                apply_gen_path(&mut value, &segs, &mut f);
            }
            serde_json::to_string(&value).unwrap_or(raw)
        }
        "script" => match run_mock_script(&rule.script, method, path, query, headers, req_body) {
            Ok(body) => body,
            Err(msg) => serde_json::json!({ "mockScriptError": msg }).to_string(),
        },
        _ => render_template(&rule.body, method, path, query),
    }
}

/// 预览：按当前规则连续生成 count 份响应体（不消耗真实流水号；用于编辑规则时即时查看变化）。
pub fn preview_rule(rule: &MockRule, count: u32) -> Vec<String> {
    let _snap = SeqSnapshot::take();
    let n = count.clamp(1, 20);
    let method = if rule.method.trim().is_empty() || rule.method.eq_ignore_ascii_case("ANY") {
        "GET".to_string()
    } else {
        rule.method.trim().to_ascii_uppercase()
    };
    let path = if rule.path.trim().is_empty() { "/".to_string() } else { rule.path.trim().to_string() };
    let query = rule.match_query.trim().to_string();
    let headers: Vec<(String, String)> = rule
        .match_headers
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .map(|kv| (kv.key.trim().to_string(), kv.value.clone()))
        .collect();
    (0..n)
        .map(|_| render_rule_body(rule, &method, &path, &query, &headers, ""))
        .collect()
}

// ===================== 运行时状态 =====================

struct MockRuntime {
    running: bool,
    port: u16,
    project_id: String,
    request_count: Arc<AtomicU64>,
    started_at: Option<i64>,
    rules: Arc<RwLock<Vec<MockRule>>>,
    logs: Arc<Mutex<Vec<MockLogEntry>>>,
    shutdown: Option<CancellationToken>,
}

impl Default for MockRuntime {
    fn default() -> Self {
        Self {
            running: false,
            port: 0,
            project_id: String::new(),
            request_count: Arc::new(AtomicU64::new(0)),
            started_at: None,
            rules: Arc::new(RwLock::new(Vec::new())),
            logs: Arc::new(Mutex::new(Vec::new())),
            shutdown: None,
        }
    }
}

static RUNTIME: LazyLock<Mutex<MockRuntime>> = LazyLock::new(|| Mutex::new(MockRuntime::default()));

fn lock_runtime() -> std::sync::MutexGuard<'static, MockRuntime> {
    RUNTIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn status_from(rt: &MockRuntime) -> MockServerStatus {
    MockServerStatus {
        running: rt.running,
        port: rt.port,
        project_id: rt.project_id.clone(),
        request_count: rt.request_count.load(Ordering::Relaxed),
        started_at: rt.started_at,
    }
}

pub async fn start(project_id: &str, port: u16, rules: Vec<MockRule>) -> PulseResult<MockServerStatus> {
    let project_id = project_id.trim().to_string();
    if project_id.is_empty() {
        return Err(PulseError::BadInput("项目 ID 不能为空".into()));
    }
    if port == 0 {
        return Err(PulseError::BadInput("端口必须在 1-65535 之间".into()));
    }
    // 先停旧服务（停止后仍保留上次统计信息，直到新服务覆盖）
    let (was_running, prev_port) = {
        let rt = lock_runtime();
        (rt.running, rt.port)
    };
    stop()?;
    // 同端口重启时旧 accept 循环释放监听套接字需要一次调度，短暂重试避免误报占用
    let mut attempt = 0u32;
    let listener = loop {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => break l,
            Err(e) => {
                if was_running && prev_port == port && attempt < 10 {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    continue;
                }
                return Err(PulseError::BadInput(format!("无法监听 127.0.0.1:{port}：{e}")));
            }
        }
    };
    let token = CancellationToken::new();
    let rules_arc: Arc<RwLock<Vec<MockRule>>> = Arc::new(RwLock::new(rules));
    let logs_arc: Arc<Mutex<Vec<MockLogEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let count_arc = Arc::new(AtomicU64::new(0));
    let now = chrono::Utc::now().timestamp_millis();
    let status = {
        let mut rt = lock_runtime();
        rt.running = true;
        rt.port = port;
        rt.project_id = project_id;
        rt.request_count = count_arc.clone();
        rt.started_at = Some(now);
        rt.rules = rules_arc.clone();
        rt.logs = logs_arc.clone();
        rt.shutdown = Some(token.clone());
        status_from(&rt)
    };
    let accept_rules = rules_arc;
    let accept_logs = logs_arc;
    let accept_count = count_arc;
    let accept_token = token;
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = accept_token.cancelled() => break,
                res = listener.accept() => {
                    match res {
                        Ok((stream, _peer)) => {
                            let rules = accept_rules.clone();
                            let logs = accept_logs.clone();
                            let count = accept_count.clone();
                            let token = accept_token.clone();
                            tokio::spawn(async move {
                                handle_connection(stream, rules, logs, count, token).await;
                            });
                        }
                        Err(_) => continue,
                    }
                }
            }
        }
    });
    Ok(status)
}

pub fn stop() -> PulseResult<MockServerStatus> {
    let mut rt = lock_runtime();
    if let Some(token) = rt.shutdown.take() {
        token.cancel();
    }
    rt.running = false;
    Ok(status_from(&rt))
}

pub fn status() -> PulseResult<MockServerStatus> {
    let rt = lock_runtime();
    Ok(status_from(&rt))
}

pub fn refresh_rules(project_id: &str, rules: Vec<MockRule>) {
    let rt = lock_runtime();
    if !rt.running || rt.project_id != project_id {
        return;
    }
    let mut guard = rt.rules.write().unwrap_or_else(|e| e.into_inner());
    *guard = rules;
}

pub fn logs(limit: u32) -> PulseResult<Vec<MockLogEntry>> {
    let limit = limit.clamp(1, 200) as usize;
    let rt = lock_runtime();
    let guard = rt.logs.lock().unwrap_or_else(|e| e.into_inner());
    Ok(guard.iter().take(limit).cloned().collect())
}

// ===================== 匹配与响应生成 =====================

/// 解码 application/x-www-form-urlencoded 的键值（`+` → 空格，`%XX` → 字节）。
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h = (bytes[i + 1] as char).to_digit(16);
                let l = (bytes[i + 2] as char).to_digit(16);
                match (h, l) {
                    (Some(h), Some(l)) => {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                    }
                    _ => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        })
        .collect()
}

fn path_matches(rule_path: &str, path: &str) -> bool {
    if rule_path == path {
        return true;
    }
    if !rule_path.contains('*') {
        return false;
    }
    if let Some(prefix) = rule_path.strip_suffix('*') {
        // 末尾 * 做前缀匹配（如 /api/users/* 或 *）
        return path.starts_with(prefix);
    }
    let parts: Vec<&str> = rule_path.split('*').collect();
    let first = parts[0];
    let last = parts[parts.len() - 1];
    if !path.starts_with(first) || !path.ends_with(last) {
        return false;
    }
    if first.len() + last.len() > path.len() {
        return false;
    }
    let mut rest = &path[first.len()..path.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        if part.is_empty() {
            continue;
        }
        match rest.find(part) {
            Some(idx) => rest = &rest[idx + part.len()..],
            None => return false,
        }
    }
    true
}

/// 按规则列表顺序返回第一条命中的规则（调用方需保证规则已按 sort_order 排序）。
pub fn find_match<'a>(
    rules: &'a [MockRule],
    method: &str,
    path: &str,
    query: &str,
    headers: &[(String, String)],
) -> Option<&'a MockRule> {
    let req_method = method.trim().to_ascii_uppercase();
    let query_pairs = parse_query(query);
    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let rule_method = rule.method.trim().to_ascii_uppercase();
        let rule_method = if rule_method.is_empty() { "GET".to_string() } else { rule_method };
        if rule_method != "ANY" && rule_method != "ALL" && rule_method != req_method {
            continue;
        }
        let rule_path = rule.path.trim();
        if rule_path.is_empty() || !path_matches(rule_path, path) {
            continue;
        }
        let mq = rule.match_query.trim();
        if !mq.is_empty() {
            let required = parse_query(mq);
            let mut ok = true;
            for (rk, rv) in &required {
                let found = query_pairs
                    .iter()
                    .any(|(qk, qv)| qk == rk && (rv.is_empty() || qv == rv));
                if !found {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
        }
        let mut headers_ok = true;
        for kv in &rule.match_headers {
            if !kv.enabled {
                continue;
            }
            let name = kv.key.trim();
            if name.is_empty() {
                continue;
            }
            let expected_value = kv.value.trim();
            let found = headers
                .iter()
                .any(|(hk, hv)| hk.eq_ignore_ascii_case(name) && hv.trim() == expected_value);
            if !found {
                headers_ok = false;
                break;
            }
        }
        if !headers_ok {
            continue;
        }
        return Some(rule);
    }
    None
}

static TEMPLATE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());

fn render_template(template: &str, method: &str, path: &str, query: &str) -> String {
    if !template.contains("{{") {
        return template.to_string();
    }
    let pairs = parse_query(query);
    TEMPLATE_RE
        .replace_all(template, |caps: &regex::Captures<'_>| -> String {
            let raw = &caps[0];
            let name = caps[1].trim();
            match name {
                "request.method" => return method.to_string(),
                "request.path" => return path.to_string(),
                _ => {}
            }
            if let Some(key) = name.strip_prefix("request.query.") {
                if let Some((_, v)) = pairs.iter().find(|(k, _)| k == key) {
                    return v.clone();
                }
                return raw.to_string();
            }
            crate::vars::builtin_var(name).unwrap_or_else(|| raw.to_string())
        })
        .into_owned()
}

pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

fn build_response_headers(rule_headers: &[KV], body: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut has_ct = false;
    let mut has_cors = false;
    for kv in rule_headers {
        if !kv.enabled {
            continue;
        }
        let key = kv.key.trim();
        if key.is_empty() {
            continue;
        }
        let lower = key.to_ascii_lowercase();
        if lower == "content-length" || lower == "connection" {
            continue;
        }
        if lower == "content-type" {
            has_ct = true;
        }
        if lower == "access-control-allow-origin" {
            has_cors = true;
        }
        out.push((key.to_string(), kv.value.clone()));
    }
    if !has_ct {
        let trimmed = body.trim_start();
        let ct = if trimmed.starts_with('{') || trimmed.starts_with('[') {
            "application/json; charset=utf-8"
        } else {
            "text/plain; charset=utf-8"
        };
        out.push(("Content-Type".into(), ct.into()));
    }
    if !has_cors {
        out.push(("Access-Control-Allow-Origin".into(), "*".into()));
    }
    out.push(("Content-Length".into(), body.len().to_string()));
    out.push(("Connection".into(), "close".into()));
    out
}

// ===================== HTTP 处理 =====================

const MAX_HEAD_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

fn find_subseq(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

async fn read_more(stream: &mut TcpStream, buf: &mut Vec<u8>, max: usize) -> Result<usize, ()> {
    if buf.len() >= max {
        return Ok(0);
    }
    let mut tmp = [0u8; 4096];
    let n = match tokio::time::timeout(Duration::from_secs(10), stream.read(&mut tmp)).await {
        Ok(Ok(n)) => n,
        _ => return Err(()),
    };
    if n == 0 {
        return Ok(0);
    }
    let take = n.min(max - buf.len());
    buf.extend_from_slice(&tmp[..take]);
    Ok(n)
}

async fn handle_connection(
    mut stream: TcpStream,
    rules: Arc<RwLock<Vec<MockRule>>>,
    logs: Arc<Mutex<Vec<MockLogEntry>>>,
    counter: Arc<AtomicU64>,
    token: CancellationToken,
) {
    let _ = stream.set_nodelay(true);
    let mut head_buf: Vec<u8> = Vec::with_capacity(2048);
    let head_end = loop {
        if let Some(pos) = find_subseq(&head_buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if head_buf.len() > MAX_HEAD_BYTES {
            return;
        }
        match read_more(&mut stream, &mut head_buf, MAX_HEAD_BYTES + 4).await {
            Ok(0) | Err(()) => return,
            Ok(_) => {}
        }
    };
    let head_text = String::from_utf8_lossy(&head_buf[..head_end]).into_owned();
    let rest: Vec<u8> = head_buf[head_end..].to_vec();
    let mut lines = head_text.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/");
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            // 多值头保留首个
            if !headers.iter().any(|(ek, _)| ek == &key) {
                headers.push((key, v.trim().to_string()));
            }
        }
    }
    let content_length: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_BODY_BYTES);
    let mut body_buf = rest;
    while body_buf.len() < content_length {
        match read_more(&mut stream, &mut body_buf, content_length).await {
            Ok(0) | Err(()) => break,
            Ok(_) => {}
        }
    }
    let req_body_text = String::from_utf8_lossy(&body_buf).to_string();

    let (raw_path, query): (String, String) = if target.starts_with("http://") || target.starts_with("https://") {
        match url::Url::parse(target) {
            Ok(u) => (u.path().to_string(), u.query().unwrap_or("").to_string()),
            Err(_) => (target.to_string(), String::new()),
        }
    } else {
        match target.find('?') {
            Some(i) => (target[..i].to_string(), target[i + 1..].to_string()),
            None => (target.to_string(), String::new()),
        }
    };
    let path = if raw_path.is_empty() { "/".to_string() } else { raw_path };

    let start = Instant::now();
    let matched: Option<MockRule> = {
        let guard = rules.read().unwrap_or_else(|e| e.into_inner());
        find_match(&guard, &method, &path, &query, &headers).cloned()
    };

    let (status, resp_body, resp_headers, matched_name): (u16, String, Vec<(String, String)>, String) = match &matched {
        Some(rule) => {
            let delay = rule.delay_ms.clamp(0, 60_000);
            if delay > 0 {
                tokio::select! {
                    _ = token.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_millis(delay as u64)) => {}
                }
            }
            let status = rule.status_code.clamp(100, 599) as u16;
            let rendered = render_rule_body(rule, &method, &path, &query, &headers, &req_body_text);
            // 204 / 304 不发送正文
            let body = if status == 204 || status == 304 { String::new() } else { rendered };
            let hs = build_response_headers(&rule.headers, &body);
            (status, body, hs, rule.name.clone())
        }
        None => {
            let status = 404u16;
            let body = serde_json::json!({
                "matched": false,
                "message": format!("未匹配到 Mock 规则：{} {}", method, path),
            })
            .to_string();
            let headers_vec = vec![
                ("Content-Type".to_string(), "application/json; charset=utf-8".to_string()),
                ("Content-Length".to_string(), body.len().to_string()),
                ("Connection".to_string(), "close".to_string()),
                ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
            ];
            (status, body, headers_vec, String::new())
        }
    };

    let mut out = String::new();
    out.push_str(&format!("HTTP/1.1 {status} {}\r\n", reason_phrase(status)));
    for (k, v) in &resp_headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let mut wire = out.into_bytes();
    wire.extend_from_slice(resp_body.as_bytes());
    let _ = stream.write_all(&wire).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let now = chrono::Utc::now().timestamp_millis();
    counter.fetch_add(1, Ordering::SeqCst);
    {
        let mut guard = logs.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            0,
            MockLogEntry {
                ts: now,
                method,
                path,
                query,
                status,
                matched_rule: matched_name,
                duration_ms: elapsed_ms,
            },
        );
        if guard.len() > 200 {
            guard.truncate(200);
        }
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
        let p = Project {
            id: "p1".into(),
            name: "演示项目".into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &p).unwrap();
        conn
    }

    fn rule(id: &str, method: &str, path: &str) -> MockRule {
        MockRule {
            id: id.into(),
            project_id: "p1".into(),
            name: format!("规则{id}"),
            method: method.into(),
            path: path.into(),
            status_code: 200,
            body: "ok".into(),
            ..Default::default()
        }
    }

    #[test]
    fn rule_crud_clamps_and_validation() {
        let conn = setup_db();

        // 名称/方法默认值、状态码与延迟 clamp
        let saved = save_rule(
            &conn,
            MockRule {
                project_id: "p1".into(),
                name: "   ".into(),
                method: "  ".into(),
                path: "  /api/hello ".into(),
                match_headers: vec![KV { key: " ".into(), value: "x".into(), ..Default::default() }, KV::pair(" X-Auth ", " tok ")],
                headers: vec![KV::pair("", "drop"), KV::pair("X-Resp", "1")],
                status_code: 999,
                delay_ms: 999_999,
                sort_order: 0,
                ..Default::default()
            },
            100,
        )
        .unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(saved.name, "未命名规则");
        assert_eq!(saved.method, "GET");
        assert_eq!(saved.path, "/api/hello");
        assert_eq!(saved.status_code, 599);
        assert_eq!(saved.delay_ms, 60_000);
        assert_eq!(saved.match_headers.len(), 1);
        assert_eq!(saved.match_headers[0].key, "X-Auth");
        assert_eq!(saved.match_headers[0].value, "tok");
        assert_eq!(saved.headers.len(), 1);
        assert_eq!(saved.headers[0].key, "X-Resp");
        assert_eq!(saved.sort_order, 1);
        assert_eq!(saved.created_at, 100);
        assert_eq!(saved.updated_at, 100);

        let second = save_rule(
            &conn,
            MockRule { project_id: "p1".into(), name: "第二条".into(), method: "post".into(), path: "/api/create".into(), status_code: 50, delay_ms: -5, ..Default::default() },
            200,
        )
        .unwrap();
        assert_eq!(second.method, "POST");
        assert_eq!(second.status_code, 100);
        assert_eq!(second.delay_ms, 0);
        assert_eq!(second.sort_order, 2);

        // 校验：项目不存在 / 路径非法
        let err = save_rule(&conn, MockRule { project_id: "ghost".into(), path: "/a".into(), ..Default::default() }, 1).unwrap_err();
        assert!(matches!(err, PulseError::NotFound(_)), "{err}");
        let err = save_rule(&conn, MockRule { project_id: String::new(), path: "/a".into(), ..Default::default() }, 1).unwrap_err();
        assert!(err.to_string().contains("项目"), "{err}");
        let err = save_rule(&conn, MockRule { project_id: "p1".into(), path: "api/no-slash".into(), ..Default::default() }, 1).unwrap_err();
        assert!(err.to_string().contains("必须以 / 开头"), "{err}");
        let err = save_rule(&conn, MockRule { project_id: "p1".into(), path: "  ".into(), ..Default::default() }, 1).unwrap_err();
        assert!(err.to_string().contains("必须以 / 开头"), "{err}");

        // 列表按 sort_order, created_at 排序
        let list = list_rules(&conn, "p1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, saved.id);
        assert_eq!(list[1].id, second.id);
        assert_eq!(list[0].match_headers[0].key, "X-Auth");
        assert_eq!(list[0].headers[0].value, "1");

        // 更新保留 created_at，显式 sort_order 生效
        let mut edit = saved.clone();
        edit.name = "改名".into();
        edit.sort_order = 5;
        edit.enabled = false;
        let updated = save_rule(&conn, edit, 300).unwrap();
        assert_eq!(updated.created_at, 100);
        assert_eq!(updated.updated_at, 300);
        assert_eq!(updated.sort_order, 5);
        assert!(!updated.enabled);
        let after = list_rules(&conn, "p1").unwrap();
        assert_eq!(after[0].id, second.id);
        assert_eq!(after[1].id, saved.id);

        // 删除
        delete_rule(&conn, &saved.id).unwrap();
        delete_rule(&conn, &saved.id).unwrap(); // 幂等
        assert_eq!(list_rules(&conn, "p1").unwrap().len(), 1);
    }

    #[test]
    fn find_match_methods_paths_query_and_headers() {
        let mut r1 = rule("r1", "GET", "/api/users");
        r1.name = "精确GET".into();
        let mut r2 = rule("r2", "ANY", "/api/users/*");
        r2.name = "前缀ANY".into();
        let mut r3 = rule("r3", "POST", "/api/*/detail");
        r3.name = "中间通配".into();
        r3.match_query = "a=1&b=2".into();
        r3.match_headers = vec![KV::pair("X-Auth", "tok"), KV { key: "Disabled".into(), value: "x".into(), enabled: false, ..Default::default() }];
        let mut r4 = rule("r4", "ALL", "/flag");
        r4.match_query = "flag".into();
        let mut r5 = rule("r5", "GET", "/disabled");
        r5.enabled = false;
        let mut r6 = rule("r6", "GET", "/api/users/1");
        r6.name = "具体路径优先".into();
        let rules = vec![r1, r2, r3, r4, r5, r6];

        // 精确匹配
        let m = find_match(&rules, "GET", "/api/users", "", &[]).unwrap();
        assert_eq!(m.id, "r1");
        // 前缀 /api/users/* 只匹配带尾斜杠的更深路径，不匹配 /api/users 本身
        assert!(find_match(&rules, "DELETE", "/api/users", "", &[]).is_none());
        // 方法不同但 ANY 规则可匹配
        let m = find_match(&rules, "DELETE", "/api/users/7", "", &[]).unwrap();
        assert_eq!(m.id, "r2");
        // 列表顺序优先于更具体的 r6
        let m = find_match(&rules, "GET", "/api/users/1", "", &[]).unwrap();
        assert_eq!(m.id, "r2");
        // 方法大小写不敏感
        let m = find_match(&rules, "post", "/api/order/detail", "b=2&a=1", &[("x-auth".into(), "tok".into())]).unwrap();
        assert_eq!(m.id, "r3");
        // query 缺一个 / 值不符 / 头不匹配 → 无命中
        assert!(find_match(&rules, "POST", "/api/order/detail", "a=1", &[("x-auth".into(), "tok".into())]).is_none());
        assert!(find_match(&rules, "POST", "/api/order/detail", "a=1&b=3", &[("x-auth".into(), "tok".into())]).is_none());
        assert!(find_match(&rules, "POST", "/api/order/detail", "a=1&b=2", &[("x-auth".into(), "bad".into())]).is_none());
        assert!(find_match(&rules, "POST", "/api/order/detail", "a=1&b=2", &[]).is_none());
        // 空值 query 参数只要求存在
        let m = find_match(&rules, "PUT", "/flag", "x=1&flag", &[]).unwrap();
        assert_eq!(m.id, "r4");
        assert!(find_match(&rules, "PUT", "/flag", "x=1", &[]).is_none());
        // 禁用规则跳过
        assert!(find_match(&rules, "GET", "/disabled", "", &[]).is_none());
        // 未匹配
        assert!(find_match(&rules, "GET", "/nothing", "", &[]).is_none());
    }

    #[test]
    fn path_matching_helpers_and_glob_overlap_guard() {
        assert!(path_matches("/a/b", "/a/b"));
        assert!(!path_matches("/a/b", "/a/bc"));
        assert!(path_matches("/api/*", "/api/users"));
        assert!(path_matches("/api/*", "/api/"));
        assert!(!path_matches("/api/*", "/api"));
        assert!(path_matches("*", "/anything"));
        assert!(path_matches("/api*", "/apix"));
        assert!(path_matches("/api/*/detail", "/api/users/1/detail"));
        assert!(!path_matches("/api/*/detail", "/api/users/1/details"));
        // 前后缀重叠时不应 panic
        assert!(!path_matches("/ab*ab", "/ab"));
        assert!(path_matches("/a*a", "/aa"));
        assert!(!path_matches("/a*a", "/a"));
    }

    #[test]
    fn reason_phrases() {
        assert_eq!(reason_phrase(200), "OK");
        assert_eq!(reason_phrase(201), "Created");
        assert_eq!(reason_phrase(204), "No Content");
        assert_eq!(reason_phrase(302), "Found");
        assert_eq!(reason_phrase(404), "Not Found");
        assert_eq!(reason_phrase(422), "Unprocessable Entity");
        assert_eq!(reason_phrase(503), "Service Unavailable");
        assert_eq!(reason_phrase(418), "OK");
    }

    #[test]
    fn parse_query_decodes_percent_encoding_and_plus() {
        assert_eq!(
            parse_query("name=a%20b&greet=hello+world&flag&bad=%ZZ"),
            vec![
                ("name".to_string(), "a b".to_string()),
                ("greet".to_string(), "hello world".to_string()),
                ("flag".to_string(), String::new()),
                ("bad".to_string(), "%ZZ".to_string()),
            ]
        );
    }

    #[test]
    fn template_rendering_supports_request_placeholders_and_keeps_unknown() {
        let out = render_template(
            "{\"method\":\"{{request.method}}\",\"path\":\"{{ request.path }}\",\"x\":\"{{request.query.x}}\",\"miss\":\"{{request.query.zzz}}\",\"unknown\":\"{{noSuchVar}}\"}",
            "GET",
            "/api/hello",
            "x=1&y=2",
        );
        assert_eq!(
            out,
            "{\"method\":\"GET\",\"path\":\"/api/hello\",\"x\":\"1\",\"miss\":\"{{request.query.zzz}}\",\"unknown\":\"{{noSuchVar}}\"}"
        );
        // 无占位符原样返回
        assert_eq!(render_template("plain body", "GET", "/", ""), "plain body");

        // 内置动态变量：若 Phase C 的 vars::builtin_var 已实现则替换，未实现（占位）时保留原样
        match crate::vars::builtin_var("$timestamp") {
            Some(ts) => {
                let rendered = render_template("ts={{$timestamp}}", "GET", "/", "");
                assert_eq!(rendered, format!("ts={ts}"));
            }
            None => {
                let rendered = render_template("ts={{$timestamp}}", "GET", "/", "");
                assert_eq!(rendered, "ts={{$timestamp}}");
            }
        }
    }

    #[tokio::test]
    async fn mock_server_end_to_end() {
        // 全局单例：只在本测试中启动服务，测试结束确保停止
        let rules = vec![
            MockRule {
                id: "m1".into(),
                project_id: "p1".into(),
                name: "问候".into(),
                method: "GET".into(),
                path: "/api/hello".into(),
                status_code: 200,
                headers: vec![KV::pair("X-Mock", "yes")],
                body: "{\"ok\":true,\"method\":\"{{request.method}}\",\"path\":\"{{request.path}}\",\"x\":\"{{request.query.x}}\"}".into(),
                ..Default::default()
            },
            MockRule {
                id: "m2".into(),
                project_id: "p1".into(),
                name: "纯文本".into(),
                method: "POST".into(),
                path: "/api/text".into(),
                status_code: 201,
                body: "created".into(),
                ..Default::default()
            },
        ];

        let mut started_ok = false;
        let mut last_err = String::new();
        for _ in 0..5 {
            let port = {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let p = l.local_addr().unwrap().port();
                drop(l);
                p
            };
            match start("p1", port, rules.clone()).await {
                Ok(st) => {
                    assert!(st.running);
                    assert_eq!(st.port, port);
                    assert_eq!(st.project_id, "p1");
                    assert_eq!(st.request_count, 0);
                    assert!(st.started_at.is_some());

                    // 命中规则
                    let resp = send_raw(port, "GET /api/hello?x=1 HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
                    assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"), "{resp}");
                    assert!(resp.contains("Content-Type: application/json; charset=utf-8"), "{resp}");
                    assert!(resp.contains("X-Mock: yes"), "{resp}");
                    assert!(resp.contains("Access-Control-Allow-Origin: *"), "{resp}");
                    assert!(resp.contains("Connection: close"), "{resp}");
                    assert!(resp.contains("Content-Length: "), "{resp}");
                    assert!(resp.ends_with("{\"ok\":true,\"method\":\"GET\",\"path\":\"/api/hello\",\"x\":\"1\"}"), "{resp}");

                    // 纯文本规则（201 Created / text/plain）
                    let resp2 = send_raw(port, "POST /api/text HTTP/1.1\r\nHost: localhost\r\nContent-Length: 3\r\n\r\nhi!").await;
                    assert!(resp2.starts_with("HTTP/1.1 201 Created\r\n"), "{resp2}");
                    assert!(resp2.contains("Content-Type: text/plain; charset=utf-8"), "{resp2}");
                    assert!(resp2.ends_with("\r\n\r\ncreated"), "{resp2}");

                    // 未命中 → 404 JSON
                    let resp3 = send_raw(port, "GET /nope HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
                    assert!(resp3.starts_with("HTTP/1.1 404 Not Found\r\n"), "{resp3}");
                    assert!(resp3.contains("Content-Type: application/json; charset=utf-8"), "{resp3}");
                    assert!(resp3.contains("\"matched\":false"), "{resp3}");
                    assert!(resp3.contains("未匹配到 Mock 规则：GET /nope"), "{resp3}");

                    // 状态与日志（最新在前）
                    let st = status().unwrap();
                    assert!(st.running);
                    assert_eq!(st.request_count, 3);
                    let entries = logs(10).unwrap();
                    assert_eq!(entries.len(), 3);
                    assert_eq!(entries[0].method, "GET");
                    assert_eq!(entries[0].path, "/nope");
                    assert_eq!(entries[0].status, 404);
                    assert_eq!(entries[0].matched_rule, "");
                    assert_eq!(entries[1].path, "/api/text");
                    assert_eq!(entries[1].status, 201);
                    assert_eq!(entries[1].matched_rule, "纯文本");
                    assert_eq!(entries[2].path, "/api/hello");
                    assert_eq!(entries[2].query, "x=1");
                    assert_eq!(entries[2].status, 200);
                    assert_eq!(entries[2].matched_rule, "问候");
                    assert_eq!(logs(2).unwrap().len(), 2);
                    assert_eq!(logs(0).unwrap().len(), 1); // limit clamp 到 1

                    // 运行中刷新规则：新增规则即时生效
                    let mut extra = rule("m3", "GET", "/api/extra");
                    extra.status_code = 204;
                    extra.body = "should-not-be-sent".into();
                    let mut next = rules.clone();
                    next.push(extra);
                    refresh_rules("p1", next);
                    // 等待规则写入可见（同步写锁，无需等待）
                    let resp4 = send_raw(port, "GET /api/extra HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
                    assert!(resp4.starts_with("HTTP/1.1 204 No Content\r\n"), "{resp4}");
                    assert!(resp4.ends_with("\r\n\r\n"), "{resp4}");
                    // 其他项目刷新不影响当前服务
                    refresh_rules("other", Vec::new());
                    let resp5 = send_raw(port, "GET /api/hello HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
                    assert!(resp5.starts_with("HTTP/1.1 200 OK\r\n"), "{resp5}");

                    // stop 后保留上次统计信息
                    let stopped = stop().unwrap();
                    assert!(!stopped.running);
                    assert_eq!(stopped.port, port);
                    assert_eq!(stopped.project_id, "p1");
                    assert_eq!(stopped.request_count, 5);
                    assert!(stopped.started_at.is_some());
                    let st2 = status().unwrap();
                    assert!(!st2.running);
                    // 再次 stop 不报错
                    assert!(!stop().unwrap().running);
                    // 服务停止后连接失败（等待 accept 循环退出并释放监听套接字）
                    let mut refused = false;
                    for _ in 0..20 {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                        let attempt = tokio::time::timeout(
                            Duration::from_millis(300),
                            TcpStream::connect(("127.0.0.1", port)),
                        )
                        .await;
                        match attempt {
                            Ok(Ok(_)) => continue,
                            _ => {
                                refused = true;
                                break;
                            }
                        }
                    }
                    assert!(refused, "停止后不应还能连接");

                    // 同端口重启可用（start 内部先停旧服务并重置统计）
                    let restarted = start("p1", port, rules.clone()).await.unwrap();
                    assert!(restarted.running);
                    assert_eq!(restarted.port, port);
                    assert_eq!(restarted.request_count, 0);
                    let resp6 = send_raw(port, "GET /api/hello HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
                    assert!(resp6.starts_with("HTTP/1.1 200 OK\r\n"), "{resp6}");
                    assert!(!stop().unwrap().running);
                    started_ok = true;
                    break;
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
        }
        assert!(started_ok, "无法启动 Mock 服务：{last_err}");
    }

    async fn send_raw(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
        let mut buf = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut buf))
            .await
            .expect("读取 Mock 响应超时")
            .unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[tokio::test]
    async fn start_validates_port_and_project() {
        // 只做参数校验（在触碰全局运行态之前返回），可与端到端测试并行
        let err = start("p1", 0, Vec::new()).await.unwrap_err();
        assert!(err.to_string().contains("端口"), "{err}");
        let err = start("  ", 18080, Vec::new()).await.unwrap_err();
        assert!(err.to_string().contains("项目"), "{err}");
    }

    #[test]
    fn smart_generation_keeps_fixed_enum_and_increments_sequence() {
        let rule = MockRule {
            id: "r1".into(),
            project_id: "p1".into(),
            name: "订单流水".into(),
            body: r#"{"code":0,"data":{"orderId":"","status":"","channel":"","amount":0,"createdAt":0,"items":[{"itemNo":"","title":""}]}}"#.into(),
            gen_mode: "smart".into(),
            gen_rules: vec![
                GenRule { path: "data.orderId".into(), mode: "sequence".into(), prefix: "ORD".into(), start: 1001.0, step: 1.0, ..Default::default() },
                GenRule { path: "data.status".into(), mode: "enum".into(), values: vec!["PAID".into(), "WAIT_PAY".into()], ..Default::default() },
                GenRule { path: "data.channel".into(), mode: "fixed".into(), value: "APP".into(), ..Default::default() },
                GenRule { path: "data.amount".into(), mode: "randomInt".into(), min: 1.0, max: 3.0, ..Default::default() },
                GenRule { path: "data.createdAt".into(), mode: "now".into(), format: "s".into(), ..Default::default() },
                GenRule { path: "data.items[*].itemNo".into(), mode: "sequence".into(), prefix: "ITEM-".into(), start: 1.0, ..Default::default() },
                GenRule { path: "data.items[*].title".into(), mode: "faker".into(), value: "word".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        clear_rule_sequences("r1");
        let a = render_rule_body(&rule, "GET", "/api/order", "", &[], "");
        let b = render_rule_body(&rule, "GET", "/api/order", "", &[], "");
        let va: serde_json::Value = serde_json::from_str(&a).unwrap();
        let vb: serde_json::Value = serde_json::from_str(&b).unwrap();
        assert_eq!(va["data"]["orderId"], "ORD1001");
        assert_eq!(vb["data"]["orderId"], "ORD1002");
        // 固定字段与枚举：channel 永远不变，status 只能落在枚举内
        assert_eq!(va["data"]["channel"], "APP");
        assert_eq!(vb["data"]["channel"], "APP");
        let s = va["data"]["status"].as_str().unwrap();
        assert!(s == "PAID" || s == "WAIT_PAY", "{s}");
        assert!(va["data"]["amount"].is_i64());
        assert!(va["data"]["createdAt"].as_i64().unwrap() > 1_600_000_000);
        // 数组通配：每个元素独立递增
        assert_eq!(va["data"]["items"][0]["itemNo"], "ITEM-1");
        assert!(va["data"]["items"][0]["title"].is_string());
        // 预览连续生成且不消耗真实序列
        let preview = preview_rule(&rule, 3);
        assert_eq!(preview.len(), 3);
        assert!(preview[0].contains("ORD1003"), "{}", preview[0]);
        // 预览后真实序列保持不变：下一次实际渲染仍是 1003
        let c = render_rule_body(&rule, "GET", "/api/order", "", &[], "");
        assert!(c.contains("ORD1003"), "{c}");
        clear_rule_sequences("r1");
    }

    #[test]
    fn script_generation_supports_faker_seq_and_request_context() {
        let rule = MockRule {
            id: "r2".into(),
            project_id: "p1".into(),
            body: String::new(),
            gen_mode: "script".into(),
            script: r#"
var no = seq('r2-no', 500, 2);
return {
  orderNo: 'S' + no,
  status: (request.query && request.query.paid === '1') ? 'PAID' : 'NEW',
  user: faker('name'),
  method: request.method,
  fixed: 'X'
};
"#
            .into(),
            ..Default::default()
        };
        clear_rule_sequences("r2");
        let out1 = render_rule_body(&rule, "POST", "/api/order", "paid=1", &[], "");
        let out2 = render_rule_body(&rule, "POST", "/api/order", "", &[], "");
        let v1: serde_json::Value = serde_json::from_str(&out1).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&out2).unwrap();
        assert_eq!(v1["orderNo"], "S500");
        assert_eq!(v2["orderNo"], "S502");
        assert_eq!(v1["status"], "PAID");
        assert_eq!(v2["status"], "NEW");
        assert_eq!(v1["fixed"], "X");
        assert_eq!(v1["method"], "POST");
        assert!(v1["user"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "{v1}");
        clear_rule_sequences("r2");
    }
}
