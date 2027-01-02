//! Phase D: 测试用例、断言评估与变量提取规则。
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db;
use crate::error::{PulseError, PulseResult};
use crate::models::{ApiSpec, AuthConfig, KV};

fn default_true() -> bool {
    true
}

fn default_category() -> String {
    "正向".to_string()
}

pub const DEFAULT_CASE_CATEGORY: &str = "正向";

/// 用例对接口请求的覆盖片段；空字符串 / 空数组表示不覆盖。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestOverride {
    pub method: String,
    pub url: String,
    /// 用例级前置 URL 覆盖（非空时优先于接口默认与环境/通道路由）
    pub base_url_override: String,
    pub headers: Vec<KV>,
    pub params: Vec<KV>,
    pub body_type: String,
    pub body: String,
    pub body_raw_lang: String,
    pub auth: Option<AuthConfig>,
}

/// 一条断言。kind: status | statusRange | header | jsonPath | duration | text | regex；
/// operator: eq | ne | contains | notContains | exists | notExists | lt | gt | gte | lte | match。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Assertion {
    pub id: String,
    pub kind: String,
    /// 目标：header 名 / JSON 路径（$.a.b[0]）/ 正则 / 文本；status / duration 时可为空
    pub target: String,
    pub operator: String,
    pub expected: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 变量提取规则。kind: jsonPath | regex | header | status；scope: env | global | temp。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtractRule {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub variable: String,
    pub scope: String,
    /// 正则替换模板（如 $1 或 Bearer $1）或 JSON 数组结果的下标（支持负数倒数取值）
    #[serde(default)]
    pub template: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssertionResult {
    pub assertion_id: String,
    pub kind: String,
    pub passed: bool,
    pub message: String,
    pub actual: String,
    pub expected: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractResult {
    pub variable: String,
    pub value: String,
    pub scope: String,
    pub ok: bool,
    pub message: String,
}

/// 用例参数变体：一组命名的入参覆盖（渠道变量、Query、Header、Body），运行时作为独立测试项执行。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaseVariant {
    pub id: String,
    pub name: String,
    /// 变体级渠道（为空则继承用例 channel）
    pub channel: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 临时变量覆盖（注入最高优先级 temp_vars，可直接驱动 {{var}} 形式的 Body/URL/Header）
    pub vars: Vec<KV>,
    /// Query 参数覆盖（同名 key 替换 URL 中已有参数，其余追加）
    pub params: Vec<KV>,
    /// 请求头覆盖（按 key 忽略大小写合并，不丢弃未覆盖的请求头）
    pub headers: Vec<KV>,
    /// 非空时整体替换请求体
    pub body: String,
    pub note: String,
}

impl Default for CaseVariant {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            channel: String::new(),
            enabled: true,
            vars: Vec::new(),
            params: Vec::new(),
            headers: Vec::new(),
            body: String::new(),
            note: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TestCase {
    pub id: String,
    pub project_id: String,
    pub interface_id: String,
    pub name: String,
    pub group_name: String,
    /// 兼容字段：首标签镜像（v9 起多标签存 tags；保存时由 tags[0] 派生）
    pub channel: String,
    /// 用例分组 / 分类（默认「正向」，内置 正向/负向/边界值/安全性/其他，也支持自定义文本）
    #[serde(default = "default_category")]
    pub category: String,
    /// 用例多标签（如 比亚迪、吉利、长城汽车），列表与批量运行均可按标签筛选
    #[serde(default)]
    pub tags: Vec<String>,
    /// 参数变体列表：非空且有启用项时，批量运行按变体展开为独立测试项
    pub variants: Vec<CaseVariant>,
    pub note: String,
    pub request_override: RequestOverride,
    pub assertions: Vec<Assertion>,
    pub extracts: Vec<ExtractRule>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for TestCase {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            interface_id: String::new(),
            name: String::new(),
            group_name: String::new(),
            channel: String::new(),
            category: default_category(),
            tags: Vec::new(),
            variants: Vec::new(),
            note: String::new(),
            request_override: RequestOverride::default(),
            assertions: Vec::new(),
            extracts: Vec::new(),
            enabled: true,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

/// 将参数变体合并到请求负载：headers/params 增量覆盖（保留其余项），body 非空替换，vars 由调用方注入 temp_vars。
pub fn apply_variant_to_payload(v: &CaseVariant, payload: &mut crate::models::RequestPayload) {
    for kv in v.headers.iter().filter(|k| k.enabled && !k.key.trim().is_empty()) {
        let key = kv.key.trim();
        if let Some(hit) = payload.headers.iter_mut().find(|h| h.key.trim().eq_ignore_ascii_case(key)) {
            hit.value = kv.value.clone();
            hit.enabled = true;
        } else {
            payload.headers.push(KV {
                key: key.to_string(),
                value: kv.value.clone(),
                description: kv.description.clone(),
                enabled: true,
                secret: kv.secret,
            });
        }
    }
    let param_kvs: Vec<KV> = v.params.iter().filter(|k| k.enabled && !k.key.trim().is_empty()).cloned().collect();
    if !param_kvs.is_empty() {
        payload.url = merge_url_query_params(&payload.url, &param_kvs);
    }
    if !v.body.trim().is_empty() {
        payload.body = v.body.clone();
        if payload.body_type.trim().is_empty() || payload.body_type == "none" {
            let t = v.body.trim_start();
            payload.body_type = if t.starts_with('{') || t.starts_with('[') { "json".into() } else { "raw".into() };
            if payload.body_type == "json" {
                payload.body_raw_lang = "json".into();
            }
        }
    }
}

/// 合并 URL 上的 query 参数：同名 key 替换为变体值（保持位置），其余追加，保留 #fragment 与模板变量原样。
pub fn merge_url_query_params(url: &str, overrides: &[KV]) -> String {
    let (without_frag, frag) = match url.find('#') {
        Some(i) => (&url[..i], &url[i..]),
        None => (url, ""),
    };
    let (base, existing_qs) = match without_frag.find('?') {
        Some(i) => (&without_frag[..i], &without_frag[i + 1..]),
        None => (without_frag, ""),
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    if !existing_qs.is_empty() {
        for seg in existing_qs.split('&') {
            if seg.is_empty() {
                continue;
            }
            match seg.split_once('=') {
                Some((k, val)) => pairs.push((k.to_string(), format!("{k}={val}"))),
                None => pairs.push((seg.to_string(), seg.to_string())),
            }
        }
    }
    for kv in overrides {
        let k = kv.key.trim();
        let item = if kv.value.trim().is_empty() {
            k.to_string()
        } else {
            format!("{k}={}", kv.value.trim())
        };
        if let Some(slot) = pairs.iter_mut().find(|(pk, _)| pk.trim() == k) {
            slot.1 = item;
        } else {
            pairs.push((k.to_string(), item));
        }
    }
    if pairs.is_empty() {
        return format!("{base}{frag}");
    }
    let qs: Vec<&str> = pairs.iter().map(|(_, raw)| raw.as_str()).collect();
    format!("{base}?{}{frag}", qs.join("&"))
}

// ===================== CRUD =====================

const CASE_COLUMNS: &str = "id, project_id, interface_id, name, group_name, note, request_override, assertions, extracts, enabled, sort_order, created_at, updated_at, channel, variants, category, tags";

fn row_to_case(row: &rusqlite::Row<'_>) -> rusqlite::Result<TestCase> {
    let override_raw: String = row.get(6)?;
    let assertions_raw: String = row.get(7)?;
    let extracts_raw: String = row.get(8)?;
    let enabled: i64 = row.get(9)?;
    Ok(TestCase {
        id: row.get(0)?,
        project_id: row.get(1)?,
        interface_id: row.get(2)?,
        name: row.get(3)?,
        group_name: row.get(4)?,
        note: row.get(5)?,
        request_override: serde_json::from_str(&override_raw).unwrap_or_default(),
        assertions: serde_json::from_str(&assertions_raw).unwrap_or_default(),
        extracts: serde_json::from_str(&extracts_raw).unwrap_or_default(),
        enabled: enabled != 0,
        sort_order: row.get(10)?,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        channel: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
        variants: serde_json::from_str(&row.get::<_, Option<String>>(14)?.unwrap_or_default()).unwrap_or_default(),
        category: {
            let c: String = row.get::<_, Option<String>>(15)?.unwrap_or_default().trim().to_string();
            if c.is_empty() { default_category() } else { c }
        },
        tags: {
            let raw = row.get::<_, Option<String>>(16)?.unwrap_or_default();
            let mut list: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
            if list.is_empty() {
                let ch: String = row.get::<_, Option<String>>(13)?.unwrap_or_default().trim().to_string();
                if !ch.is_empty() { list.push(ch); }
            }
            list
        },
    })
}

pub fn list_cases(conn: &Connection, interface_id: &str) -> PulseResult<Vec<TestCase>> {
    let sql = format!("SELECT {CASE_COLUMNS} FROM cases WHERE interface_id = ?1 ORDER BY sort_order ASC, created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![interface_id], row_to_case)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// 项目内全部用例（按接口、排序号排列），供场景编排选择步骤。
pub fn list_cases_by_project(conn: &Connection, project_id: &str) -> PulseResult<Vec<TestCase>> {
    let sql = format!("SELECT {CASE_COLUMNS} FROM cases WHERE project_id = ?1 ORDER BY interface_id ASC, sort_order ASC, created_at ASC, id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![project_id], row_to_case)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_case(conn: &Connection, id: &str) -> PulseResult<TestCase> {
    let sql = format!("SELECT {CASE_COLUMNS} FROM cases WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_case)
        .map_err(|_| PulseError::NotFound(format!("用例 {id}")))
}

pub fn save_case(conn: &Connection, mut case: TestCase, now: i64) -> PulseResult<TestCase> {
    let name = case.name.trim().to_string();
    if name.is_empty() {
        return Err(PulseError::BadInput("用例名称不能为空".into()));
    }
    if name.chars().count() > 120 {
        return Err(PulseError::BadInput("用例名称不能超过 120 个字符".into()));
    }
    let interface_id = case.interface_id.trim().to_string();
    if interface_id.is_empty() {
        return Err(PulseError::BadInput("用例必须关联一个接口".into()));
    }
    let spec = db::get_interface(conn, &interface_id)?;

    case.id = case.id.trim().to_string();
    if case.id.is_empty() {
        case.id = uuid::Uuid::new_v4().to_string();
    }
    let existing_created: Option<i64> = conn
        .query_row("SELECT created_at FROM cases WHERE id = ?1", params![case.id], |r| r.get(0))
        .optional()?;
    case.created_at = existing_created.unwrap_or(now);
    case.updated_at = now;
    case.project_id = spec.project_id;
    case.name = name;
    case.interface_id = interface_id;
    case.group_name = case.group_name.trim().to_string();
    case.category = {
        let c: String = case.category.trim().chars().take(40).collect();
        if c.is_empty() { default_category() } else { c }
    };
    let legacy_ch = case.channel.trim().to_string();
    if case.tags.is_empty() && !legacy_ch.is_empty() {
        case.tags.push(legacy_ch);
    }
    let mut clean_tags: Vec<String> = Vec::new();
    for t in &case.tags {
        let t: String = t.trim().chars().take(40).collect();
        if !t.is_empty() && !clean_tags.contains(&t) {
            clean_tags.push(t);
        }
    }
    if clean_tags.len() > 30 {
        clean_tags.truncate(30);
    }
    case.tags = clean_tags;
    case.channel = case.tags.first().cloned().unwrap_or_default();
    for (i, v) in case.variants.iter_mut().enumerate() {
        v.name = v.name.trim().to_string();
        if v.name.is_empty() {
            v.name = format!("参数组 {}", i + 1);
        }
        v.channel = v.channel.trim().to_string();
        if v.id.trim().is_empty() {
            v.id = uuid::Uuid::new_v4().to_string();
        }
    }
    case.note = case.note.trim().to_string();
    if case.sort_order <= 0 {
        let max: i64 = conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM cases WHERE interface_id = ?1 AND id <> ?2",
            params![case.interface_id, case.id],
            |r| r.get(0),
        )?;
        case.sort_order = max + 1;
    }
    let override_json = serde_json::to_string(&case.request_override).map_err(|e| PulseError::Json(e.to_string()))?;
    let assertions_json = serde_json::to_string(&case.assertions).map_err(|e| PulseError::Json(e.to_string()))?;
    let extracts_json = serde_json::to_string(&case.extracts).map_err(|e| PulseError::Json(e.to_string()))?;
    let tags_json = serde_json::to_string(&case.tags).map_err(|e| PulseError::Json(e.to_string()))?;
    conn.execute(
        "INSERT INTO cases (id, project_id, interface_id, name, group_name, note, request_override, assertions, extracts, enabled, sort_order, created_at, updated_at, channel, variants, category, tags)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
         ON CONFLICT(id) DO UPDATE SET
           project_id = excluded.project_id,
           interface_id = excluded.interface_id,
           name = excluded.name,
           group_name = excluded.group_name,
           note = excluded.note,
           request_override = excluded.request_override,
           assertions = excluded.assertions,
           extracts = excluded.extracts,
           enabled = excluded.enabled,
           sort_order = excluded.sort_order,
           created_at = excluded.created_at,
           updated_at = excluded.updated_at,
           channel = excluded.channel,
           variants = excluded.variants,
           category = excluded.category,
           tags = excluded.tags",
        params![
            case.id,
            case.project_id,
            case.interface_id,
            case.name,
            case.group_name,
            case.note,
            override_json,
            assertions_json,
            extracts_json,
            if case.enabled { 1i64 } else { 0i64 },
            case.sort_order,
            case.created_at,
            case.updated_at,
            case.channel,
            serde_json::to_string(&case.variants).unwrap_or_else(|_| "[]".into()),
            case.category,
            tags_json,
        ],
    )?;
    Ok(case)
}

pub fn delete_case(conn: &Connection, id: &str) -> PulseResult<()> {
    conn.execute("DELETE FROM cases WHERE id = ?1", params![id])?;
    Ok(())
}

// ===================== 断言引擎 =====================

fn result(a: &Assertion, passed: bool, message: String, actual: String) -> AssertionResult {
    AssertionResult {
        assertion_id: a.id.clone(),
        kind: a.kind.clone(),
        passed,
        message,
        actual,
        expected: a.expected.clone(),
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

fn op_label(op: &str) -> &'static str {
    match op.trim().to_ascii_lowercase().as_str() {
        "" | "eq" => "等于",
        "ne" => "不等于",
        "contains" => "包含",
        "notcontains" => "不包含",
        "match" | "regex" => "匹配",
        "notmatch" | "notregex" => "不匹配正则",
        "lt" => "小于",
        "gt" => "大于",
        "gte" => "大于等于",
        "lte" => "小于等于",
        "in" => "属于集合",
        "notin" => "不属于集合",
        "empty" | "isempty" => "为空",
        "notempty" | "isnotempty" => "不为空",
        _ => "",
    }
}

/// 解析集合期望值：支持 JSON 数组 `["a","b"]` 或逗号/中文逗号/顿号分隔 `a,b` / `a，b`。
fn parse_expected_set(raw: &str) -> Result<Vec<String>, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("集合期望值不能为空（可填逗号分隔值或 JSON 数组，如 [200, 201]）".into());
    }
    if t.starts_with('[') {
        let arr: Vec<Value> = serde_json::from_str::<Vec<Value>>(t).map_err(|e| format!("集合 JSON 数组格式无效：{e}"))?;
        let out: Vec<String> = arr.iter().map(stringify_json).filter(|s| !s.is_empty()).collect();
        return Ok(out);
    }
    let sep = if t.contains(',') { ',' } else if t.contains('，') { '，' } else { '、' };
    Ok(t.split(sep).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
}

fn eq_value(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    // 用户输入带引号的 JSON 字符串（如 "0000"）时，按去掉外层引号后的文本比较
    if let Ok(Value::String(unq)) = serde_json::from_str::<Value>(expected.trim()) {
        if actual == unq {
            return true;
        }
    }
    false
}

/// 通用比较：eq/ne/contains/notContains/match/notMatch/in/notIn/empty/notEmpty/lt/gt/gte/lte。
fn compare(op: &str, actual: &str, expected: &str) -> Result<bool, String> {
    let op_l = op.trim().to_ascii_lowercase();
    match op_l.as_str() {
        "" | "eq" => Ok(eq_value(actual, expected)),
        "ne" => Ok(!eq_value(actual, expected)),
        "contains" => Ok(actual.contains(expected)),
        "notcontains" => Ok(!actual.contains(expected)),
        "match" | "regex" => {
            let re = Regex::new(expected).map_err(|e| format!("正则表达式无效：{e}"))?;
            Ok(re.is_match(actual))
        }
        "notmatch" | "notregex" => {
            let re = Regex::new(expected).map_err(|e| format!("正则表达式无效：{e}"))?;
            Ok(!re.is_match(actual))
        }
        "in" | "notin" => {
            let set = parse_expected_set(expected)?;
            let found = set.iter().any(|item| eq_value(actual, item));
            Ok(if op_l == "in" { found } else { !found })
        }
        "empty" | "isempty" => Ok(actual.trim().is_empty()),
        "notempty" | "isnotempty" => Ok(!actual.trim().is_empty()),
        "lt" | "gt" | "gte" | "lte" => {
            let a: f64 = actual.trim().parse().map_err(|_| format!("实际值不是有效数字：{actual}"))?;
            let e: f64 = expected.trim().parse().map_err(|_| format!("期望值不是有效数字：{expected}"))?;
            Ok(match op_l.as_str() {
                "lt" => a < e,
                "gt" => a > e,
                "gte" => a >= e,
                _ => a <= e,
            })
        }
        other => Err(format!("不支持的运算符：{other}")),
    }
}

fn eval_compare(a: &Assertion, label: &str, actual: &str) -> AssertionResult {
    let op = a.operator.trim();
    let op_l = op.to_ascii_lowercase();
    let expected = a.expected.trim();
    match compare(op, actual, expected) {
        Ok(passed) => {
            let msg = if matches!(op_l.as_str(), "empty" | "isempty" | "notempty" | "isnotempty") {
                if passed {
                    format!("{label}（{}）", op_label(op))
                } else if op_l.contains("not") {
                    format!("{label}应不为空，实际为空")
                } else {
                    format!("{label}应为空，实际为 {actual}")
                }
            } else if matches!(op_l.as_str(), "in" | "notin") {
                let ol = op_label(op);
                if passed {
                    format!("{label}的值{ol} [{}]", expected)
                } else {
                    format!("{label}的值应{ol} [{}]，实际为 {actual}", expected)
                }
            } else {
                let ol = op_label(op);
                if passed {
                    format!("{label}{ol} {expected}")
                } else {
                    format!("{label}应{ol} {expected}，实际为 {actual}")
                }
            };
            result(a, passed, msg, actual.to_string())
        }
        Err(msg) => result(a, false, msg, actual.to_string()),
    }
}

fn eval_status(a: &Assertion, status: u16) -> AssertionResult {
    let actual = status.to_string();
    let exp_raw = a.expected.trim();
    let mut op = a.operator.trim().to_ascii_lowercase();
    if op.is_empty() {
        op = "eq".to_string();
    }
    match op.as_str() {
        "in" | "notin" => {
            let mut set: Vec<i64> = Vec::new();
            for part in exp_raw.split(',') {
                let p = part.trim();
                if p.is_empty() {
                    continue;
                }
                match p.parse::<i64>() {
                    Ok(v) => set.push(v),
                    Err(_) => return result(a, false, format!("断言期望值不是有效的状态码集合：{exp_raw}"), actual),
                }
            }
            if set.is_empty() {
                return result(a, false, format!("断言期望值不是有效的状态码集合：{exp_raw}"), actual);
            }
            let found = set.contains(&(status as i64));
            let passed = if op == "notin" { !found } else { found };
            let ol = op_label(&op);
            let msg = if passed {
                format!("状态码 {status} 符合「{ol} [{exp_raw}]」")
            } else {
                format!("状态码应{ol} [{exp_raw}]，实际为 {status}")
            };
            result(a, passed, msg, actual)
        }
        "eq" | "ne" | "lt" | "gt" | "gte" | "lte" => {
            let exp: i64 = match exp_raw.parse() {
                Ok(v) => v,
                Err(_) => return result(a, false, format!("断言期望值不是有效数字：{exp_raw}"), actual),
            };
            let s = status as i64;
            let passed = match op.as_str() {
                "eq" => s == exp,
                "ne" => s != exp,
                "lt" => s < exp,
                "gt" => s > exp,
                "gte" => s >= exp,
                _ => s <= exp,
            };
            let ol = op_label(&op);
            let msg = if passed {
                format!("状态码{ol} {exp}")
            } else {
                format!("状态码应{ol} {exp}，实际为 {status}")
            };
            result(a, passed, msg, actual)
        }
        other => result(a, false, format!("不支持的状态码运算符：{other}"), actual),
    }
}

fn parse_status_range(raw: &str) -> Option<(i64, i64)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let sep = if s.contains('-') { '-' } else if s.contains(',') { ',' } else { return None };
    let (a, b) = s.split_once(sep)?;
    let lo = a.trim().parse::<i64>().ok()?;
    let hi = b.trim().parse::<i64>().ok()?;
    Some((lo.min(hi), lo.max(hi)))
}

fn eval_status_range(a: &Assertion, status: u16) -> AssertionResult {
    let actual = status.to_string();
    let raw = if a.expected.trim().is_empty() { a.target.trim() } else { a.expected.trim() };
    let Some((lo, hi)) = parse_status_range(raw) else {
        return result(a, false, format!("状态码范围格式无效：{raw}（应为 200-299 或 200,299）"), actual);
    };
    let s = status as i64;
    let passed = s >= lo && s <= hi;
    let msg = if passed {
        format!("状态码 {status} 在范围 {raw} 内")
    } else {
        format!("状态码应在范围 {raw} 内，实际为 {status}")
    };
    result(a, passed, msg, actual)
}

fn eval_header(a: &Assertion, headers: &[KV]) -> AssertionResult {
    let target = a.target.trim();
    if target.is_empty() {
        return result(a, false, "响应头断言缺少目标头名称".into(), String::new());
    }
    let value = headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(target))
        .map(|h| h.value.as_str());
    let op = a.operator.trim().to_ascii_lowercase();
    match op.as_str() {
        "exists" => {
            let passed = value.is_some();
            let actual = value.unwrap_or("").to_string();
            let msg = if passed {
                format!("响应头 {target} 存在")
            } else {
                format!("缺少响应头 {target}")
            };
            result(a, passed, msg, actual)
        }
        "notexists" => {
            let passed = value.is_none();
            let actual = value.unwrap_or("").to_string();
            let msg = if passed {
                format!("响应头 {target} 不存在")
            } else {
                format!("响应头 {target} 不应存在，实际为 {actual}")
            };
            result(a, passed, msg, actual)
        }
        "empty" | "isempty" => {
            let passed = value.map(|v| v.trim().is_empty()).unwrap_or(true);
            let msg = if passed { format!("响应头 {target} 为空") } else { format!("响应头 {target} 应不为空") };
            result(a, passed, msg, value.unwrap_or("").to_string())
        }
        "notempty" | "isnotempty" => {
            let passed = value.map(|v| !v.trim().is_empty()).unwrap_or(false);
            let msg = if passed { format!("响应头 {target} 不为空") } else { format!("响应头 {target} 缺失或为空") };
            result(a, passed, msg, value.unwrap_or("").to_string())
        }
        "" | "eq" | "ne" | "contains" | "notcontains" | "match" | "regex" | "notmatch" | "in" | "notin" => match value {
            None if matches!(op.as_str(), "notin") => {
                let set = parse_expected_set(a.expected.trim());
                match set {
                    Ok(set) => result(a, true, format!("响应头 {target} 不存在，不属于集合 [{set:?}]"), String::new()),
                    Err(m) => result(a, false, m, String::new()),
                }
            }
            None => result(a, false, format!("缺少响应头 {target}"), String::new()),
            Some(v) => eval_compare(a, &format!("响应头 {target} 的值"), v),
        },
        other => result(a, false, format!("不支持的响应头运算符：{other}"), value.unwrap_or("").to_string()),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum PathSeg {
    Key(String),
    Index(isize),
    Wildcard,
}

fn parse_json_path(path: &str) -> Result<Vec<PathSeg>, String> {
    let p = path.trim();
    let invalid = || format!("JSON 路径格式无效：{path}");
    if p.is_empty() {
        return Err(invalid());
    }
    let mut chars = p.chars().peekable();
    let mut segs: Vec<PathSeg> = Vec::new();
    if chars.peek() == Some(&'$') {
        chars.next();
    }
    while let Some(&c) = chars.peek() {
        match c {
            '.' => {
                chars.next();
                let mut key = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch == '.' || ch == '[' {
                        break;
                    }
                    key.push(ch);
                    chars.next();
                }
                if key.is_empty() {
                    return Err(invalid());
                }
                if key == "*" {
                    segs.push(PathSeg::Wildcard);
                } else {
                    segs.push(PathSeg::Key(key));
                }
            }
            '[' => {
                chars.next();
                let mut inner = String::new();
                let mut closed = false;
                while let Some(ch) = chars.next() {
                    if ch == ']' {
                        closed = true;
                        break;
                    }
                    inner.push(ch);
                }
                if !closed {
                    return Err(invalid());
                }
                let t = inner.trim();
                if t == "*" {
                    segs.push(PathSeg::Wildcard);
                } else if t.len() >= 2
                    && ((t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')))
                {
                    segs.push(PathSeg::Key(t[1..t.len() - 1].to_string()));
                } else if let Ok(idx) = t.parse::<isize>() {
                    segs.push(PathSeg::Index(idx));
                } else if !t.is_empty() {
                    segs.push(PathSeg::Key(t.to_string()));
                } else {
                    return Err(invalid());
                }
            }
            _ => {
                let mut key = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch == '.' || ch == '[' {
                        break;
                    }
                    key.push(ch);
                    chars.next();
                }
                if key.is_empty() {
                    return Err(invalid());
                }
                segs.push(PathSeg::Key(key));
            }
        }
    }
    Ok(segs)
}

fn resolve_json_path<'a>(root: &'a Value, segs: &[PathSeg]) -> Vec<&'a Value> {
    let mut current: Vec<&Value> = vec![root];
    for seg in segs {
        let mut next: Vec<&Value> = Vec::new();
        for v in current {
            match seg {
                PathSeg::Key(k) => {
                    if let Value::Object(map) = v {
                        if let Some(child) = map.get(k) {
                            next.push(child);
                        }
                    }
                }
                PathSeg::Index(i) => {
                    if let Value::Array(arr) = v {
                        let real = if *i < 0 { arr.len() as isize + *i } else { *i };
                        if real >= 0 {
                            if let Some(child) = arr.get(real as usize) {
                                next.push(child);
                            }
                        }
                    }
                }
                PathSeg::Wildcard => match v {
                    Value::Array(arr) => next.extend(arr.iter()),
                    Value::Object(map) => next.extend(map.values()),
                    _ => {}
                },
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
}

fn stringify_json(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn is_json_value_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        _ => false,
    }
}

fn eval_json_path(a: &Assertion, body_text: &str) -> AssertionResult {
    let root: Value = match serde_json::from_str(body_text) {
        Ok(v) => v,
        Err(_) => return result(a, false, "响应体不是合法 JSON".into(), String::new()),
    };
    let target = a.target.trim();
    let segs = match parse_json_path(target) {
        Ok(s) => s,
        Err(msg) => return result(a, false, msg, String::new()),
    };
    let values = resolve_json_path(&root, &segs);
    let op = a.operator.trim().to_ascii_lowercase();
    let first = values.first().map(|v| stringify_json(v)).unwrap_or_default();
    match op.as_str() {
        "exists" => {
            let passed = !values.is_empty();
            let msg = if passed { format!("JSON 路径 {target} 存在") } else { format!("JSON 路径 {target} 不存在") };
            result(a, passed, msg, first)
        }
        "notexists" => {
            let passed = values.is_empty();
            let msg = if passed { format!("JSON 路径 {target} 不存在") } else { format!("JSON 路径 {target} 应不存在，实际为 {first}") };
            result(a, passed, msg, first)
        }
        "empty" | "isempty" => {
            if values.is_empty() {
                return result(a, false, format!("JSON 路径 {target} 不存在，无法判定为空"), String::new());
            }
            let passed = values.iter().all(|v| is_json_value_empty(v));
            let msg = if passed { format!("JSON 路径 {target} 的值为空") } else { format!("JSON 路径 {target} 应为空值（null / 空串 / 空数组 / 空对象），实际为 {}", truncate_chars(&first, 200)) };
            result(a, passed, msg, first)
        }
        "notempty" | "isnotempty" => {
            let passed = !values.is_empty() && values.iter().all(|v| !is_json_value_empty(v));
            let msg = if passed {
                format!("JSON 路径 {target} 的值不为空")
            } else {
                format!("JSON 路径 {target} 的值应为非空，实际为 {}", if values.is_empty() { "（不存在）".into() } else { truncate_chars(&first, 200) })
            };
            result(a, passed, msg, first)
        }
        "" | "eq" | "ne" | "contains" | "notcontains" | "match" | "regex" | "notmatch" | "in" | "notin" | "lt" | "gt" | "gte" | "lte" => {
            if values.is_empty() {
                if op == "notin" {
                    return result(a, true, format!("JSON 路径 {target} 不存在，不属于指定集合"), first);
                }
                return result(a, false, format!("JSON 路径 {target} 不存在"), String::new());
            }
            let expected = a.expected.as_str();
            let mut outcomes: Vec<bool> = Vec::with_capacity(values.len());
            for v in &values {
                match compare(&op, &stringify_json(v), expected) {
                    Ok(b) => outcomes.push(b),
                    Err(msg) => return result(a, false, msg, first),
                }
            }
            let need_all = matches!(op.as_str(), "ne" | "notcontains" | "notin" | "notmatch");
            let passed = if need_all {
                outcomes.iter().all(|b| *b)
            } else {
                outcomes.iter().any(|b| *b)
            };
            let matched = values
                .iter()
                .zip(outcomes.iter())
                .find(|(_, b)| **b)
                .map(|(v, _)| stringify_json(v));
            let actual = if passed { matched.unwrap_or(first.clone()) } else { first.clone() };
            let ol = op_label(&op);
            let msg = if matches!(op.as_str(), "in" | "notin") {
                if passed { format!("JSON 路径 {target} 的值{ol} [{expected}]") } else { format!("JSON 路径 {target} 的值应{ol} [{expected}]，实际为 {actual}") }
            } else if passed {
                format!("JSON 路径 {target} 的值{ol} {}", expected.trim())
            } else {
                format!("JSON 路径 {target} 的值应{ol} {}，实际为 {actual}", expected.trim())
            };
            result(a, passed, msg, actual)
        }
        other => result(a, false, format!("不支持的 JSON 路径运算符：{other}"), first),
    }
}

fn eval_duration(a: &Assertion, total_ms: f64) -> AssertionResult {
    let actual = format!("{total_ms:.1}");
    let mut op = a.operator.trim().to_ascii_lowercase();
    if op.is_empty() {
        op = "eq".to_string();
    }
    let exp: f64 = match a.expected.trim().parse() {
        Ok(v) => v,
        Err(_) => return result(a, false, format!("耗时断言期望值不是有效数字：{}", a.expected), actual),
    };
    let passed = match op.as_str() {
        "eq" => (total_ms - exp).abs() < 0.05,
        "ne" => (total_ms - exp).abs() >= 0.05,
        "lt" => total_ms < exp,
        "gt" => total_ms > exp,
        "gte" => total_ms >= exp,
        "lte" => total_ms <= exp,
        other => return result(a, false, format!("不支持的耗时运算符：{other}"), actual),
    };
    let ol = op_label(&op);
    let msg = if passed {
        format!("耗时 {actual} ms{ol} {exp} ms")
    } else {
        format!("耗时应{ol} {exp} ms，实际为 {actual} ms")
    };
    result(a, passed, msg, actual)
}

fn eval_text(a: &Assertion, body_text: &str) -> AssertionResult {
    let op = a.operator.trim().to_ascii_lowercase();
    let actual_display = truncate_chars(body_text, 300);
    match op.as_str() {
        "exists" => {
            let passed = !body_text.is_empty();
            let msg = if passed { "响应体不为空".into() } else { "响应体为空".into() };
            result(a, passed, msg, actual_display)
        }
        "notexists" => {
            let passed = body_text.is_empty();
            let msg = if passed { "响应体为空".into() } else { "响应体不应为空".into() };
            result(a, passed, msg, actual_display)
        }
        _ => match compare(&op, body_text, &a.expected) {
            Ok(passed) => {
                let ol = op_label(&op);
                let msg = if passed {
                    format!("响应体{ol} {}", a.expected.trim())
                } else {
                    format!("响应体应{ol} {}，实际为 {actual_display}", a.expected.trim())
                };
                result(a, passed, msg, actual_display)
            }
            Err(msg) => result(a, false, msg, actual_display),
        },
    }
}

fn eval_regex(a: &Assertion, body_text: &str) -> AssertionResult {
    let pattern = a.target.trim();
    let op = a.operator.trim().to_ascii_lowercase();
    let negate = match op.as_str() {
        "" | "match" | "regex" => false,
        "notmatch" => true,
        other => return result(a, false, format!("不支持的正则运算符：{other}"), String::new()),
    };
    if pattern.is_empty() {
        return result(a, false, "正则表达式不能为空".into(), String::new());
    }
    let re = match Regex::new(pattern) {
        Ok(r) => r,
        Err(e) => return result(a, false, format!("正则表达式无效：{e}"), String::new()),
    };
    let m = re.find(body_text);
    let passed = if negate { m.is_none() } else { m.is_some() };
    let actual = m.map(|m| truncate_chars(m.as_str(), 300)).unwrap_or_default();
    let msg = if negate {
        if passed {
            format!("响应体不匹配正则 {pattern}")
        } else {
            format!("响应体不应匹配正则 {pattern}，实际匹配到 {actual}")
        }
    } else if passed {
        format!("响应体匹配正则 {pattern}")
    } else {
        format!("响应体不匹配正则 {pattern}")
    };
    result(a, passed, msg, actual)
}

/// 从响应头（优先 Set-Cookie）中解析指定 Cookie 名的值，支持合并的 Set-Cookie 头。
pub fn extract_cookie_value(headers: &[KV], cookie_name: &str) -> Option<String> {
    let name = cookie_name.trim();
    if name.is_empty() {
        return None;
    }
    let re = Regex::new(&format!(r"(?:^|,\s*){}\s*=\s*([^;]*)", regex::escape(name))).ok()?;
    for h in headers.iter().filter(|h| h.key.eq_ignore_ascii_case("set-cookie")) {
        if let Some(c) = re.captures(&h.value) {
            return c.get(1).map(|m| m.as_str().trim().to_string());
        }
    }
    None
}

fn eval_cookie(a: &Assertion, headers: &[KV]) -> AssertionResult {
    let target = a.target.trim();
    if target.is_empty() {
        return result(a, false, "Cookie 断言缺少 Cookie 名称".into(), String::new());
    }
    let value = extract_cookie_value(headers, target);
    let op = a.operator.trim().to_ascii_lowercase();
    match op.as_str() {
        "exists" => {
            let passed = value.is_some();
            let msg = if passed { format!("Cookie {target} 存在") } else { format!("响应中缺少 Cookie {target}") };
            result(a, passed, msg, value.unwrap_or_default())
        }
        "notexists" => {
            let passed = value.is_none();
            let msg = if passed { format!("Cookie {target} 不存在") } else { format!("Cookie {target} 不应存在") };
            result(a, passed, msg, value.unwrap_or_default())
        }
        _ => match value {
            Some(v) => eval_compare(a, &format!("Cookie {target} 的值"), &v),
            None => result(a, false, format!("未找到 Cookie {target}"), String::new()),
        },
    }
}

#[derive(Debug, Clone)]
pub struct ContractSpec {
    pub schema_json: String,
    pub label: String,
    pub expected_status: i64,
}

/// 由响应示例报文反推 JSON Schema（当参考响应未显式保存 schemaJson 时兜底使用）。
pub fn infer_schema_value(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let props: serde_json::Map<String, Value> = m.iter().map(|(k, val)| (k.clone(), infer_schema_value(val))).collect();
            let req: Vec<Value> = m.keys().map(|k| Value::String(k.clone())).collect();
            serde_json::json!({ "type": "object", "properties": props, "required": req })
        }
        Value::Array(arr) => {
            let item = arr.first().map(infer_schema_value).unwrap_or_else(|| serde_json::json!({}));
            serde_json::json!({ "type": "array", "items": item })
        }
        Value::String(_) => serde_json::json!({ "type": "string" }),
        Value::Bool(_) => serde_json::json!({ "type": "boolean" }),
        Value::Number(n) if n.is_i64() || n.is_u64() => serde_json::json!({ "type": "integer" }),
        Value::Number(_) => serde_json::json!({ "type": "number" }),
        Value::Null => serde_json::json!({ "type": "null" }),
    }
}

fn eval_schema(a: &Assertion, status: u16, body_text: &str, spec: Option<&ContractSpec>) -> AssertionResult {
    let expected_disp = match spec {
        Some(cs) if cs.expected_status > 0 => cs.expected_status.to_string(),
        _ => "接口状态码".to_string(),
    };
    let Some(cs) = spec else {
        return AssertionResult {
            assertion_id: a.id.clone(),
            kind: a.kind.clone(),
            passed: false,
            message: "未找到可用的参考响应契约：请先在接口「响应」中添加参考响应，或在断言中指定目标响应".into(),
            actual: status.to_string(),
            expected: expected_disp,
        };
    };
    if cs.expected_status > 0 && cs.expected_status != status as i64 {
        return AssertionResult {
            assertion_id: a.id.clone(),
            kind: a.kind.clone(),
            passed: false,
            message: format!("契约「{}」要求状态码 {}，实际为 {}", cs.label, cs.expected_status, status),
            actual: status.to_string(),
            expected: cs.expected_status.to_string(),
        };
    }
    if cs.schema_json.trim().is_empty() {
        return AssertionResult {
            assertion_id: a.id.clone(),
            kind: a.kind.clone(),
            passed: true,
            message: format!("状态码符合契约「{}」（该参考响应未配置字段结构）", cs.label),
            actual: status.to_string(),
            expected: expected_disp,
        };
    }
    match crate::schema_check::validate_text(&cs.schema_json, body_text) {
        Ok(r) if r.ok => AssertionResult {
            assertion_id: a.id.clone(),
            kind: a.kind.clone(),
            passed: true,
            message: format!("状态码与响应结构均符合契约「{}」", cs.label),
            actual: "结构匹配".into(),
            expected: cs.label.clone(),
        },
        Ok(r) => {
            let total = r.issues.len();
            let mut parts: Vec<String> = r.issues.iter().take(3).map(|iss| format!("{} {}", iss.path, iss.message)).collect();
            if total > 3 || r.truncated {
                parts.push(format!("等 {} 处不一致", if r.truncated { format!("{}+", total) } else { total.to_string() }));
            }
            AssertionResult {
                assertion_id: a.id.clone(),
                kind: a.kind.clone(),
                passed: false,
                message: format!("不符合契约「{}」：{}", cs.label, parts.join("；")),
                actual: truncate_chars(body_text, 300),
                expected: cs.label.clone(),
            }
        }
        Err(e) => AssertionResult {
            assertion_id: a.id.clone(),
            kind: a.kind.clone(),
            passed: false,
            message: format!("契约校验出错：{e}"),
            actual: truncate_chars(body_text, 300),
            expected: cs.label.clone(),
        },
    }
}

pub fn evaluate_assertions(
    assertions: &[Assertion],
    status: u16,
    headers: &[KV],
    body_text: &str,
    content_type: &str,
    total_ms: f64,
    contract_specs: &std::collections::HashMap<String, ContractSpec>,
) -> Vec<AssertionResult> {
    let _ = content_type;
    let mut out = Vec::new();
    for a in assertions.iter().filter(|a| a.enabled) {
        let kind_trim = a.kind.trim();
        let res = match kind_trim.to_ascii_lowercase().as_str() {
            "status" => eval_status(a, status),
            "statusrange" | "status_range" => eval_status_range(a, status),
            "header" => eval_header(a, headers),
            "cookie" => eval_cookie(a, headers),
            "jsonpath" | "json_path" => eval_json_path(a, body_text),
            "duration" => eval_duration(a, total_ms),
            "text" => eval_text(a, body_text),
            "regex" => eval_regex(a, body_text),
            "schema" | "contract" => eval_schema(a, status, body_text, contract_specs.get(&a.id)),
            _ => result(a, false, format!("不支持的断言类型：{}", a.kind), String::new()),
        };
        out.push(res);
    }
    out
}

// ===================== 变量提取 =====================

fn normalize_scope(scope: &str) -> String {
    match scope.trim() {
        "env" => "env".into(),
        "global" => "global".into(),
        _ => "temp".into(),
    }
}

pub fn compute_extracts(
    extracts: &[ExtractRule],
    status: u16,
    headers: &[KV],
    body_text: &str,
) -> (Vec<ExtractResult>, Vec<(String, String, String)>) {
    let mut results: Vec<ExtractResult> = Vec::new();
    let mut successes: Vec<(String, String, String)> = Vec::new();
    for rule in extracts.iter().filter(|r| r.enabled) {
        let variable = rule.variable.trim().to_string();
        let scope = normalize_scope(&rule.scope);
        if variable.is_empty() {
            results.push(ExtractResult {
                variable: String::new(),
                value: String::new(),
                scope,
                ok: false,
                message: "变量名不能为空".into(),
            });
            continue;
        }
        let kind = rule.kind.trim().to_ascii_lowercase();
        let outcome: Result<String, String> = match kind.as_str() {
            "jsonpath" | "json_path" => match serde_json::from_str::<Value>(body_text) {
                Err(_) => Err("响应体不是合法 JSON".into()),
                Ok(root) => match parse_json_path(rule.target.trim()) {
                    Err(m) => Err(m),
                    Ok(segs) => match resolve_json_path(&root, &segs).first() {
                        Some(v) => {
                            let tpl = rule.template.trim();
                            if let (Value::Array(arr), Ok(idx)) = (v, tpl.parse::<isize>()) {
                                let real = if idx < 0 { arr.len() as isize + idx } else { idx };
                                if real < 0 {
                                    Err(format!("数组下标 {idx} 超出范围（长度 {}）", arr.len()))
                                } else {
                                    match arr.get(real as usize) {
                                        Some(el) => Ok(stringify_json(el)),
                                        None => Err(format!("数组下标 {idx} 超出范围（长度 {}）", arr.len())),
                                    }
                                }
                            } else {
                                Ok(stringify_json(v))
                            }
                        }
                        None => Err(format!("JSON 路径 {} 未取到值", rule.target.trim())),
                    },
                },
            },
            "regex" => {
                let pattern = rule.target.trim();
                if pattern.is_empty() {
                    Err("正则表达式不能为空".into())
                } else {
                    match Regex::new(pattern) {
                        Err(e) => Err(format!("正则表达式无效：{e}")),
                        Ok(re) => match re.captures(body_text) {
                            None => Err("正则未匹配到内容".into()),
                            Some(caps) => {
                                let tpl = rule.template.trim();
                                if !tpl.is_empty() {
                                    let mut out = String::new();
                                    caps.expand(tpl, &mut out);
                                    Ok(out)
                                } else {
                                    Ok(caps
                                        .get(1)
                                        .or_else(|| caps.get(0))
                                        .map(|m| m.as_str().to_string())
                                        .unwrap_or_default())
                                }
                            }
                        },
                    }
                }
            }
            "header" => {
                let target = rule.target.trim();
                if target.is_empty() {
                    Err("响应头名称不能为空".into())
                } else {
                    match headers.iter().find(|h| h.key.eq_ignore_ascii_case(target)) {
                        Some(h) => Ok(h.value.clone()),
                        None => Err(format!("未找到响应头 {target}")),
                    }
                }
            }
            "cookie" => {
                let target = rule.target.trim();
                if target.is_empty() {
                    Err("Cookie 名称不能为空".into())
                } else {
                    extract_cookie_value(headers, target).ok_or_else(|| format!("未找到 Cookie {target}"))
                }
            }
            "status" => Ok(status.to_string()),
            other => Err(format!("不支持的提取类型：{other}")),
        };
        match outcome {
            Ok(value) => {
                results.push(ExtractResult {
                    variable: variable.clone(),
                    value: value.clone(),
                    scope: scope.clone(),
                    ok: true,
                    message: format!("已提取变量 {variable}"),
                });
                successes.push((variable, value, scope));
            }
            Err(message) => results.push(ExtractResult { variable, value: String::new(), scope, ok: false, message }),
        }
    }
    (results, successes)
}

// ===================== 从接口同步参数到用例（保留已填值） =====================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncCaseOptions {
    pub sync_url: bool,
    pub sync_method: bool,
    pub sync_params: bool,
    pub sync_headers: bool,
    pub sync_body: bool,
    pub prune_missing: bool,
}

impl Default for SyncCaseOptions {
    fn default() -> Self {
        Self {
            sync_url: true,
            sync_method: false,
            sync_params: true,
            sync_headers: true,
            sync_body: true,
            prune_missing: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncCaseSummary {
    pub added_params: usize,
    pub removed_params: usize,
    pub kept_param_values: usize,
    pub added_headers: usize,
    pub removed_headers: usize,
    pub added_body_fields: usize,
    pub updated_url: bool,
    pub updated_method: bool,
}

fn parse_url_query(url: &str) -> Vec<KV> {
    let no_frag = url.split('#').next().unwrap_or(url);
    let Some((_, q)) = no_frag.split_once('?') else { return Vec::new(); };
    if q.trim().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<KV> = Vec::new();
    for seg in q.split('&') {
        if seg.is_empty() {
            continue;
        }
        let (k, v) = seg.split_once('=').unwrap_or((seg, ""));
        let key = k.trim().to_string();
        if key.is_empty() {
            continue;
        }
        if let Some(hit) = out.iter_mut().find(|x| x.key == key) {
            hit.value = v.to_string();
        } else {
            out.push(KV { key, value: v.to_string(), description: String::new(), enabled: true, secret: false });
        }
    }
    out
}

fn replace_url_query(url: &str, params: &[KV]) -> String {
    let (without_frag, frag) = match url.find('#') {
        Some(i) => (&url[..i], &url[i..]),
        None => (url, ""),
    };
    let base = without_frag.split('?').next().unwrap_or(without_frag);
    let pairs: Vec<String> = params
        .iter()
        .filter(|k| k.enabled && !k.key.trim().is_empty())
        .map(|k| {
            if k.value.is_empty() {
                k.key.trim().to_string()
            } else {
                format!("{}={}", k.key.trim(), k.value)
            }
        })
        .collect();
    if pairs.is_empty() {
        format!("{base}{frag}")
    } else {
        format!("{base}?{}{frag}", pairs.join("&"))
    }
}

fn merge_kv_keep_values(iface_items: &[KV], case_items: &[KV], prune: bool, added: &mut usize, removed: &mut usize, kept: &mut usize, case_insensitive: bool) -> Vec<KV> {
    let find_in_case = |key: &str| -> Option<&KV> {
        case_items.iter().find(|c| {
            if case_insensitive { c.key.trim().eq_ignore_ascii_case(key.trim()) } else { c.key.trim() == key.trim() }
        })
    };
    let mut out: Vec<KV> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for ik in iface_items.iter().filter(|k| !k.key.trim().is_empty()) {
        let norm = if case_insensitive { ik.key.trim().to_ascii_lowercase() } else { ik.key.trim().to_string() };
        if seen.contains(&norm) {
            continue;
        }
        seen.push(norm);
        if let Some(ck) = find_in_case(&ik.key) {
            let mut row = ck.clone();
            row.key = ik.key.clone();
            out.push(row);
            *kept += 1;
        } else {
            out.push(ik.clone());
            *added += 1;
        }
    }
    if !prune {
        for ck in case_items.iter().filter(|k| !k.key.trim().is_empty()) {
            let norm = if case_insensitive { ck.key.trim().to_ascii_lowercase() } else { ck.key.trim().to_string() };
            if !seen.contains(&norm) {
                out.push(ck.clone());
                seen.push(norm);
            }
        }
    } else {
        for ck in case_items.iter().filter(|k| !k.key.trim().is_empty()) {
            let norm = if case_insensitive { ck.key.trim().to_ascii_lowercase() } else { ck.key.trim().to_string() };
            if !seen.contains(&norm) {
                *removed += 1;
            }
        }
    }
    out
}

fn skeleton_from_schema(schema: &Value) -> Value {
    if let Some(ex) = schema.get("example").or_else(|| schema.get("default")) {
        if !ex.is_null() {
            return ex.clone();
        }
    }
    let ty = schema.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if ty == "object" || schema.get("properties").is_some() {
        let mut map = serde_json::Map::new();
        if let Some(props) = schema.get("properties").and_then(|p| p.as_object()) {
            for (k, sub) in props {
                map.insert(k.clone(), skeleton_from_schema(sub));
            }
        }
        return Value::Object(map);
    }
    if ty == "array" || schema.get("items").is_some() {
        let item = schema.get("items").map(skeleton_from_schema).unwrap_or(Value::Null);
        return Value::Array(vec![item]);
    }
    match ty {
        "string" => Value::String(String::new()),
        "integer" | "number" => serde_json::json!(0),
        "boolean" => Value::Bool(false),
        _ => Value::Null,
    }
}

/// 用 base 补齐 current 中缺失的字段（新增 key），保留 current 所有已存在的值；prune 时移除 current 里 base 已删除的 key。
fn merge_json_keep_values(base: &Value, current: &Value, prune: bool, added: &mut usize) -> Value {
    match (base, current) {
        (Value::Object(bm), Value::Object(cm)) => {
            let mut out = serde_json::Map::new();
            for (k, bv) in bm {
                if let Some(cv) = cm.get(k) {
                    out.insert(k.clone(), merge_json_keep_values(bv, cv, prune, added));
                } else {
                    out.insert(k.clone(), bv.clone());
                    *added += 1;
                }
            }
            if !prune {
                for (k, cv) in cm {
                    if !bm.contains_key(k) {
                        out.insert(k.clone(), cv.clone());
                    }
                }
            }
            Value::Object(out)
        }
        _ => current.clone(),
    }
}

/// 将接口的路径 / Query / Header / JSON Body 结构同步到用例覆盖项中：同步参数名与新增字段，保留用例已填的参数值。
pub fn sync_case_from_spec(case: &mut TestCase, spec: &ApiSpec, opts: &SyncCaseOptions) -> PulseResult<SyncCaseSummary> {
    let mut sum = SyncCaseSummary::default();
    let mut ov = case.request_override.clone();
    // 先用同步前的用例状态算出「用例当前参数基线」（URL query + ov.params 覆盖），避免被同步写入覆盖
    let orig_base_url = if ov.url.trim().is_empty() { spec.url.as_str() } else { ov.url.as_str() }.to_string();
    let mut pre_sync_case_params = parse_url_query(&orig_base_url);
    for kv in ov.params.iter().filter(|k| !k.key.trim().is_empty()) {
        if let Some(hit) = pre_sync_case_params.iter_mut().find(|x| x.key == kv.key.trim()) {
            hit.value = kv.value.clone();
            hit.enabled = kv.enabled;
        } else {
            pre_sync_case_params.push(kv.clone());
        }
    }

    if opts.sync_url {
        ov.url = spec.url.clone();
        sum.updated_url = true;
    }
    if opts.sync_method {
        ov.method = spec.method.trim().to_uppercase();
        sum.updated_method = true;
    }

    if opts.sync_params {
        let mut iface_params = parse_url_query(&spec.url);
        for kv in spec.params.iter().filter(|k| k.enabled && !k.key.trim().is_empty()) {
            if let Some(hit) = iface_params.iter_mut().find(|x| x.key == kv.key.trim()) {
                if !kv.value.is_empty() {
                    hit.value = kv.value.clone();
                }
            } else {
                iface_params.push(kv.clone());
            }
        }
        for dp in spec.design_params.query.iter().filter(|k| k.enabled && !k.key.trim().is_empty()) {
            if !iface_params.iter().any(|x| x.key == dp.key.trim()) {
                iface_params.push(KV { key: dp.key.trim().to_string(), value: dp.example.clone(), description: dp.description.clone(), enabled: true, secret: false });
            }
        }

        let cur_params = pre_sync_case_params.clone();
        let merged = merge_kv_keep_values(&iface_params, &cur_params, opts.prune_missing, &mut sum.added_params, &mut sum.removed_params, &mut sum.kept_param_values, false);
        let target_url = if opts.sync_url { spec.url.as_str() } else { orig_base_url.as_str() };
        ov.url = replace_url_query(target_url, &merged);
        ov.params = merged;
    }

    if opts.sync_headers {
        let mut iface_headers: Vec<KV> = spec.headers.clone();
        for dh in spec.design_params.headers.iter().filter(|k| k.enabled && !k.key.trim().is_empty()) {
            if !iface_headers.iter().any(|x| x.key.trim().eq_ignore_ascii_case(dh.key.trim())) {
                iface_headers.push(KV { key: dh.key.trim().to_string(), value: dh.example.clone(), description: dh.description.clone(), enabled: true, secret: false });
            }
        }
        let cur_headers = if ov.headers.is_empty() { spec.headers.clone() } else { ov.headers.clone() };
        let mut ah = 0;
        let mut rh = 0;
        let mut kh = 0;
        ov.headers = merge_kv_keep_values(&iface_headers, &cur_headers, opts.prune_missing, &mut ah, &mut rh, &mut kh, true);
        sum.added_headers = ah;
        sum.removed_headers = rh;
    }

    if opts.sync_body {
        let mut added_fields = 0usize;
        let mut iface_val = if spec.body.trim().is_empty() { None } else { serde_json::from_str::<Value>(&spec.body).ok() };
        if !spec.design_params.body_schema.trim().is_empty() {
            if let Ok(schema) = serde_json::from_str::<Value>(&spec.design_params.body_schema) {
                let sk = skeleton_from_schema(&schema);
                iface_val = Some(match iface_val {
                    Some(existing) => merge_json_keep_values(&sk, &existing, false, &mut added_fields),
                    None => sk,
                });
            }
        }
        if let Some(iv) = iface_val.filter(|v| v.is_object() || v.is_array()) {
            let cur_raw = if ov.body.trim().is_empty() { spec.body.as_str() } else { ov.body.as_str() };
            let cur_val: Value = if cur_raw.trim().is_empty() {
                if iv.is_array() { Value::Array(Vec::new()) } else { Value::Object(serde_json::Map::new()) }
            } else {
                serde_json::from_str(cur_raw).map_err(|e| PulseError::BadInput(format!("当前用例 Body 不是合法 JSON（{e}），无法合并字段；请先修正 Body 或取消勾选 Body 同步")))?
            };
            added_fields = 0;
            let merged = merge_json_keep_values(&iv, &cur_val, opts.prune_missing, &mut added_fields);
            ov.body = serde_json::to_string_pretty(&merged).unwrap_or_else(|_| "{}".into());
            ov.body_type = if spec.body_type.trim().is_empty() || spec.body_type == "none" { "json".into() } else { spec.body_type.clone() };
            if ov.body_type == "json" {
                ov.body_raw_lang = "json".into();
            }
            sum.added_body_fields = added_fields;
        } else if ov.body.trim().is_empty() && !spec.body.trim().is_empty() {
            ov.body = spec.body.clone();
            if ov.body_type.trim().is_empty() {
                ov.body_type = spec.body_type.clone();
            }
        }
    }

    case.request_override = ov;
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ApiSpec, Project};

    fn setup() -> Connection {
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
        let mut spec = ApiSpec {
            design_params: Default::default(),
            id: "i1".into(),
            project_id: "p1".into(),
            folder_id: None,
            name: "登录接口".into(),
            method: "POST".into(),
            url: "https://example.com/login".into(),
            params: vec![],
            headers: vec![],
            auth: AuthConfig::default(),
            body_type: "json".into(),
            body: "{}".into(),
            body_raw_lang: "json".into(),
            body_fields: vec![],
            body_file: String::new(),
            graphql_variables: String::new(),
            description: String::new(),
            req_timeout_ms: None,
            req_follow_redirects: None,
            req_ssl_verify: None,
            status: String::new(),
            tags: vec![],
            owner: String::new(),
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_interface(&conn, &mut spec).unwrap();
        conn
    }

    fn a(kind: &str, target: &str, op: &str, expected: &str) -> Assertion {
        Assertion {
            id: format!("id-{kind}"),
            kind: kind.into(),
            target: target.into(),
            operator: op.into(),
            expected: expected.into(),
            enabled: true,
        }
    }

    fn eval_one(assertion: Assertion, status: u16, headers: &[KV], body: &str, total_ms: f64) -> AssertionResult {
        let mut out = evaluate_assertions(&[assertion], status, headers, body, "application/json", total_ms, &std::collections::HashMap::new());
        assert_eq!(out.len(), 1);
        out.remove(0)
    }

    fn hdr(key: &str, value: &str) -> KV {
        KV::pair(key, value)
    }

    #[test]
    fn case_crud_roundtrip_and_validation() {
        let conn = setup();

        // 空名称 / 超长名称 / 不存在的接口
        let mut c = TestCase { interface_id: "i1".into(), ..Default::default() };
        let err = save_case(&conn, c.clone(), 100).unwrap_err();
        assert!(err.to_string().contains("用例名称不能为空"), "{err}");
        c.name = "x".repeat(121);
        let err = save_case(&conn, c.clone(), 100).unwrap_err();
        assert!(err.to_string().contains("120"), "{err}");
        c.name = "正常名称".into();
        c.interface_id = "ghost".into();
        let err = save_case(&conn, c.clone(), 100).unwrap_err();
        assert!(matches!(err, PulseError::NotFound(_)), "{err}");

        // 新增：id 生成、project 强制取接口、sort_order 自增、JSON 列往返
        let mut first = TestCase {
            interface_id: "i1".into(),
            name: "  用户名密码正确  ".into(),
            group_name: " 登录 ".into(),
            note: " 备注 ".into(),
            request_override: RequestOverride {
                method: "POST".into(),
                url: "https://example.com/login?x=1".into(),
                base_url_override: String::new(),
                headers: vec![hdr("X-Test", "1")],
                params: vec![hdr("a", "b")],
                body_type: "json".into(),
                body: r#"{"u":"a"}"#.into(),
                body_raw_lang: "json".into(),
                auth: Some(AuthConfig { kind: "bearer".into(), token: "t".into(), ..Default::default() }),
            },
            assertions: vec![a("status", "", "eq", "200"), a("jsonPath", "$.id", "exists", "")],
            extracts: vec![ExtractRule {
                id: "e1".into(),
                kind: "jsonPath".into(),
                target: "$.id".into(),
                variable: "uid".into(),
                scope: "env".into(),
                template: String::new(),
                enabled: true,
            }],
            enabled: true,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
            ..Default::default()
        };
        first.project_id = "evil-project".into();
        let saved1 = save_case(&conn, first, 1_000).unwrap();
        assert!(!saved1.id.is_empty());
        assert_eq!(saved1.project_id, "p1");
        assert_eq!(saved1.name, "用户名密码正确");
        assert_eq!(saved1.group_name, "登录");
        assert_eq!(saved1.note, "备注");
        assert_eq!(saved1.sort_order, 1);
        assert_eq!(saved1.created_at, 1_000);
        assert_eq!(saved1.updated_at, 1_000);

        let loaded = get_case(&conn, &saved1.id).unwrap();
        assert_eq!(loaded.request_override.method, "POST");
        assert_eq!(loaded.request_override.headers.len(), 1);
        assert_eq!(loaded.request_override.auth.as_ref().unwrap().kind, "bearer");
        assert_eq!(loaded.assertions.len(), 2);
        assert_eq!(loaded.extracts[0].variable, "uid");
        assert!(loaded.enabled);

        // 数据库里存的是 JSON 对象/数组文本
        let raw_override: String = conn
            .query_row("SELECT request_override FROM cases WHERE id = ?1", params![saved1.id], |r| r.get(0))
            .unwrap();
        assert!(raw_override.trim_start().starts_with('{'), "{raw_override}");
        let raw_assertions: String = conn
            .query_row("SELECT assertions FROM cases WHERE id = ?1", params![saved1.id], |r| r.get(0))
            .unwrap();
        assert!(raw_assertions.trim_start().starts_with('['), "{raw_assertions}");

        // 第二条用例 sort_order = 2
        let second = TestCase { interface_id: "i1".into(), name: "第二条".into(), ..Default::default() };
        let saved2 = save_case(&conn, second, 2_000).unwrap();
        assert_eq!(saved2.sort_order, 2);

        // 更新保留 created_at，显式 sort_order 生效
        let mut edit = saved1.clone();
        edit.name = "改名".into();
        edit.sort_order = 9;
        let updated = save_case(&conn, edit, 3_000).unwrap();
        assert_eq!(updated.id, saved1.id);
        assert_eq!(updated.created_at, 1_000);
        assert_eq!(updated.updated_at, 3_000);
        assert_eq!(updated.sort_order, 9);

        // 列表按 sort_order, created_at 排序
        let list = list_cases(&conn, "i1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, saved2.id);
        assert_eq!(list[1].id, saved1.id);

        // 删除
        delete_case(&conn, &saved2.id).unwrap();
        assert!(list_cases(&conn, "i1").unwrap().len() == 1);
        delete_case(&conn, &saved2.id).unwrap(); // 幂等
        assert!(matches!(get_case(&conn, &saved2.id).unwrap_err(), PulseError::NotFound(_)));
    }

    #[test]
    fn status_assertion_operators() {
        assert!(eval_one(a("status", "", "eq", "200"), 200, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "eq", "201"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "", "200"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "ne", "404"), 200, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "ne", "200"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "lt", "300"), 200, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "lt", "200"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "gt", "199"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "gte", "200"), 200, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "gte", "201"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "lte", "200"), 200, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "lte", "199"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("status", "", "in", "200,201,204"), 201, &[], "", 1.0).passed);
        assert!(!eval_one(a("status", "", "in", "200,204"), 201, &[], "", 1.0).passed);

        // 非法输入
        let r = eval_one(a("status", "", "eq", "abc"), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("不是有效数字"), "{}", r.message);
        let r = eval_one(a("status", "", "in", "200,xx"), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("状态码集合"), "{}", r.message);
        let r = eval_one(a("status", "", "in", " , "), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("状态码集合"), "{}", r.message);
        let r = eval_one(a("status", "", "between", "200"), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("不支持的状态码运算符"), "{}", r.message);

        // 结果字段
        let r = eval_one(a("status", "", "eq", "201"), 200, &[], "", 1.0);
        assert_eq!(r.assertion_id, "id-status");
        assert_eq!(r.kind, "status");
        assert_eq!(r.actual, "200");
        assert_eq!(r.expected, "201");
        assert!(r.message.contains("201") && r.message.contains("200"), "{}", r.message);

        // disabled 跳过；保持输入顺序
        let mut disabled = a("status", "", "eq", "999");
        disabled.enabled = false;
        let out = evaluate_assertions(
            &[a("status", "", "eq", "200"), disabled, a("status", "", "eq", "404")],
            200,
            &[],
            "",
            "application/json",
            1.0,
            &std::collections::HashMap::new(),
        );
        assert_eq!(out.len(), 2);
        assert!(out[0].passed);
        assert!(!out[1].passed);
    }

    #[test]
    fn status_range_assertions() {
        assert!(eval_one(a("statusRange", "", "", "200-299"), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("statusRange", "", "", "200-299"), 299, &[], "", 1.0).passed);
        assert!(!eval_one(a("statusRange", "", "", "200-299"), 404, &[], "", 1.0).passed);
        assert!(eval_one(a("statusRange", "", "", "200,299"), 250, &[], "", 1.0).passed);
        assert!(!eval_one(a("statusRange", "", "", "200,299"), 2500, &[], "", 1.0).passed);
        // 范围写在 target 里
        assert!(eval_one(a("statusRange", "200-204", "", ""), 204, &[], "", 1.0).passed);
        // 顺序颠倒也能用
        assert!(eval_one(a("statusRange", "", "", "299-200"), 250, &[], "", 1.0).passed);

        let r = eval_one(a("statusRange", "", "", "abc"), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("范围格式无效"), "{}", r.message);
        let r = eval_one(a("statusRange", "", "", ""), 200, &[], "", 1.0);
        assert!(!r.passed && r.message.contains("范围格式无效"), "{}", r.message);
        let r = eval_one(a("statusRange", "", "", "200-299"), 404, &[], "", 1.0);
        assert!(r.message.contains("404"), "{}", r.message);
    }

    #[test]
    fn header_assertions() {
        let headers = vec![hdr("Content-Type", "application/json; charset=utf-8"), hdr("X-Trace", "abc-123")];
        assert!(eval_one(a("header", "x-trace", "exists", ""), 200, &headers, "", 1.0).passed);
        assert!(!eval_one(a("header", "X-Missing", "exists", ""), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "X-Missing", "notExists", ""), 200, &headers, "", 1.0).passed);
        assert!(!eval_one(a("header", "x-trace", "notExists", ""), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "X-Trace", "eq", "abc-123"), 200, &headers, "", 1.0).passed);
        assert!(!eval_one(a("header", "X-Trace", "eq", "other"), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "X-Trace", "ne", "other"), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "X-Trace", "contains", "123"), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "X-Trace", "notContains", "zzz"), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "Content-Type", "match", "^application/json"), 200, &headers, "", 1.0).passed);
        assert!(!eval_one(a("header", "Content-Type", "match", "^text/"), 200, &headers, "", 1.0).passed);
        assert!(eval_one(a("header", "x-trace", "", "abc-123"), 200, &headers, "", 1.0).passed);

        // 不存在时比较类断言失败
        let r = eval_one(a("header", "X-Missing", "eq", "1"), 200, &headers, "", 1.0);
        assert!(!r.passed && r.message.contains("缺少响应头"), "{}", r.message);
        // 空目标
        let r = eval_one(a("header", "  ", "exists", ""), 200, &headers, "", 1.0);
        assert!(!r.passed && r.message.contains("缺少目标头名称"), "{}", r.message);
        // 非法正则 / 未知运算符
        let r = eval_one(a("header", "X-Trace", "match", "(["), 200, &headers, "", 1.0);
        assert!(!r.passed && r.message.contains("正则表达式无效"), "{}", r.message);
        let r = eval_one(a("header", "X-Trace", "gt", "1"), 200, &headers, "", 1.0);
        assert!(!r.passed && r.message.contains("不支持"), "{}", r.message);
    }

    #[test]
    fn json_path_assertions() {
        let body = r#"{
            "code": 0,
            "message": "ok",
            "flag": true,
            "user": { "id": 42, "name": "张三", "tags": ["vip", "new"] },
            "items": [
                { "id": 1, "name": "a" },
                { "id": 2, "name": "b" }
            ],
            "meta": { "total": 100, "ratio": 0.5 }
        }"#;

        // 嵌套字段 / 字符串 / 数字 / 布尔
        assert!(eval_one(a("jsonPath", "$.code", "eq", "0"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.message", "eq", "ok"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.flag", "eq", "true"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.user.name", "contains", "张"), 200, &[], body, 1.0).passed);
        // 括号键名与数组索引
        assert!(eval_one(a("jsonPath", "$['user'][\"id\"]", "eq", "42"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.user.tags[1]", "eq", "new"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.items[1].name", "eq", "b"), 200, &[], body, 1.0).passed);
        // 通配符：任意一个匹配即通过
        assert!(eval_one(a("jsonPath", "$.items[*].id", "eq", "2"), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("jsonPath", "$.items[*].id", "eq", "3"), 200, &[], body, 1.0).passed);
        // 对象/数组紧凑 JSON 字符串化
        let r = eval_one(a("jsonPath", "$.user", "contains", "\"name\":\"张三\""), 200, &[], body, 1.0);
        assert!(r.passed, "{}", r.message);
        let r = eval_one(a("jsonPath", "$.user.tags", "eq", "[\"vip\",\"new\"]"), 200, &[], body, 1.0);
        assert!(r.passed, "{}", r.message);
        // 数字比较
        assert!(eval_one(a("jsonPath", "$.meta.total", "gt", "99"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.meta.ratio", "lt", "1"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.meta.total", "gte", "100"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.meta.total", "lte", "100"), 200, &[], body, 1.0).passed);
        // 正则
        assert!(eval_one(a("jsonPath", "$.user.name", "match", "^张"), 200, &[], body, 1.0).passed);
        // exists / notExists
        assert!(eval_one(a("jsonPath", "$.user.id", "exists", ""), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("jsonPath", "$.user.missing", "notExists", ""), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("jsonPath", "$.user.id", "notExists", ""), 200, &[], body, 1.0).passed);
        // 缺失路径
        let r = eval_one(a("jsonPath", "$.user.missing", "exists", ""), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("不存在"), "{}", r.message);
        let r = eval_one(a("jsonPath", "$.user.missing", "eq", "1"), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("不存在"), "{}", r.message);
        let r = eval_one(a("jsonPath", "$.items[9]", "exists", ""), 200, &[], body, 1.0);
        assert!(!r.passed, "{}", r.message);
        // 根
        assert!(eval_one(a("jsonPath", "$", "exists", ""), 200, &[], body, 1.0).passed);
        // 非法 JSON
        let r = eval_one(a("jsonPath", "$.a", "eq", "1"), 200, &[], "<html>not json</html>", 1.0);
        assert!(!r.passed && r.message == "响应体不是合法 JSON", "{}", r.message);
        // 非法路径
        let r = eval_one(a("jsonPath", "$.", "exists", ""), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("JSON 路径格式无效"), "{}", r.message);
        // 实际值展示
        let r = eval_one(a("jsonPath", "$.user.id", "eq", "7"), 200, &[], body, 1.0);
        assert_eq!(r.actual, "42");
        assert_eq!(r.expected, "7");
        // 未知运算符
        let r = eval_one(a("jsonPath", "$.code", "between", "1"), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("不支持的 JSON 路径运算符"), "{}", r.message);
        // ne 应用于通配：所有元素都不等于才通过
        assert!(eval_one(a("jsonPath", "$.items[*].id", "ne", "9"), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("jsonPath", "$.items[*].id", "ne", "2"), 200, &[], body, 1.0).passed);
    }

    #[test]
    fn duration_assertions() {
        assert!(eval_one(a("duration", "", "lt", "100"), 200, &[], "", 12.5).passed);
        assert!(!eval_one(a("duration", "", "lt", "10"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "", "gt", "10"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "", "gte", "12.5"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "", "lte", "12.5"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "", "eq", "12.5"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "", "eq", "12.5"), 200, &[], "", 12.5001).passed); // 0.05ms 容差
        assert!(!eval_one(a("duration", "", "eq", "20"), 200, &[], "", 12.5).passed);
        assert!(eval_one(a("duration", "ignored", "", "12.5"), 200, &[], "", 12.5).passed); // 默认 eq

        let r = eval_one(a("duration", "", "lt", "abc"), 200, &[], "", 12.5);
        assert!(!r.passed && r.message.contains("不是有效数字"), "{}", r.message);
        assert!(eval_one(a("duration", "", "ne", "10"), 200, &[], "", 12.5).passed);
        assert!(!eval_one(a("duration", "", "ne", "12.5"), 200, &[], "", 12.5).passed);
        let r = eval_one(a("duration", "", "lt", "10"), 200, &[], "", 12.5);
        assert_eq!(r.actual, "12.5");
        assert!(r.message.contains("12.5") && r.message.contains("10"), "{}", r.message);
    }

    #[test]
    fn text_and_regex_assertions() {
        let body = "hello world\n{\"ok\":true}";
        assert!(eval_one(a("text", "", "contains", "world"), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("text", "", "contains", "nope"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "notContains", "nope"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "eq", body), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "ne", "other"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "match", "hello\\s+world"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "regex", "^hello"), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("text", "", "exists", ""), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("text", "", "exists", ""), 200, &[], "", 1.0).passed);
        assert!(eval_one(a("text", "", "notExists", ""), 200, &[], "", 1.0).passed);
        let r = eval_one(a("text", "", "match", "(["), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("正则表达式无效"), "{}", r.message);

        // regex 类型
        assert!(eval_one(a("regex", "\\{\"ok\":(true|false)\\}", "", ""), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("regex", "\\{\"ok\":(true|false)\\}", "match", ""), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("regex", "^goodbye", "", ""), 200, &[], body, 1.0).passed);
        assert!(eval_one(a("regex", "^goodbye", "notMatch", ""), 200, &[], body, 1.0).passed);
        assert!(!eval_one(a("regex", "^hello", "notMatch", ""), 200, &[], body, 1.0).passed);
        let r = eval_one(a("regex", "([", "", ""), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("正则表达式无效"), "{}", r.message);
        let r = eval_one(a("regex", "  ", "", ""), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("不能为空"), "{}", r.message);
        let r = eval_one(a("regex", "hello", "nope", ""), 200, &[], body, 1.0);
        assert!(!r.passed && r.message.contains("不支持的正则运算符"), "{}", r.message);
    }

    #[test]
    fn unknown_assertion_kind_fails_with_message() {
        let r = eval_one(a("webSocketFrame", "sid", "exists", ""), 200, &[], "", 1.0);
        assert!(!r.passed);
        assert_eq!(r.message, "不支持的断言类型：webSocketFrame");
        assert_eq!(r.kind, "webSocketFrame");
    }

    #[test]
    fn compute_extracts_all_kinds_and_edge_cases() {
        let headers = vec![hdr("X-Request-Id", "req-abc"), hdr("Content-Type", "application/json")];
        let body = r#"{"data":{"id":123,"token":"tok-xyz","user":{"name":"张三"},"list":[{"v":"first"},{"v":"second"}]}}"#;
        let rules = vec![
            ExtractRule { id: "1".into(), kind: "jsonPath".into(), target: "$.data.id".into(), variable: "uid".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "2".into(), kind: "jsonPath".into(), target: "$.data.list[*].v".into(), variable: "firstV".into(), scope: "temp".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "3".into(), kind: "jsonPath".into(), target: "$.data.user.name".into(), variable: "name".into(), scope: "global".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "4".into(), kind: "regex".into(), target: "tok-([a-z]+)".into(), variable: "tokPart".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "5".into(), kind: "regex".into(), target: "\"id\":\\d+".into(), variable: "whole".into(), scope: "temp".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "6".into(), kind: "header".into(), target: "x-request-id".into(), variable: "rid".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "7".into(), kind: "status".into(), target: "".into(), variable: "code".into(), scope: "weird".into(), enabled: true, template: String::new(), },
        ];
        let (results, successes) = compute_extracts(&rules, 201, &headers, body);
        assert_eq!(results.len(), 7);
        assert_eq!(successes.len(), 7);

        assert!(results[0].ok);
        assert_eq!(results[0].value, "123");
        assert_eq!(results[0].scope, "env");
        assert_eq!(results[0].message, "已提取变量 uid");

        assert_eq!(results[1].value, "first"); // 通配取首个
        assert_eq!(results[1].scope, "temp");
        assert_eq!(results[2].value, "张三");
        assert_eq!(results[2].scope, "global");

        assert_eq!(results[3].value, "xyz"); // 第一个捕获组
        assert_eq!(results[4].value, "\"id\":123"); // 无捕获组取整个匹配
        assert_eq!(results[5].value, "req-abc");
        assert_eq!(results[6].value, "201");
        assert_eq!(results[6].scope, "temp"); // 未知 scope 归为 temp

        assert_eq!(successes[0], ("uid".to_string(), "123".to_string(), "env".to_string()));
        assert_eq!(successes[3], ("tokPart".to_string(), "xyz".to_string(), "env".to_string()));
        assert_eq!(successes[6], ("code".to_string(), "201".to_string(), "temp".to_string()));

        // 失败情形
        let bad_rules = vec![
            ExtractRule { id: "a".into(), kind: "jsonPath".into(), target: "$.data.missing".into(), variable: "m".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "b".into(), kind: "regex".into(), target: "nope-(\\d+)".into(), variable: "n".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "c".into(), kind: "regex".into(), target: "([".into(), variable: "bad".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "d".into(), kind: "header".into(), target: "X-None".into(), variable: "h".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "e".into(), kind: "jsonPath".into(), target: "$.data.id".into(), variable: "  ".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "f".into(), kind: "unknown".into(), target: "x".into(), variable: "u".into(), scope: "env".into(), enabled: true, template: String::new(), },
            ExtractRule { id: "g".into(), kind: "status".into(), target: "".into(), variable: "skip".into(), scope: "env".into(), enabled: false, template: String::new(), },
        ];
        let (results, successes) = compute_extracts(&bad_rules, 200, &headers, body);
        assert_eq!(results.len(), 6); // disabled 的不返回
        assert!(successes.is_empty());
        assert!(!results[0].ok && results[0].value.is_empty() && results[0].message.contains("未取到值"), "{}", results[0].message);
        assert!(!results[1].ok && results[1].message.contains("未匹配到内容"), "{}", results[1].message);
        assert!(!results[2].ok && results[2].message.contains("正则表达式无效"), "{}", results[2].message);
        assert!(!results[3].ok && results[3].message.contains("未找到响应头"), "{}", results[3].message);
        assert!(!results[4].ok && results[4].message.contains("变量名不能为空"), "{}", results[4].message);
        assert!(!results[5].ok && results[5].message.contains("不支持的提取类型"), "{}", results[5].message);

        // 非法 JSON 提取
        let (r2, _) = compute_extracts(&bad_rules[..1], 200, &headers, "not json");
        assert!(!r2[0].ok && r2[0].message == "响应体不是合法 JSON", "{}", r2[0].message);
    }

    #[test]
    fn case_variants_merge_and_persist() {
        let conn = setup();

        let mut c = TestCase { name: "提交订单".into(), interface_id: "i1".into(), channel: "wechat".into(), ..Default::default() };
        c.variants.push(CaseVariant {
            name: "微信渠道-首单".into(),
            channel: "wechat".into(),
            vars: vec![KV::pair("amount", "9.9")],
            params: vec![KV::pair("src", "miniapp")],
            headers: vec![KV::pair("X-Channel", "wechat")],
            body: r#"{"amount":"{{amount}}"}"#.into(),
            ..Default::default()
        });
        let saved = save_case(&conn, c, 10).unwrap();
        assert_eq!(saved.channel, "wechat");
        assert_eq!(saved.variants.len(), 1);
        let loaded = get_case(&conn, &saved.id).unwrap();
        assert_eq!(loaded.variants[0].name, "微信渠道-首单");

        let mut payload: crate::models::RequestPayload = serde_json::from_str(r#"{"method":"POST","url":"http://x/order?src=old&keep=1","bodyType":"none"}"#).unwrap();
        payload.headers = vec![KV::pair("Content-Type", "application/json"), KV::pair("X-Keep", "yes")];
        apply_variant_to_payload(&loaded.variants[0], &mut payload);
        assert_eq!(payload.url, "http://x/order?src=miniapp&keep=1");
        assert!(payload.headers.iter().any(|h| h.key == "X-Keep"));
        assert!(payload.headers.iter().any(|h| h.key == "X-Channel" && h.value == "wechat"));
        assert_eq!(payload.body_type, "json");
    }

    #[test]
    fn tags_and_category_save_normalize_and_mirror_channel() {
        let conn = setup();
        let mut c = TestCase {
            interface_id: "i1".into(),
            name: "比亚迪成功".into(),
            tags: vec![" 比亚迪 ".into(), "吉利".into(), "比亚迪".into(), "".into()],
            category: "  ".into(),
            channel: "legacy".into(),
            ..Default::default()
        };
        let saved = save_case(&conn, c.clone(), 10).unwrap();
        assert_eq!(saved.tags, vec!["比亚迪".to_string(), "吉利".to_string()]);
        assert_eq!(saved.channel, "比亚迪");
        assert_eq!(saved.category, "正向");
        let loaded = get_case(&conn, &saved.id).unwrap();
        assert_eq!(loaded.tags, vec!["比亚迪".to_string(), "吉利".to_string()]);
        // legacy channel only → migrates into tags
        c.tags = vec![];
        c.channel = "长城汽车".into();
        c.category = "负向".into();
        let s2 = save_case(&conn, c, 11).unwrap();
        assert_eq!(s2.tags, vec!["长城汽车".to_string()]);
        assert_eq!(s2.category, "负向");
    }

    #[test]
    fn assertions_notin_empty_cookie_and_negative_index() {
        // notin + in JSON array syntax
        let a1 = Assertion { id: "1".into(), kind: "jsonPath".into(), target: "$.channel".into(), operator: "in".into(), expected: "[\"BYD\", \"GEELY\"]".into(), enabled: true };
        assert!(eval_one(a1.clone(), 200, &[], r#"{"channel":"BYD"}"#, 10.0).passed);
        assert!(!eval_one(a1, 200, &[], r#"{"channel":"H5"}"#, 10.0).passed);
        let a2 = Assertion { operator: "notIn".into(), expected: "a, b".into(), target: "$.channel".into(), kind: "jsonPath".into(), id: "2".into(), enabled: true };
        assert!(eval_one(a2, 200, &[], r#"{"channel":"c"}"#, 10.0).passed);
        // isEmpty on empty array & null
        let a3 = Assertion { operator: "isEmpty".into(), target: "$.list".into(), kind: "jsonPath".into(), id: "3".into(), expected: "".into(), enabled: true };
        assert!(eval_one(a3.clone(), 200, &[], r#"{"list":[]}"#, 10.0).passed);
        assert!(!eval_one(a3, 200, &[], r#"{"list":[1]}"#, 10.0).passed);
        // negative index
        let a4 = Assertion { kind: "jsonPath".into(), target: "$.list[-1].id".into(), operator: "eq".into(), expected: "99".into(), id: "4".into(), enabled: true };
        assert!(eval_one(a4, 200, &[], r#"{"list":[{"id":1},{"id":99}]}"#, 10.0).passed);
        // cookie assertion from Set-Cookie (combined header)
        let a5 = Assertion { kind: "cookie".into(), target: "token".into(), operator: "eq".into(), expected: "xyz".into(), id: "5".into(), enabled: true };
        let hs = vec![hdr("Set-Cookie", "session=abc; Path=/, token=xyz; HttpOnly; Path=/")];
        assert!(eval_one(a5, 200, &hs, "{}", 10.0).passed);
        // duration ne operator now supported
        let a6 = Assertion { kind: "duration".into(), target: "".into(), operator: "ne".into(), expected: "500".into(), id: "6".into(), enabled: true };
        assert!(eval_one(a6, 200, &[], "{}", 120.0).passed);
        // quoted string expected unquoted on eq
        let a7 = Assertion { kind: "jsonPath".into(), target: "$.code".into(), operator: "eq".into(), expected: "\"0000\"".into(), id: "7".into(), enabled: true };
        assert!(eval_one(a7, 200, &[], r#"{"code":"0000"}"#, 10.0).passed);
    }

    #[test]
    fn extracts_cookie_regex_template_and_array_index() {
        let hs = vec![hdr("Set-Cookie", "auth_tok=secret123; Path=/")];
        let rules = vec![
            ExtractRule { id: "1".into(), kind: "cookie".into(), target: "auth_tok".into(), variable: "tok".into(), scope: "temp".into(), template: String::new(), enabled: true },
            ExtractRule { id: "2".into(), kind: "regex".into(), target: r"token=([A-Z]+)-(\d+)".into(), variable: "full".into(), scope: "temp".into(), template: "$2:$1".into(), enabled: true },
            ExtractRule { id: "3".into(), kind: "jsonPath".into(), target: "$.items".into(), variable: "last".into(), scope: "temp".into(), template: "-1".into(), enabled: true },
        ];
        let (res, _) = compute_extracts(&rules, 200, &hs, r#"{"items":["a","b","z"],"raw":"token=ABC-42"}"#);
        assert!(res[0].ok && res[0].value == "secret123");
        assert!(res[1].ok && res[1].value == "42:ABC", "got {:?}", res[1]);
        assert!(res[2].ok && res[2].value == "z");
    }

    #[test]
    fn contract_schema_assertion_checks_status_and_structure() {
        let a = Assertion { id: "c1".into(), kind: "schema".into(), target: "ex1".into(), operator: "".into(), expected: "".into(), enabled: true };
        let mut map = std::collections::HashMap::new();
        map.insert("c1".to_string(), ContractSpec {
            schema_json: r#"{"type":"object","required":["code","data"],"properties":{"code":{"type":"string"},"data":{"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}}}}"#.into(),
            label: "成功 (200)".into(),
            expected_status: 200,
        });
        let ok_out = evaluate_assertions(std::slice::from_ref(&a), 200, &[], r#"{"code":"0000","data":{"id":5}}"#, "application/json", 10.0, &map);
        assert!(ok_out[0].passed, "{}", ok_out[0].message);
        let bad_status = evaluate_assertions(std::slice::from_ref(&a), 500, &[], r#"{"code":"0000","data":{"id":5}}"#, "application/json", 10.0, &map);
        assert!(!bad_status[0].passed);
        assert!(bad_status[0].message.contains("500"));
        let bad_body = evaluate_assertions(std::slice::from_ref(&a), 200, &[], r#"{"code":"0000","data":{"id":"x"}}"#, "application/json", 10.0, &map);
        assert!(!bad_body[0].passed);
        assert!(bad_body[0].message.contains("$.data.id"));
    }

    #[test]
    fn sync_case_from_spec_preserves_values_and_prunes_deleted_keys() {
        let conn = setup();
        let mut spec = db::get_interface(&conn, "i1").unwrap();
        spec.method = "POST".into();
        spec.url = "https://example.com/login?tenant=T01&channel=DEFAULT".into();
        spec.headers = vec![hdr("X-App", "pulse"), hdr("X-New", "n1")];
        spec.body = r#"{"channel":"iface","user":{"name":"","age":18},"extra":{"fromIface":true}}"#.into();
        spec.design_params.query.push(crate::models::ApiDesignParam {
            key: "fromDesign".into(), param_type: "string".into(), required: false, example: "D0".into(), description: String::new(), enabled: true,
        });
        db::upsert_interface(&conn, &mut spec).unwrap();

        let mut c = TestCase {
            interface_id: "i1".into(),
            name: "同步测试".into(),
            request_override: RequestOverride {
                method: "".into(),
                url: "https://example.com/login?tenant=KEEP_TENANT&removed=old".into(),
                base_url_override: String::new(),
                headers: vec![hdr("X-App", "custom-header"), hdr("X-Gone", "bye")],
                params: vec![hdr("channel", "MY_CHANNEL")],
                body_type: "json".into(),
                body: r#"{"channel":"USER_INPUT","user":{"name":"张三"},"caseOnly":"keepMe"}"#.into(),
                body_raw_lang: "json".into(),
                auth: None,
            },
            ..Default::default()
        };
        let opts = SyncCaseOptions::default(); // url/method? method=false, params/headers/body=true, prune=true
        let sum = sync_case_from_spec(&mut c, &spec, &opts).unwrap();
        assert_eq!(c.request_override.method, "", "method 默认不同步");
        assert_eq!(c.request_override.url, "https://example.com/login?tenant=KEEP_TENANT&channel=MY_CHANNEL&fromDesign=D0");
        assert_eq!(sum.removed_params, 1);
        assert_eq!(sum.added_params, 1);
        // headers: X-App kept custom value, X-New added, X-Gone removed
        let x_app = c.request_override.headers.iter().find(|h| h.key == "X-App").unwrap();
        assert_eq!(x_app.value, "custom-header");
        assert!(c.request_override.headers.iter().any(|h| h.key == "X-New"));
        assert!(!c.request_override.headers.iter().any(|h| h.key == "X-Gone"));
        // body: channel/user.name kept user values, user.age filled, extra added, caseOnly pruned
        let bv: Value = serde_json::from_str(&c.request_override.body).unwrap();
        assert_eq!(bv["channel"], "USER_INPUT");
        assert_eq!(bv["user"]["name"], "张三");
        assert_eq!(bv["user"]["age"], 18);
        assert_eq!(bv["extra"]["fromIface"], true);
        assert!(bv.get("caseOnly").is_none());

        // prune=false keeps extra case params
        let opts2 = SyncCaseOptions { prune_missing: false, ..Default::default() };
        c.request_override.params = vec![hdr("caseOnlyQ", "1")];
        let sum2 = sync_case_from_spec(&mut c, &spec, &opts2).unwrap();
        assert_eq!(sum2.removed_params, 0);
        assert!(c.request_override.params.iter().any(|k| k.key == "caseOnlyQ"));
    }
}
