use std::collections::HashMap;

use rusqlite::Connection;

use crate::db;
use crate::error::PulseResult;
use crate::models::{ApiSpec, SearchHit, KV};

/// Default number of hits returned when the caller does not pass a limit.
pub const DEFAULT_LIMIT: u32 = 50;
/// Hard upper bound for the number of hits returned to the frontend.
pub const MAX_LIMIT: u32 = 200;
/// Characters of context kept on each side of a description match.
const SNIPPET_CONTEXT: usize = 30;

/// A single KV pair reduced to what search needs: lowercased key for matching and the text to show.
#[derive(Debug, Clone)]
struct SearchableKV {
    key_lower: String,
    display: String,
}

/// Slimmed-down interface entry stored in the in-memory index (no bodies, no auth, no timestamps).
#[derive(Debug, Clone)]
struct IndexEntry {
    id: String,
    name: String,
    name_lower: String,
    method: String,
    method_lower: String,
    url: String,
    url_lower: String,
    description: String,
    description_lower: String,
    folder_id: Option<String>,
    params: Vec<SearchableKV>,
    headers: Vec<SearchableKV>,
}

impl IndexEntry {
    fn from_spec(spec: &ApiSpec) -> Self {
        Self {
            id: spec.id.clone(),
            name: spec.name.clone(),
            name_lower: spec.name.to_lowercase(),
            method: spec.method.clone(),
            method_lower: spec.method.to_lowercase(),
            url: spec.url.clone(),
            url_lower: spec.url.to_lowercase(),
            description: spec.description.clone(),
            description_lower: spec.description.to_lowercase(),
            folder_id: spec.folder_id.clone(),
            params: searchable_kv(&spec.params),
            headers: searchable_kv(&spec.headers),
        }
    }
}

fn searchable_kv(items: &[KV]) -> Vec<SearchableKV> {
    items
        .iter()
        .filter(|kv| kv.enabled && !kv.key.trim().is_empty())
        .map(|kv| SearchableKV {
            key_lower: kv.key.to_lowercase(),
            display: if kv.value.is_empty() {
                kv.key.clone()
            } else {
                format!("{}={}", kv.key, kv.value)
            },
        })
        .collect()
}

/// In-memory cache of parsed interfaces grouped by project.
///
/// Write commands call `invalidate()` after committing so the next search reloads from SQLite.
#[derive(Debug, Default)]
pub struct SearchIndex {
    projects: HashMap<String, Vec<IndexEntry>>,
    dirty: bool,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self { projects: HashMap::new(), dirty: true }
    }

    /// Drop every cached project; the next search rebuilds on demand.
    pub fn invalidate(&mut self) {
        self.projects.clear();
        self.dirty = true;
    }

    fn entries_for(&mut self, conn: &Connection, project_id: &str) -> PulseResult<&[IndexEntry]> {
        if self.dirty {
            self.projects.clear();
            self.dirty = false;
        }
        if !self.projects.contains_key(project_id) {
            let specs = db::list_interfaces(conn, project_id)?;
            let entries: Vec<IndexEntry> = specs.iter().map(IndexEntry::from_spec).collect();
            self.projects.insert(project_id.to_string(), entries);
        }
        Ok(self.projects.get(project_id).map(Vec::as_slice).unwrap_or(&[]))
    }

    /// Search one project's interfaces.
    ///
    /// - Blank `query` or `project_id` returns an empty list.
    /// - Matching is case-insensitive: substring for name/url/description/param key/header key,
    ///   and case-insensitive equality for the HTTP method.
    /// - At most one hit per interface per field, fields ordered name > url > method > description > param > header.
    /// - Interfaces with a name hit come first; otherwise the original (list_interfaces) order is kept.
    pub fn search(
        &mut self,
        conn: &Connection,
        project_id: &str,
        query: &str,
        limit: Option<u32>,
    ) -> PulseResult<Vec<SearchHit>> {
        let project_id = project_id.trim();
        let q_lower = query.trim().to_lowercase();
        if project_id.is_empty() || q_lower.is_empty() {
            return Ok(Vec::new());
        }
        let entries = self.entries_for(conn, project_id)?;
        let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;

        let mut candidates: Vec<(bool, SearchHit)> = Vec::new();
        for entry in entries {
            let hits = hits_for(entry, &q_lower);
            if hits.is_empty() {
                continue;
            }
            let name_group = hits.iter().any(|h| h.field == "name");
            for hit in hits {
                candidates.push((name_group, hit));
            }
        }
        // Stable sort keeps interface order and per-interface field priority inside each group.
        candidates.sort_by_key(|(name_group, _)| !*name_group);
        Ok(candidates.into_iter().take(limit).map(|(_, hit)| hit).collect())
    }
}

fn make_hit(entry: &IndexEntry, field: &str, snippet: String) -> SearchHit {
    SearchHit {
        interface_id: entry.id.clone(),
        name: entry.name.clone(),
        method: entry.method.clone(),
        url: entry.url.clone(),
        folder_id: entry.folder_id.clone(),
        field: field.to_string(),
        snippet,
    }
}

/// All fields of one interface that match `q_lower`, in priority order, at most one hit per field.
fn hits_for(entry: &IndexEntry, q_lower: &str) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    if entry.name_lower.contains(q_lower) {
        hits.push(make_hit(entry, "name", entry.name.clone()));
    }
    if entry.url_lower.contains(q_lower) {
        hits.push(make_hit(entry, "url", entry.url.clone()));
    }
    if entry.method_lower == q_lower {
        hits.push(make_hit(entry, "method", entry.method.clone()));
    }
    if entry.description_lower.contains(q_lower) {
        hits.push(make_hit(entry, "description", description_snippet(&entry.description, q_lower)));
    }
    if let Some(param) = entry.params.iter().find(|kv| kv.key_lower.contains(q_lower)) {
        hits.push(make_hit(entry, "param", param.display.clone()));
    }
    if let Some(header) = entry.headers.iter().find(|kv| kv.key_lower.contains(q_lower)) {
        hits.push(make_hit(entry, "header", header.display.clone()));
    }
    hits
}

/// Char index in `haystack` where `needle_lower` first matches case-insensitively.
///
/// Lowercasing can change byte (and even char) lengths for some Unicode characters, so the match is
/// located in the lowercased copy and mapped back to original char indices.
fn find_char_index(haystack: &str, needle_lower: &str) -> Option<usize> {
    let mut lowered = String::new();
    let mut origin: Vec<usize> = Vec::new();
    for (ci, ch) in haystack.chars().enumerate() {
        for lc in ch.to_lowercase() {
            lowered.push(lc);
            origin.push(ci);
        }
    }
    let byte_pos = lowered.find(needle_lower)?;
    let lowered_char_idx = lowered[..byte_pos].chars().count();
    origin.get(lowered_char_idx).copied()
}

/// ~30 chars of context on each side of the match, with … marking clipped sides.
fn description_snippet(text: &str, needle_lower: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let match_start = find_char_index(text, needle_lower).unwrap_or(0);
    let match_len = needle_lower.chars().count().max(1);
    let from = match_start.saturating_sub(SNIPPET_CONTEXT);
    let to = (match_start + match_len + SNIPPET_CONTEXT).min(chars.len());
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(&chars[from..to]);
    if to < chars.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AuthConfig, Folder, Project};
    use std::time::Instant;

    fn spec(id: &str, name: &str, method: &str, url: &str) -> ApiSpec {
        ApiSpec {
            design_params: Default::default(),
            id: id.into(),
            project_id: "p1".into(),
            folder_id: None,
            name: name.into(),
            method: method.into(),
            url: url.into(),
            params: vec![],
            headers: vec![],
            auth: AuthConfig::default(),
            body_type: "none".into(),
            body: String::new(),
            body_raw_lang: String::new(),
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
        }
    }

    fn setup() -> (Connection, SearchIndex) {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        let p = Project {
            id: "p1".into(),
            name: "Demo".into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        };
        db::insert_project(&conn, &p).unwrap();
        (conn, SearchIndex::new())
    }

    fn insert(conn: &Connection, s: &ApiSpec) {
        let mut s = s.clone();
        db::upsert_interface(conn, &mut s).unwrap();
    }

    #[test]
    fn empty_or_blank_query_returns_nothing() {
        let (conn, mut index) = setup();
        insert(&conn, &spec("i1", "Todo List", "GET", "https://api.example.com/todos"));

        assert!(index.search(&conn, "p1", "", None).unwrap().is_empty());
        assert!(index.search(&conn, "p1", "   \t\n ", None).unwrap().is_empty());
        assert!(index.search(&conn, "", "todo", None).unwrap().is_empty());
        assert!(index.search(&conn, "   ", "todo", None).unwrap().is_empty());
        assert!(index.search(&conn, "missing-project", "todo", None).unwrap().is_empty());
        // sanity: the same index still answers non-blank queries (name + url)
        assert_eq!(index.search(&conn, "p1", "todo", None).unwrap().len(), 2);
    }

    #[test]
    fn case_insensitive_and_cjk_substring_matches() {
        let (conn, mut index) = setup();
        insert(&conn, &spec("i1", "Todo List", "GET", "https://api.example.com/other"));
        insert(&conn, &spec("i2", "获取用户列表", "GET", "https://api.example.com/users"));
        insert(&conn, &spec("i3", "Create Post", "POST", "https://api.example.com/posts"));

        // ASCII case-insensitive substring, original text kept in the snippet
        let hits = index.search(&conn, "p1", "TODO", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i1");
        assert_eq!(hits[0].field, "name");
        assert_eq!(hits[0].snippet, "Todo List");

        // substring inside the URL, case-insensitive ("/todos/")
        let hits = index.search(&conn, "p1", "/TODOS/", None);
        assert!(hits.unwrap().is_empty(), "no interface has /todos/ in this fixture");
        let hits = index.search(&conn, "p1", "/POSTS", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i3");
        assert_eq!(hits[0].field, "url");
        assert_eq!(hits[0].snippet, "https://api.example.com/posts");

        // Chinese substring hits the name and keeps the original text
        let hits = index.search(&conn, "p1", "用户", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i2");
        assert_eq!(hits[0].field, "name");
        assert_eq!(hits[0].snippet, "获取用户列表");

        // URL fixture that really contains /todos/ (direct db write bypasses the command layer, so invalidate)
        insert(&conn, &spec("i4", "Create Todo", "POST", "https://api.example.com/todos/"));
        index.invalidate();
        let hits = index.search(&conn, "p1", "/todos/", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i4");
        assert_eq!(hits[0].field, "url");
    }

    #[test]
    fn each_field_hits_once_with_expected_snippet() {
        let (conn, mut index) = setup();
        let mut s = spec("i1", "查询用户详情", "POST", "https://api.example.com/v2/users/42");
        s.description = format!("{}限流{}", "前".repeat(40), "后".repeat(40));
        s.params = vec![
            KV::pair("pageSize", "50"),
            KV::pair("page", "1"),
            KV::pair("emptyVal", ""),
            KV { key: "pageToken".into(), value: "abc".into(), description: String::new(), enabled: false, secret: false },
            KV { key: "   ".into(), value: "blank".into(), description: String::new(), enabled: true, secret: false },
        ];
        s.headers = vec![
            KV::pair("X-Trace-Id", "trace-1"),
            KV::pair("X-Trace-Extra", "ignored-second"),
            KV { key: "X-Debug-Off".into(), value: "1".into(), description: String::new(), enabled: false, secret: false },
        ];
        insert(&conn, &s);

        // name: original text as snippet, the other SearchHit fields are filled from the interface
        let hits = index.search(&conn, "p1", "用户详情", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i1");
        assert_eq!(hits[0].name, "查询用户详情");
        assert_eq!(hits[0].method, "POST");
        assert_eq!(hits[0].url, "https://api.example.com/v2/users/42");
        assert_eq!(hits[0].folder_id, None);
        assert_eq!(hits[0].field, "name");
        assert_eq!(hits[0].snippet, "查询用户详情");

        // url
        let hits = index.search(&conn, "p1", "/V2/USERS", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "url");
        assert_eq!(hits[0].snippet, "https://api.example.com/v2/users/42");

        // method: case-insensitive equality only, never substring
        let hits = index.search(&conn, "p1", "post", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "method");
        assert_eq!(hits[0].snippet, "POST");
        assert!(index.search(&conn, "p1", "pos", None).unwrap().is_empty());

        // description: ~30 chars of context on both sides, ellipses on clipped sides
        let hits = index.search(&conn, "p1", "限流", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "description");
        let snip = &hits[0].snippet;
        assert!(snip.starts_with('…') && snip.ends_with('…'), "snippet = {snip}");
        assert!(snip.contains("限流"));
        assert_eq!(snip.chars().count(), 1 + 30 + 2 + 30 + 1);
        assert_eq!(snip.chars().filter(|c| *c == '…').count(), 2);

        // param: case-insensitive key substring, first enabled match only, snippet is key=value
        let hits = index.search(&conn, "p1", "PAGE", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "param");
        assert_eq!(hits[0].snippet, "pageSize=50");
        // key without a value falls back to the bare key
        let hits = index.search(&conn, "p1", "emptyval", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "param");
        assert_eq!(hits[0].snippet, "emptyVal");
        // disabled params and values (not keys) never match
        assert!(index.search(&conn, "p1", "pagetoken", None).unwrap().is_empty());
        assert!(index.search(&conn, "p1", "blank", None).unwrap().is_empty());

        // header: case-insensitive key substring, first enabled match only
        let hits = index.search(&conn, "p1", "x-trace", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].field, "header");
        assert_eq!(hits[0].snippet, "X-Trace-Id=trace-1");
        assert!(index.search(&conn, "p1", "x-debug", None).unwrap().is_empty());
    }

    #[test]
    fn multi_field_hit_order_and_name_group_priority() {
        let (conn, mut index) = setup();
        // inserted first: url/description/param/header hit "order", but not name
        let mut first = spec("i1", "Get Cart", "POST", "https://api.example.com/orders");
        first.description = "order 相关说明".into();
        first.params = vec![KV::pair("orderId", "7")];
        first.headers = vec![KV::pair("X-Order-Token", "t")];
        insert(&conn, &first);
        // inserted second: name hit only
        insert(&conn, &spec("i2", "Order Detail", "GET", "https://api.example.com/detail"));
        // inserted third: url-only hit, must sort after every hit of the name-hit interface i2
        insert(&conn, &spec("i3", "Cart Detail", "GET", "https://api.example.com/orders/cart"));

        let hits = index.search(&conn, "p1", "order", None).unwrap();
        let ids: Vec<&str> = hits.iter().map(|h| h.interface_id.as_str()).collect();
        assert_eq!(ids, vec!["i2", "i1", "i1", "i1", "i1", "i3"]);
        let fields: Vec<&str> = hits.iter().map(|h| h.field.as_str()).collect();
        assert_eq!(fields, vec!["name", "url", "description", "param", "header", "url"]);
        assert_eq!(hits[1].snippet, "https://api.example.com/orders");
        assert_eq!(hits[3].snippet, "orderId=7");
        assert_eq!(hits[4].snippet, "X-Order-Token=t");
        assert_eq!(hits[5].snippet, "https://api.example.com/orders/cart");

        // same interface hitting four fields: method > description > param > header, one hit each
        let (conn2, mut index2) = setup();
        let mut m = spec("m1", "Login", "POST", "https://api.example.com/auth");
        m.description = "post credentials".into();
        m.params = vec![KV::pair("postId", "1"), KV::pair("postMode", "2")];
        m.headers = vec![KV::pair("X-Post", "a"), KV::pair("X-Post-2", "b")];
        insert(&conn2, &m);
        let hits = index2.search(&conn2, "p1", "post", None).unwrap();
        let fields: Vec<&str> = hits.iter().map(|h| h.field.as_str()).collect();
        assert_eq!(fields, vec!["method", "description", "param", "header"]);
        assert_eq!(hits[2].snippet, "postId=1");
        assert_eq!(hits[3].snippet, "X-Post=a");
    }

    #[test]
    fn limit_defaults_and_clamps() {
        let (conn, mut index) = setup();
        for i in 0..120 {
            // i0..i99 hit "item" in name+url (200 hits); i100..i119 hit it in the url only (20 hits)
            let name = if i < 100 { format!("Item {i}") } else { format!("Product {i}") };
            let s = spec(&format!("i{i}"), &name, "GET", &format!("https://api.example.com/item/{i}"));
            insert(&conn, &s);
        }
        // 100×(name+url) + 20×url = 220 candidates
        assert_eq!(index.search(&conn, "p1", "item", Some(9999)).unwrap().len(), 200);
        assert_eq!(index.search(&conn, "p1", "item", None).unwrap().len(), 50);
        assert_eq!(index.search(&conn, "p1", "item", Some(5)).unwrap().len(), 5);
        assert_eq!(index.search(&conn, "p1", "item", Some(0)).unwrap().len(), 1);
        assert_eq!(index.search(&conn, "p1", "item", Some(1)).unwrap().len(), 1);

        // name-hit interfaces come first: the 200 placeholders are exactly i0..i99, url-only ones are cut off
        let hits = index.search(&conn, "p1", "item", Some(9999)).unwrap();
        assert!(hits.iter().all(|h| h.interface_id != "i100" && h.interface_id != "i119"));
        assert_eq!(hits[0].interface_id, "i0");
        assert_eq!(hits[0].field, "name");
        assert_eq!(hits[1].interface_id, "i0");
        assert_eq!(hits[1].field, "url");
        assert_eq!(hits[2].interface_id, "i1");
        assert_eq!(hits[2].field, "name");
        assert_eq!(hits[199].interface_id, "i99");
        assert_eq!(hits[199].field, "url");

        // default limit 50 = interface order with field priority inside the name group (25 × 2)
        let hits = index.search(&conn, "p1", "item", None).unwrap();
        assert_eq!(hits[49].interface_id, "i24");
        assert_eq!(hits[49].field, "url");
    }

    #[test]
    fn index_rebuilds_after_writes_and_invalidation() {
        let (conn, mut index) = setup();
        insert(&conn, &spec("i1", "Old Name", "GET", "https://api.example.com/alpha"));
        insert(&conn, &spec("i2", "Second", "GET", "https://api.example.com/beta"));

        assert_eq!(index.search(&conn, "p1", "alpha", None).unwrap().len(), 1);
        assert!(index.search(&conn, "p1", "renamed", None).unwrap().is_empty());

        // update, then invalidate like save_interface does: cached copy stays stale until invalidated
        let mut updated = spec("i1", "Renamed", "GET", "https://api.example.com/alpha");
        db::upsert_interface(&conn, &mut updated).unwrap();
        assert!(index.search(&conn, "p1", "renamed", None).unwrap().is_empty());
        index.invalidate();
        assert!(index.search(&conn, "p1", "old name", None).unwrap().is_empty());
        let hits = index.search(&conn, "p1", "renamed", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].interface_id, "i1");
        assert_eq!(hits[0].name, "Renamed");

        // delete, then invalidate like delete_interface does
        assert_eq!(index.search(&conn, "p1", "beta", None).unwrap().len(), 1);
        db::delete_interface(&conn, "i2").unwrap();
        index.invalidate();
        assert!(index.search(&conn, "p1", "beta", None).unwrap().is_empty());

        // move into a folder, then invalidate like move_interface does
        let mut folder = Folder {
            id: "f1".into(),
            project_id: "p1".into(),
            parent_id: None,
            name: "目录".into(),
            sort_order: 0,
            created_at: 1,
            updated_at: 1,
        };
        db::upsert_folder(&conn, &mut folder).unwrap();
        assert_eq!(index.search(&conn, "p1", "alpha", None).unwrap()[0].folder_id, None);
        db::move_interface(&conn, "i1", Some("f1"), 2).unwrap();
        index.invalidate();
        let hits = index.search(&conn, "p1", "alpha", None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].folder_id.as_deref(), Some("f1"));
    }

    #[test]
    fn thousand_interfaces_search_is_fast() {
        let (conn, mut index) = setup();
        for i in 0..1000 {
            let name = if i % 10 == 0 { format!("Todo 任务 {i}") } else { format!("用户接口 {i}") };
            let mut s = spec(
                &format!("i{i}"),
                &name,
                if i % 3 == 0 { "POST" } else { "GET" },
                &format!("https://api.example.com/v1/items/{i}"),
            );
            s.description = format!("接口 {i} 的详细说明，用于验证搜索性能与片段截取。");
            s.params = vec![
                KV::pair("page", "1"),
                KV::pair("pageSize", "20"),
                KV::pair(&format!("filter{i}"), "x"),
            ];
            s.headers = vec![
                KV::pair("Authorization", "Bearer token"),
                KV::pair("X-Trace-Id", &format!("trace-{i}")),
                KV::pair("X-Request-Id", "req"),
            ];
            insert(&conn, &s);
        }

        let queries = ["todo", "用户", "items/999", "post", "pageSize", "x-trace", "zzz-absent"];

        let t0 = Instant::now();
        let first = index.search(&conn, "p1", queries[0], None).unwrap();
        let build_time = t0.elapsed();
        assert_eq!(first.len(), 50);
        assert!(first.iter().all(|h| h.field == "name"));

        let t1 = Instant::now();
        let rounds = 20u32;
        for _ in 0..rounds {
            for q in queries {
                let hits = index.search(&conn, "p1", q, Some(200)).unwrap();
                if q == "zzz-absent" {
                    assert!(hits.is_empty());
                } else {
                    assert!(!hits.is_empty(), "query {q} returned no hits");
                }
            }
        }
        let per_query = t1.elapsed() / (rounds * queries.len() as u32);
        eprintln!(
            "[search bench] 1,000 接口：首次搜索(含建索引) {build_time:?}，平均单次搜索 {per_query:?}"
        );
        // Loose thresholds so a slow debug machine never flakes.
        assert!(build_time.as_millis() < 2000, "index build too slow: {build_time:?}");
        assert!(per_query.as_millis() < 500, "search too slow: {per_query:?}");
    }
}
