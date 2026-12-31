//! 响应 Schema 校验：JSON Schema 常用子集。
//!
//! 支持：type、enum、const、properties、required、additionalProperties(false)、items、
//! minItems / maxItems、minimum / maximum / exclusiveMinimum / exclusiveMaximum、
//! minLength / maxLength、pattern、allOf / anyOf / oneOf、本地 `$ref`（`#/...`）。
//! 未识别的关键字会被忽略（与多数校验器的宽松策略一致）。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{PulseError, PulseResult};

const MAX_ISSUES: usize = 200;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaIssue {
    /// 出错的实例路径，如 `$.data.items[0].id`
    pub path: String,
    /// 触发错误的 Schema 关键字
    pub keyword: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaCheckResult {
    pub ok: bool,
    pub issues: Vec<SchemaIssue>,
    /// 问题数量超过上限时为 true（issues 已被截断）
    pub truncated: bool,
}

struct Ctx<'a> {
    root: &'a Value,
    issues: Vec<SchemaIssue>,
    truncated: bool,
}

impl Ctx<'_> {
    fn push(&mut self, path: &str, keyword: &str, message: String) {
        if self.issues.len() >= MAX_ISSUES {
            self.truncated = true;
            return;
        }
        self.issues.push(SchemaIssue {
            path: path.to_string(),
            keyword: keyword.to_string(),
            message,
        });
    }

    fn full(&self) -> bool {
        self.truncated
    }
}

/// 用给定 Schema 校验实例，返回全部不匹配项（最多 `MAX_ISSUES` 条）。
pub fn validate(schema: &Value, instance: &Value) -> SchemaCheckResult {
    let mut ctx = Ctx {
        root: schema,
        issues: Vec::new(),
        truncated: false,
    };
    check(&mut ctx, schema, instance, "$", 0);
    SchemaCheckResult {
        ok: ctx.issues.is_empty(),
        issues: ctx.issues,
        truncated: ctx.truncated,
    }
}

/// 解析 Schema 与响应体文本后校验；任一方不是合法 JSON 时返回中文错误。
pub fn validate_text(schema_json: &str, body: &str) -> PulseResult<SchemaCheckResult> {
    let schema: Value = serde_json::from_str(schema_json.trim())
        .map_err(|e| PulseError::BadInput(format!("JSON Schema 不是合法的 JSON：{e}")))?;
    let instance: Value = serde_json::from_str(body.trim())
        .map_err(|_| PulseError::BadInput("响应体不是合法的 JSON，无法校验".into()))?;
    Ok(validate(&schema, &instance))
}

fn type_matches(expected: &str, v: &Value) -> bool {
    match expected {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64() || v.as_f64().map(|n| n.fract() == 0.0).unwrap_or(false),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        _ => true,
    }
}

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn describe_type(t: &Value) -> String {
    match t {
        Value::String(s) => s.clone(),
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" | "),
        other => other.to_string(),
    }
}

fn preview(v: &Value) -> String {
    let text = v.to_string();
    if text.chars().count() > 60 {
        format!("{}…", text.chars().take(60).collect::<String>())
    } else {
        text
    }
}

fn child_path(parent: &str, key: &str) -> String {
    let simple = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        && !key.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
    if simple {
        format!("{parent}.{key}")
    } else {
        format!("{parent}['{key}']")
    }
}

fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    if reference == "#" {
        return Some(root);
    }
    let pointer = reference.strip_prefix("#")?;
    if !pointer.starts_with('/') {
        return None;
    }
    root.pointer(pointer)
}

fn check(ctx: &mut Ctx, schema: &Value, instance: &Value, path: &str, depth: usize) {
    if ctx.full() || depth > MAX_DEPTH {
        return;
    }
    let map = match schema {
        Value::Bool(true) => return,
        Value::Bool(false) => {
            ctx.push(path, "schema", "该位置不允许出现任何值".into());
            return;
        }
        Value::Object(map) => map,
        _ => return,
    };

    if let Some(Value::String(reference)) = map.get("$ref") {
        let root = ctx.root;
        if let Some(target) = resolve_ref(root, reference) {
            check(ctx, target, instance, path, depth + 1);
        }
        return;
    }

    if let Some(t) = map.get("type") {
        let ok = match t {
            Value::String(s) => type_matches(s, instance),
            Value::Array(list) => list
                .iter()
                .any(|x| x.as_str().map(|s| type_matches(s, instance)).unwrap_or(true)),
            _ => true,
        };
        if !ok {
            ctx.push(
                path,
                "type",
                format!(
                    "类型应为 {}，实际为 {}",
                    describe_type(t),
                    json_type_name(instance)
                ),
            );
        }
    }

    if let Some(Value::Array(list)) = map.get("enum") {
        if !list.iter().any(|x| x == instance) {
            ctx.push(
                path,
                "enum",
                format!("值不在枚举范围内（实际 {}）", preview(instance)),
            );
        }
    }

    if let Some(expected) = map.get("const") {
        if expected != instance {
            ctx.push(
                path,
                "const",
                format!("值应为 {}，实际为 {}", preview(expected), preview(instance)),
            );
        }
    }

    if let Some(n) = instance.as_f64() {
        if let Some(min) = map.get("minimum").and_then(Value::as_f64) {
            if n < min {
                ctx.push(path, "minimum", format!("值 {n} 小于最小值 {min}"));
            }
        }
        if let Some(max) = map.get("maximum").and_then(Value::as_f64) {
            if n > max {
                ctx.push(path, "maximum", format!("值 {n} 大于最大值 {max}"));
            }
        }
        if let Some(min) = map.get("exclusiveMinimum").and_then(Value::as_f64) {
            if n <= min {
                ctx.push(path, "exclusiveMinimum", format!("值 {n} 必须大于 {min}"));
            }
        }
        if let Some(max) = map.get("exclusiveMaximum").and_then(Value::as_f64) {
            if n >= max {
                ctx.push(path, "exclusiveMaximum", format!("值 {n} 必须小于 {max}"));
            }
        }
    }

    if let Some(s) = instance.as_str() {
        let len = s.chars().count() as u64;
        if let Some(min) = map.get("minLength").and_then(Value::as_u64) {
            if len < min {
                ctx.push(path, "minLength", format!("长度 {len} 小于最小长度 {min}"));
            }
        }
        if let Some(max) = map.get("maxLength").and_then(Value::as_u64) {
            if len > max {
                ctx.push(path, "maxLength", format!("长度 {len} 大于最大长度 {max}"));
            }
        }
        if let Some(pattern) = map.get("pattern").and_then(Value::as_str) {
            match regex::Regex::new(pattern) {
                Ok(re) => {
                    if !re.is_match(s) {
                        ctx.push(path, "pattern", format!("值不匹配正则 {pattern}"));
                    }
                }
                Err(_) => ctx.push(path, "pattern", format!("Schema 中的正则无效：{pattern}")),
            }
        }
    }

    if let Some(obj) = instance.as_object() {
        if let Some(Value::Array(required)) = map.get("required") {
            for name in required.iter().filter_map(Value::as_str) {
                if !obj.contains_key(name) {
                    ctx.push(
                        &child_path(path, name),
                        "required",
                        format!("缺少必填字段 {name}"),
                    );
                }
            }
        }
        if let Some(Value::Object(props)) = map.get("properties") {
            for (name, sub) in props {
                if let Some(v) = obj.get(name) {
                    check(ctx, sub, v, &child_path(path, name), depth + 1);
                }
            }
            if map.get("additionalProperties") == Some(&Value::Bool(false)) {
                for name in obj.keys() {
                    if !props.contains_key(name) {
                        ctx.push(
                            &child_path(path, name),
                            "additionalProperties",
                            format!("不允许的额外字段 {name}"),
                        );
                    }
                }
            }
        }
    }

    if let Some(arr) = instance.as_array() {
        if let Some(min) = map.get("minItems").and_then(Value::as_u64) {
            if (arr.len() as u64) < min {
                ctx.push(path, "minItems", format!("元素数量 {} 小于 {min}", arr.len()));
            }
        }
        if let Some(max) = map.get("maxItems").and_then(Value::as_u64) {
            if (arr.len() as u64) > max {
                ctx.push(path, "maxItems", format!("元素数量 {} 大于 {max}", arr.len()));
            }
        }
        match map.get("items") {
            Some(Value::Array(list)) => {
                for (i, v) in arr.iter().enumerate() {
                    if let Some(sub) = list.get(i) {
                        check(ctx, sub, v, &format!("{path}[{i}]"), depth + 1);
                    }
                }
            }
            Some(sub) => {
                for (i, v) in arr.iter().enumerate() {
                    check(ctx, sub, v, &format!("{path}[{i}]"), depth + 1);
                }
            }
            None => {}
        }
    }

    if let Some(Value::Array(list)) = map.get("allOf") {
        for sub in list {
            check(ctx, sub, instance, path, depth + 1);
        }
    }

    if let Some(Value::Array(list)) = map.get("anyOf") {
        let root = ctx.root;
        let mut matched = false;
        for sub in list {
            let mut probe = Ctx {
                root,
                issues: Vec::new(),
                truncated: false,
            };
            check(&mut probe, sub, instance, path, depth + 1);
            if probe.issues.is_empty() {
                matched = true;
                break;
            }
        }
        if !matched {
            ctx.push(path, "anyOf", "不满足 anyOf 中的任一分支".into());
        }
    }

    if let Some(Value::Array(list)) = map.get("oneOf") {
        let root = ctx.root;
        let mut matched = 0usize;
        for sub in list {
            let mut probe = Ctx {
                root,
                issues: Vec::new(),
                truncated: false,
            };
            check(&mut probe, sub, instance, path, depth + 1);
            if probe.issues.is_empty() {
                matched += 1;
            }
        }
        if matched != 1 {
            ctx.push(
                path,
                "oneOf",
                format!("应恰好满足 oneOf 中的一个分支，实际满足 {matched} 个"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(schema: Value, instance: Value) -> SchemaCheckResult {
        validate(&schema, &instance)
    }

    #[test]
    fn type_mismatch_is_reported_with_path() {
        let schema = json!({
            "type": "object",
            "properties": {
                "id": { "type": "integer" },
                "name": { "type": "string" }
            }
        });
        let r = run(schema, json!({ "id": "7", "name": "ok" }));
        assert!(!r.ok);
        assert_eq!(r.issues.len(), 1);
        assert_eq!(r.issues[0].path, "$.id");
        assert_eq!(r.issues[0].keyword, "type");
        assert!(r.issues[0].message.contains("integer"));
    }

    #[test]
    fn required_and_nested_properties() {
        let schema = json!({
            "type": "object",
            "required": ["id", "profile"],
            "properties": {
                "id": { "type": "integer" },
                "profile": {
                    "type": "object",
                    "required": ["email"],
                    "properties": { "email": { "type": "string" } }
                }
            }
        });
        let r = run(schema, json!({ "id": 1, "profile": {} }));
        assert_eq!(r.issues.len(), 1);
        assert_eq!(r.issues[0].path, "$.profile.email");
        assert_eq!(r.issues[0].keyword, "required");

        let ok = run(
            json!({
                "type": "object",
                "required": ["id"],
                "properties": { "id": { "type": "integer" } }
            }),
            json!({ "id": 1 }),
        );
        assert!(ok.ok);
    }

    #[test]
    fn array_items_and_bounds() {
        let schema = json!({
            "type": "array",
            "minItems": 1,
            "maxItems": 2,
            "items": {
                "type": "object",
                "properties": { "id": { "type": "integer", "minimum": 1 } }
            }
        });
        let r = run(schema, json!([{ "id": 0 }, { "id": 2 }, { "id": 3 }]));
        let paths: Vec<&str> = r.issues.iter().map(|i| i.path.as_str()).collect();
        assert!(paths.contains(&"$[0].id"));
        assert!(paths.contains(&"$"));
        assert!(r.issues.iter().any(|i| i.keyword == "maxItems"));
        assert!(r.issues.iter().any(|i| i.keyword == "minimum"));
    }

    #[test]
    fn enum_const_pattern_and_lengths() {
        let schema = json!({
            "type": "object",
            "properties": {
                "status": { "enum": ["ok", "fail"] },
                "kind": { "const": "user" },
                "code": { "type": "string", "pattern": "^[A-Z]{2}\\d+$", "minLength": 3 }
            }
        });
        let r = run(schema, json!({ "status": "unknown", "kind": "admin", "code": "ab" }));
        let keywords: Vec<&str> = r.issues.iter().map(|i| i.keyword.as_str()).collect();
        assert!(keywords.contains(&"enum"));
        assert!(keywords.contains(&"const"));
        assert!(keywords.contains(&"pattern"));
        assert!(keywords.contains(&"minLength"));
    }

    #[test]
    fn ref_and_combinators() {
        let schema = json!({
            "definitions": { "Id": { "type": "integer" } },
            "type": "object",
            "properties": {
                "id": { "$ref": "#/definitions/Id" },
                "either": { "anyOf": [{ "type": "string" }, { "type": "boolean" }] },
                "exactly": { "oneOf": [{ "type": "string" }, { "type": "number" }] }
            }
        });
        // exactly 为布尔值：既不是 string 也不是 number，oneOf 命中 0 个分支
        let r = run(
            schema.clone(),
            json!({ "id": "x", "either": [], "exactly": true }),
        );
        assert!(r.issues.iter().any(|i| i.path == "$.id" && i.keyword == "type"));
        assert!(r.issues.iter().any(|i| i.path == "$.either" && i.keyword == "anyOf"));
        assert!(r.issues.iter().any(|i| i.path == "$.exactly" && i.keyword == "oneOf"));

        let ok = run(schema, json!({ "id": 1, "either": true, "exactly": 2 }));
        assert!(ok.ok, "{:?}", ok.issues);
    }

    #[test]
    fn additional_properties_false_reports_extras() {
        let schema = json!({
            "type": "object",
            "properties": { "id": { "type": "integer" } },
            "additionalProperties": false
        });
        let r = run(schema, json!({ "id": 1, "extra": true }));
        assert_eq!(r.issues.len(), 1);
        assert_eq!(r.issues[0].path, "$.extra");
        assert_eq!(r.issues[0].keyword, "additionalProperties");
    }

    #[test]
    fn text_helpers_report_chinese_errors() {
        let err = validate_text("{ not json", "{}").unwrap_err();
        assert!(err.to_string().contains("JSON Schema"));
        let err = validate_text("{}", "<html></html>").unwrap_err();
        assert!(err.to_string().contains("响应体"));
        let ok = validate_text("{\"type\":\"object\"}", "{\"a\":1}").unwrap();
        assert!(ok.ok);
    }

    #[test]
    fn issues_are_truncated_at_limit() {
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for i in 0..(MAX_ISSUES + 50) {
            props.insert(format!("f{i}"), json!({ "type": "integer" }));
            required.push(Value::String(format!("f{i}")));
        }
        let schema = json!({ "type": "object", "properties": props, "required": required });
        let r = run(schema, json!({}));
        assert_eq!(r.issues.len(), MAX_ISSUES);
        assert!(r.truncated);
    }
}
