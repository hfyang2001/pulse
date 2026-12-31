use serde::Serialize;
use serde_json::Value;

use crate::error::{PulseError, PulseResult};
use crate::models::{JsonNode, JsonSearchHit};

pub const MAX_JSON_NODES: usize = 60_000;
pub const MAX_DEPTH: usize = 96;

pub struct JsonDoc {
    pub nodes: Vec<JsonNode>,
    pub truncated: bool,
}

impl JsonDoc {
    /// Direct children of a node occupy the contiguous range [children_start, children_start + children_count).
    pub fn children_of(&self, parent_id: u32) -> Vec<JsonNode> {
        let Some(node) = self.nodes.get(parent_id as usize) else {
            return Vec::new();
        };
        let start = node.children_start as usize;
        let end = (start + node.children_count as usize).min(self.nodes.len());
        if start >= end {
            return Vec::new();
        }
        self.nodes[start..end].to_vec()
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

fn scalar_preview(value: &Value) -> (&'static str, String) {
    match value {
        Value::String(s) => ("string", truncate_chars(s, 240)),
        Value::Number(n) => ("number", n.to_string()),
        Value::Bool(b) => ("bool", if *b { "true".into() } else { "false".into() }),
        Value::Null => ("null", "null".into()),
        Value::Object(_) => ("object", String::new()),
        Value::Array(_) => ("array", String::new()),
    }
}

/// Append one node for `value`. For containers, `fill_container` later appends all direct children
/// back-to-back and records the contiguous range in `children_start` / `children_count`.
fn create_node(doc: &mut JsonDoc, key: String, value: &Value, depth: usize) -> (u32, bool) {
    let idx = doc.nodes.len() as u32;
    match value {
        Value::Object(map) => {
            doc.nodes.push(JsonNode {
                id: idx,
                key,
                kind: "object".into(),
                preview: String::new(),
                children_start: 0,
                children_count: 0,
                total_children: map.len() as u32,
                truncated: false,
                depth: depth as u32,
            });
            (idx, true)
        }
        Value::Array(arr) => {
            doc.nodes.push(JsonNode {
                id: idx,
                key,
                kind: "array".into(),
                preview: String::new(),
                children_start: 0,
                children_count: 0,
                total_children: arr.len() as u32,
                truncated: false,
                depth: depth as u32,
            });
            (idx, true)
        }
        _ => {
            let (kind, preview) = scalar_preview(value);
            doc.nodes.push(JsonNode {
                id: idx,
                key,
                kind: kind.into(),
                preview,
                children_start: 0,
                children_count: 0,
                total_children: 0,
                truncated: false,
                depth: depth as u32,
            });
            (idx, false)
        }
    }
}

fn fill_container(doc: &mut JsonDoc, idx: u32, value: &Value, depth: usize) {
    let total = match value {
        Value::Object(map) => map.len(),
        Value::Array(arr) => arr.len(),
        _ => return,
    };

    if depth >= MAX_DEPTH {
        let node = &mut doc.nodes[idx as usize];
        node.preview = "… 嵌套层级过深，未展开".into();
        node.truncated = true;
        doc.truncated = true;
        return;
    }

    // Phase 1: append all direct children back-to-back so they form one contiguous slice.
    // The slice starts at the current end of the table, which is recorded here (not at node creation).
    let children_start = doc.nodes.len() as u32;
    let mut deferred: Vec<(u32, &Value)> = Vec::new();
    let mut count: u32 = 0;
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if doc.nodes.len() >= MAX_JSON_NODES {
                    doc.truncated = true;
                    break;
                }
                let (child_idx, is_container) = create_node(doc, k.clone(), v, depth + 1);
                if is_container {
                    deferred.push((child_idx, v));
                }
                count += 1;
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                if doc.nodes.len() >= MAX_JSON_NODES {
                    doc.truncated = true;
                    break;
                }
                let (child_idx, is_container) = create_node(doc, i.to_string(), v, depth + 1);
                if is_container {
                    deferred.push((child_idx, v));
                }
                count += 1;
            }
        }
        _ => {}
    }

    let node = &mut doc.nodes[idx as usize];
    node.children_start = children_start;
    node.children_count = count;
    node.truncated = count < total as u32;

    // Phase 2: fill subtrees of container children (their nodes are appended after this level).
    for (child_idx, child_value) in deferred {
        fill_container(doc, child_idx, child_value, depth + 1);
    }
}

/// Parse JSON with SIMD acceleration and flatten it into a node table for the virtualized tree view.
pub fn parse_doc(text: &str) -> PulseResult<JsonDoc> {
    let mut buf = text.as_bytes().to_vec();
    let value: Value = simd_json::serde::from_slice(&mut buf).map_err(|e| PulseError::Json(e.to_string()))?;

    let root_kind = match &value {
        Value::Object(_) => "object",
        Value::Array(_) => "array",
        _ => "scalar",
    };
    let total_root = match &value {
        Value::Object(m) => m.len(),
        Value::Array(a) => a.len(),
        _ => 0,
    };

    let mut doc = JsonDoc { nodes: Vec::with_capacity(128), truncated: false };
    // index 0 is a virtual root; the top-level children start right after it at index 1
    doc.nodes.push(JsonNode {
        id: 0,
        key: String::new(),
        kind: root_kind.into(),
        preview: String::new(),
        children_start: 1,
        children_count: 0,
        total_children: total_root as u32,
        truncated: false,
        depth: 0,
    });

    let mut deferred: Vec<(u32, &Value)> = Vec::new();
    let mut count: u32 = 0;
    match &value {
        Value::Object(map) => {
            for (k, v) in map {
                if doc.nodes.len() >= MAX_JSON_NODES {
                    doc.truncated = true;
                    break;
                }
                let (child_idx, is_container) = create_node(&mut doc, k.clone(), v, 1);
                if is_container {
                    deferred.push((child_idx, v));
                }
                count += 1;
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                if doc.nodes.len() >= MAX_JSON_NODES {
                    doc.truncated = true;
                    break;
                }
                let (child_idx, is_container) = create_node(&mut doc, i.to_string(), v, 1);
                if is_container {
                    deferred.push((child_idx, v));
                }
                count += 1;
            }
        }
        _ => {}
    }

    let root = &mut doc.nodes[0];
    root.children_count = count;
    root.truncated = count < total_root as u32;
    if root.truncated {
        doc.truncated = true;
    }

    for (child_idx, child_value) in deferred {
        fill_container(&mut doc, child_idx, child_value, 1);
    }
    Ok(doc)
}

fn is_js_identifier(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '$' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn bracket_key(key: &str) -> String {
    format!("['{}']", key.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn child_search_path(parent_path: &str, parent_kind: &str, key: &str) -> String {
    if parent_kind == "array" {
        format!("{parent_path}[{key}]")
    } else if is_js_identifier(key) {
        format!("{parent_path}.{key}")
    } else {
        format!("{parent_path}{}", bracket_key(key))
    }
}

fn top_level_search_path(root_kind: &str, key: &str) -> String {
    if root_kind == "array" {
        format!("$[{key}]")
    } else {
        format!("$.{key}")
    }
}

fn collect_search_hits(
    doc: &JsonDoc,
    node: &JsonNode,
    path: String,
    ancestors: Vec<u32>,
    kw_lower: &str,
    limit: usize,
    hits: &mut Vec<JsonSearchHit>,
) {
    if hits.len() >= limit {
        return;
    }
    let key_hit = !node.key.is_empty() && node.key.to_lowercase().contains(kw_lower);
    let is_scalar = node.kind != "object" && node.kind != "array";
    let value_hit = is_scalar && !node.preview.is_empty() && node.preview.to_lowercase().contains(kw_lower);
    if key_hit || value_hit {
        let match_kind = if key_hit && value_hit {
            "both"
        } else if key_hit {
            "key"
        } else {
            "value"
        };
        let raw_preview = if key_hit && node.preview.is_empty() {
            node.key.clone()
        } else {
            node.preview.clone()
        };
        hits.push(JsonSearchHit {
            node_id: node.id,
            path: path.clone(),
            preview: truncate_chars(&raw_preview, 120),
            match_kind: match_kind.to_string(),
            ancestors: ancestors.clone(),
        });
        if hits.len() >= limit {
            return;
        }
    }
    if node.children_count == 0 {
        return;
    }
    let start = node.children_start as usize;
    let end = (start + node.children_count as usize).min(doc.nodes.len());
    if start >= end {
        return;
    }
    let mut child_ancestors = ancestors;
    child_ancestors.push(node.id);
    for child in &doc.nodes[start..end] {
        let child_path = child_search_path(&path, &node.kind, &child.key);
        collect_search_hits(doc, child, child_path, child_ancestors.clone(), kw_lower, limit, hits);
        if hits.len() >= limit {
            return;
        }
    }
}

/// Search a parsed JSON document for keys / scalar values containing `keyword` (case-insensitive).
/// Matches are returned in depth-first document order, at most `limit` (default 200 when 0).
pub fn search_doc(doc: &JsonDoc, keyword: &str, limit: usize) -> Vec<JsonSearchHit> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Vec::new();
    }
    let limit = if limit == 0 { 200 } else { limit };
    let kw_lower = kw.to_lowercase();
    let mut hits = Vec::new();
    let Some(root) = doc.nodes.first() else {
        return hits;
    };
    let start = root.children_start as usize;
    let end = (start + root.children_count as usize).min(doc.nodes.len());
    if start >= end {
        return hits;
    }
    let root_kind = root.kind.clone();
    for child in &doc.nodes[start..end] {
        let path = top_level_search_path(&root_kind, &child.key);
        collect_search_hits(doc, child, path, Vec::new(), &kw_lower, limit, &mut hits);
        if hits.len() >= limit {
            break;
        }
    }
    hits
}

/// Format (indent > 0) or minify (indent == 0) JSON text.
pub fn format_json(text: &str, indent: usize) -> PulseResult<String> {
    let mut buf = text.as_bytes().to_vec();
    let value: Value = simd_json::serde::from_slice(&mut buf).map_err(|e| PulseError::Json(e.to_string()))?;
    if indent == 0 {
        return serde_json::to_string(&value).map_err(|e| PulseError::Json(e.to_string()));
    }
    let spaces = vec![b' '; indent.clamp(1, 8)];
    let formatter = serde_json::ser::PrettyFormatter::with_indent(&spaces);
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, formatter);
    value.serialize(&mut ser).map_err(|e| PulseError::Json(e.to_string()))?;
    String::from_utf8(out).map_err(|e| PulseError::Json(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_doc_flattens_children_contiguously() {
        let doc = parse_doc(r#"{"a":1,"b":[true,null,"x"],"c":{"d":2.5}}"#).unwrap();
        let root = doc.children_of(0);
        assert_eq!(root.len(), 3);
        assert_eq!(root[0].key, "a");
        assert_eq!(root[0].kind, "number");
        assert_eq!(root[1].key, "b");
        assert_eq!(root[1].kind, "array");
        assert_eq!(root[1].total_children, 3);
        let arr = doc.children_of(root[1].id);
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0].kind, "bool");
        assert_eq!(arr[1].kind, "null");
        assert_eq!(arr[2].preview, "x");
        let obj = doc.children_of(root[2].id);
        assert_eq!(obj.len(), 1);
        assert_eq!(obj[0].key, "d");
        assert_eq!(obj[0].preview, "2.5");
        assert!(!doc.truncated);

        // nested containers keep their own contiguous slices too
        let doc = parse_doc(r#"{"outer":[{"k":[1,2]},{"k":[3]}],"tail":{"x":true}}"#).unwrap();
        let top = doc.children_of(0);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].key, "outer");
        assert_eq!(top[1].key, "tail");
        let outer = doc.children_of(top[0].id);
        assert_eq!(outer.len(), 2);
        assert!(outer.iter().all(|n| n.kind == "object" && n.key.is_empty() == false));
        for item in &outer {
            let obj = doc.children_of(item.id);
            assert_eq!(obj.len(), 1);
            assert_eq!(obj[0].key, "k");
            let arr = doc.children_of(obj[0].id);
            assert!(arr.iter().all(|n| n.kind == "number" && n.total_children == 0));
        }
        let tail = doc.children_of(top[1].id);
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].key, "x");
        assert_eq!(tail[0].kind, "bool");
    }

    #[test]
    fn parse_doc_handles_root_array_and_scalar() {
        let doc = parse_doc("[1,{\"a\":2}]").unwrap();
        let root = doc.children_of(0);
        assert_eq!(root.len(), 2);
        assert_eq!(root[0].key, "0");
        assert_eq!(root[0].kind, "number");
        assert_eq!(root[1].kind, "object");
        assert_eq!(doc.children_of(root[1].id)[0].key, "a");

        let scalar = parse_doc("\"hello\"").unwrap();
        assert_eq!(scalar.children_of(0).len(), 0);
    }

    #[test]
    fn parse_doc_caps_giant_arrays() {
        let mut s = String::from("[");
        for i in 0..(MAX_JSON_NODES + 500) {
            if i > 0 {
                s.push(',');
            }
            s.push('1');
        }
        s.push(']');
        let doc = parse_doc(&s).unwrap();
        assert!(doc.truncated);
        assert!(doc.nodes.len() <= MAX_JSON_NODES + 1);
        let root = doc.children_of(0);
        assert!(root[0].truncated == false);
        assert_eq!(root.len(), MAX_JSON_NODES - 1);
        assert!(doc.nodes[0].truncated);
    }

    #[test]
    fn parse_doc_rejects_invalid_json() {
        assert!(parse_doc("{oops").is_err());
    }

    #[test]
    fn format_json_pretty_and_minify_roundtrip() {
        let pretty = format_json(r#"{"a":[1,2],"b":"x"}"#, 2).unwrap();
        assert!(pretty.contains("\n  \"a\": ["));
        let min = format_json(&pretty, 0).unwrap();
        assert_eq!(min, r#"{"a":[1,2],"b":"x"}"#);
    }

    #[test]
    fn search_doc_paths_arrays_nesting_and_ancestors() {
        let doc = parse_doc(r#"{"items":[{"id":1},{"id":2}],"obj":{"a b":"x"}}"#).unwrap();
        let top = doc.children_of(0);
        let items_id = top.iter().find(|n| n.key == "items").unwrap().id;
        let obj_id = top.iter().find(|n| n.key == "obj").unwrap().id;
        let item0_id = doc.children_of(items_id)[0].id;

        // nested array paths + ancestors from top-level container to direct parent (no virtual root 0)
        let hits = search_doc(&doc, "id", 200);
        let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(paths, vec!["$.items[0].id", "$.items[1].id"]);
        assert_eq!(hits[0].node_id, doc.children_of(item0_id)[0].id);
        assert_eq!(hits[0].ancestors, vec![items_id, item0_id]);
        assert_eq!(hits[0].match_kind, "key");
        assert_eq!(hits[0].preview, "1");

        // non-identifier keys use parent['key'] syntax
        let hits = search_doc(&doc, "a b", 200);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "$.obj['a b']");
        assert_eq!(hits[0].ancestors, vec![obj_id]);
        assert_eq!(hits[0].match_kind, "key");
        assert_eq!(hits[0].preview, "x");

        // top-level array items use $[i] and nested keys use $.path-like suffixes
        let arr = parse_doc(r#"[1,{"x":2}]"#).unwrap();
        let x_hits = search_doc(&arr, "x", 200);
        assert_eq!(x_hits.len(), 1);
        assert_eq!(x_hits[0].path, "$[1].x");
        assert_eq!(x_hits[0].ancestors, vec![arr.children_of(0)[1].id]);

        // key-only container match returns the key as preview; top-level ancestors are empty
        let hits = search_doc(&doc, "items", 200);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "$.items");
        assert_eq!(hits[0].preview, "items");
        assert_eq!(hits[0].match_kind, "key");
        assert!(hits[0].ancestors.is_empty());
    }

    #[test]
    fn search_doc_matches_key_value_both_case_insensitively_and_truncates() {
        let long = "a".repeat(300);
        let text = format!(r#"{{"name":"my Name","empty":"","long":"{long}","other":"PULSE"}}"#);
        let doc = parse_doc(&text).unwrap();

        // key + value both match (case-insensitive)
        let hits = search_doc(&doc, "NAME", 200);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "$.name");
        assert_eq!(hits[0].match_kind, "both");
        assert_eq!(hits[0].preview, "my Name");
        assert!(hits[0].ancestors.is_empty());

        // value-only match
        let hits = search_doc(&doc, "pulse", 200);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "$.other");
        assert_eq!(hits[0].match_kind, "value");
        assert_eq!(hits[0].preview, "PULSE");

        // key match with an empty value returns the key
        let hits = search_doc(&doc, "empty", 200);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].match_kind, "key");
        assert_eq!(hits[0].preview, "empty");

        // long previews are truncated to 120 chars + ellipsis
        let hits = search_doc(&doc, "aaaa", 200);
        assert_eq!(hits.len(), 1);
        let preview = &hits[0].preview;
        assert_eq!(preview.chars().count(), 121);
        assert!(preview.ends_with('…'));
        assert_eq!(preview.chars().filter(|c| *c == 'a').count(), 120);
    }

    #[test]
    fn search_doc_limits_results_and_handles_empty_keyword() {
        let mut s = String::from("{");
        for i in 0..10 {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(r#""key{i}":{i}"#));
        }
        s.push('}');
        let doc = parse_doc(&s).unwrap();

        assert!(search_doc(&doc, "", 200).is_empty());
        assert!(search_doc(&doc, "   ", 200).is_empty());
        let all = search_doc(&doc, "key", 200);
        assert_eq!(all.len(), 10);
        let two = search_doc(&doc, "key", 2);
        assert_eq!(two.len(), 2);
        assert_eq!(two.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(), vec!["$.key0", "$.key1"]);
        // 0 uses the default cap (200)
        assert_eq!(search_doc(&doc, "key", 0).len(), 10);
    }
}
