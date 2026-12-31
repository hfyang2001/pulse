use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reqwest::Client;
use rusqlite::Connection;
use tauri::{AppHandle, Manager};
use tokio_util::sync::CancellationToken;

use crate::auth;
use crate::db;
use crate::error::PulseResult;
use crate::json_engine::JsonDoc;
use crate::search::SearchIndex;

pub struct JsonDocStore {
    docs: HashMap<String, Arc<JsonDoc>>,
    order: VecDeque<String>,
    /// 已收到但尚未展开/搜索的 JSON 原文（避免每条响应立即构建整棵节点树）
    pending: HashMap<String, Arc<str>>,
    pending_order: VecDeque<String>,
}

impl JsonDocStore {
    fn new() -> Self {
        Self { docs: HashMap::new(), order: VecDeque::new(), pending: HashMap::new(), pending_order: VecDeque::new() }
    }

    pub fn insert_pending(&mut self, id: String, text: Arc<str>) {
        self.pending.insert(id.clone(), text);
        self.pending_order.push_back(id);
        while self.pending_order.len() > 8 {
            if let Some(old) = self.pending_order.pop_front() {
                self.pending.remove(&old);
            }
        }
    }

    /// 按需获取 JSON 树文档：首次访问树/搜索时才执行 parse_doc，之后命中内存缓存。
    pub fn get_or_parse(&mut self, id: &str) -> crate::error::PulseResult<Arc<JsonDoc>> {
        if let Some(doc) = self.docs.get(id).cloned() {
            return Ok(doc);
        }
        let text = self
            .pending
            .remove(id)
            .ok_or_else(|| crate::error::PulseError::NotFound("JSON 文档缓存已过期，请重新发送请求".into()))?;
        self.pending_order.retain(|k| k != id);
        let doc = crate::json_engine::parse_doc(&text)?;
        self.insert(id.to_string(), doc);
        self.get(id).ok_or_else(|| crate::error::PulseError::Other("JSON 文档缓存写入失败".into()))
    }

    pub fn get(&self, id: &str) -> Option<Arc<JsonDoc>> {
        self.docs.get(id).cloned()
    }

    fn insert(&mut self, id: String, doc: JsonDoc) {
        self.docs.insert(id.clone(), Arc::new(doc));
        self.order.push_back(id);
        while self.order.len() > 6 {
            if let Some(old) = self.order.pop_front() {
                self.docs.remove(&old);
            }
        }
    }
}

pub struct AppState {
    pub db: Mutex<Connection>,
    /// Cache of HTTP clients keyed by netclient::cache_key (network settings + request options).
    pub clients: Mutex<HashMap<String, Client>>,
    pub cancels: Mutex<HashMap<String, CancellationToken>>,
    pub json_docs: Mutex<JsonDocStore>,
    pub search: Mutex<SearchIndex>,
    pub oauth_tokens: Mutex<auth::OAuthTokenCache>,
    pub blob_dir: PathBuf,
    #[allow(dead_code)]
    pub data_dir: PathBuf,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        let data_dir = app.path().app_data_dir()?;
        Self::with_data_dir(data_dir)
    }

    /// 以指定数据目录初始化状态（供无界面 CLI 复用，不依赖 Tauri AppHandle）。
    pub fn with_data_dir(data_dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&data_dir)?;
        let blob_dir = data_dir.join("blobs");
        std::fs::create_dir_all(&blob_dir)?;

        let db_path = data_dir.join("pulse.db");
        let conn = Connection::open(&db_path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        // Before upgrading a database that already holds MVP data, keep a consistent snapshot next to it.
        if db::needs_backup(&conn)? {
            let backup = data_dir.join("pulse.db.bak");
            db::backup_to(&conn, &backup)
                .map_err(|e| format!("数据库升级前备份失败，已中止启动以保护数据：{e}"))?;
        }
        db::init(&conn)?;

        // 初始化自定义 Node.js 可执行路径（脚本引擎查找优先级：settings.node_path > PULSE_NODE_PATH > PATH）
        if let Ok(settings) = db::get_settings(&conn) {
            crate::script::set_custom_node_path(&settings.node_path);
        }

        // 启动时按设置自动备份一份数据库快照（失败不影响启动）。
        if let Ok(ext) = crate::netclient::load_ext_settings(&conn) {
            if ext.auto_backup {
                let auto_backup = data_dir.join("pulse.db.auto.bak");
                let _ = db::backup_to(&conn, &auto_backup);
            }
        }
        let clients = HashMap::new();

        Ok(Self {
            db: Mutex::new(conn),
            clients: Mutex::new(clients),
            cancels: Mutex::new(HashMap::new()),
            json_docs: Mutex::new(JsonDocStore::new()),
            search: Mutex::new(SearchIndex::new()),
            oauth_tokens: Mutex::new(auth::OAuthTokenCache::new()),
            blob_dir,
            data_dir,
        })
    }

    /// Cached HTTP client honoring extended network settings (proxy / CA / client cert / connect timeout).
    pub fn client_for_settings(
        &self,
        ext: &crate::netclient::ExtSettings,
        follow_redirects: bool,
        ssl_verify: bool,
    ) -> PulseResult<Client> {
        let key = crate::netclient::cache_key(ext, follow_redirects, ssl_verify);
        let mut map = match self.clients.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(client) = map.get(&key) {
            return Ok(client.clone());
        }
        let client = crate::netclient::create_client(ext, follow_redirects, ssl_verify)?;
        if map.len() >= 16 {
            if let Some(oldest) = map.keys().next().cloned() {
                map.remove(&oldest);
            }
        }
        map.insert(key, client.clone());
        Ok(client)
    }

    /// Drop the cached interface search index; the next search rebuilds it from SQLite.
    pub fn invalidate_search(&self) {
        match self.search.lock() {
            Ok(mut index) => index.invalidate(),
            Err(poisoned) => poisoned.into_inner().invalidate(),
        }
    }
}
