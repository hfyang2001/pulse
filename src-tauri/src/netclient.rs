//! Phase C: 扩展网络设置（代理 / CA / 客户端证书 / 连接超时 / 备份 / 历史上限）与 HTTP 客户端构建。
use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::{PulseError, PulseResult};

const KEY_PROXY_MODE: &str = "ext.proxy_mode";
const KEY_PROXY_URL: &str = "ext.proxy_url";
const KEY_PROXY_BYPASS: &str = "ext.proxy_bypass";
const KEY_CONNECT_TIMEOUT: &str = "ext.connect_timeout_ms";
const KEY_CA_CERT: &str = "ext.ca_cert_path";
const KEY_CLIENT_CERT: &str = "ext.client_cert_path";
const KEY_CLIENT_CERT_PASSWORD: &str = "ext.client_cert_password";
const KEY_AUTO_BACKUP: &str = "ext.auto_backup";
const KEY_HISTORY_LIMIT: &str = "ext.history_limit";

const MAX_CONNECT_TIMEOUT_MS: i64 = 600_000;
const MIN_HISTORY_LIMIT: i64 = 50;
const MAX_HISTORY_LIMIT: i64 = 100_000;

fn default_true() -> bool {
    true
}
fn default_proxy_mode() -> String {
    "system".into()
}
fn default_connect_timeout() -> i64 {
    10_000
}
fn default_history_limit() -> i64 {
    2000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtSettings {
    /// "system" | "none" | "custom"
    pub proxy_mode: String,
    /// 例如 http://127.0.0.1:7890 ；支持内嵌 user:pass@ 认证
    pub proxy_url: String,
    /// 逗号分隔的绕过主机（如 localhost,127.0.0.1,.internal）
    pub proxy_bypass: String,
    /// 连接超时（ms，0 表示不额外限制）
    pub connect_timeout_ms: i64,
    /// 自定义根证书 PEM 路径
    pub ca_cert_path: String,
    /// 客户端证书（PKCS#12 .p12/.pfx）路径
    pub client_cert_path: String,
    #[serde(default)]
    pub client_cert_password: String,
    /// 启动时自动备份数据库（保留 pulse.db.auto.bak）
    #[serde(default = "default_true")]
    pub auto_backup: bool,
    /// 历史记录保留条数
    #[serde(default = "default_history_limit")]
    pub history_limit: i64,
}

impl Default for ExtSettings {
    fn default() -> Self {
        Self {
            proxy_mode: default_proxy_mode(),
            proxy_url: String::new(),
            proxy_bypass: String::new(),
            connect_timeout_ms: default_connect_timeout(),
            ca_cert_path: String::new(),
            client_cert_path: String::new(),
            client_cert_password: String::new(),
            auto_backup: true,
            history_limit: default_history_limit(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataInfo {
    pub db_path: String,
    pub db_size: i64,
    pub blob_count: usize,
    pub blob_size: i64,
    pub backup_exists: bool,
    pub data_dir: String,
}

fn normalize_proxy_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" => "none".into(),
        "custom" => "custom".into(),
        "system" => "system".into(),
        _ => "system".into(),
    }
}

fn parse_bool_setting(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// 规范化并夹紧设置值：非法代理模式回落 system，超时 0..=600000，历史上限 50..=100000。
fn normalize_settings(mut s: ExtSettings) -> ExtSettings {
    s.proxy_mode = normalize_proxy_mode(&s.proxy_mode);
    s.proxy_url = s.proxy_url.trim().to_string();
    // 绕过主机兼容中文逗号 / 换行 / 分号分隔，统一规范成英文逗号分隔
    let bypass_parts: Vec<String> = s
        .proxy_bypass
        .split(|c| c == ',' || c == '，' || c == '\n' || c == '\r' || c == ';')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    s.proxy_bypass = bypass_parts.join(",");
    s.connect_timeout_ms = s.connect_timeout_ms.clamp(0, MAX_CONNECT_TIMEOUT_MS);
    s.ca_cert_path = s.ca_cert_path.trim().to_string();
    s.client_cert_path = s.client_cert_path.trim().to_string();
    s.history_limit = s.history_limit.clamp(MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT);
    s
}

fn read_setting(conn: &Connection, key: &str) -> PulseResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get::<_, String>(0))
        .optional()?)
}

/// 读取扩展设置；缺失或非法值回落默认值。
pub fn load_ext_settings(conn: &Connection) -> PulseResult<ExtSettings> {
    let mut s = ExtSettings::default();

    if let Some(raw) = read_setting(conn, KEY_PROXY_MODE)? {
        let mode = normalize_proxy_mode(&raw);
        s.proxy_mode = mode;
    }
    if let Some(raw) = read_setting(conn, KEY_PROXY_URL)? {
        s.proxy_url = raw.trim().to_string();
    }
    if let Some(raw) = read_setting(conn, KEY_PROXY_BYPASS)? {
        s.proxy_bypass = raw.trim().to_string();
    }
    if let Some(raw) = read_setting(conn, KEY_CONNECT_TIMEOUT)? {
        if let Ok(v) = raw.trim().parse::<i64>() {
            s.connect_timeout_ms = v;
        }
    }
    s.connect_timeout_ms = s.connect_timeout_ms.clamp(0, MAX_CONNECT_TIMEOUT_MS);
    if let Some(raw) = read_setting(conn, KEY_CA_CERT)? {
        s.ca_cert_path = raw.trim().to_string();
    }
    if let Some(raw) = read_setting(conn, KEY_CLIENT_CERT)? {
        s.client_cert_path = raw.trim().to_string();
    }
    if let Some(raw) = read_setting(conn, KEY_CLIENT_CERT_PASSWORD)? {
        s.client_cert_password = raw;
    }
    if let Some(raw) = read_setting(conn, KEY_AUTO_BACKUP)? {
        if let Some(v) = parse_bool_setting(&raw) {
            s.auto_backup = v;
        }
    }
    if let Some(raw) = read_setting(conn, KEY_HISTORY_LIMIT)? {
        if let Ok(v) = raw.trim().parse::<i64>() {
            s.history_limit = v;
        }
    }
    s.history_limit = s.history_limit.clamp(MIN_HISTORY_LIMIT, MAX_HISTORY_LIMIT);

    Ok(s)
}

/// 校验、夹紧并写入扩展设置（持久化在已有 settings 表）。
pub fn save_ext_settings(conn: &Connection, settings: &ExtSettings) -> PulseResult<()> {
    let s = normalize_settings(settings.clone());
    let pairs: [(&str, String); 9] = [
        (KEY_PROXY_MODE, s.proxy_mode),
        (KEY_PROXY_URL, s.proxy_url),
        (KEY_PROXY_BYPASS, s.proxy_bypass),
        (KEY_CONNECT_TIMEOUT, s.connect_timeout_ms.to_string()),
        (KEY_CA_CERT, s.ca_cert_path),
        (KEY_CLIENT_CERT, s.client_cert_path),
        (KEY_CLIENT_CERT_PASSWORD, s.client_cert_password),
        (KEY_AUTO_BACKUP, if s.auto_backup { "1".into() } else { "0".into() }),
        (KEY_HISTORY_LIMIT, s.history_limit.to_string()),
    ];
    db::with_tx(conn, |c| {
        for (key, value) in &pairs {
            c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        Ok(())
    })
}

/// 按扩展设置 + 请求级重定向 / SSL 选项构建 reqwest 客户端。
pub fn create_client(settings: &ExtSettings, follow_redirects: bool, ssl_verify: bool) -> PulseResult<Client> {
    let redirect = if follow_redirects {
        reqwest::redirect::Policy::limited(10)
    } else {
        reqwest::redirect::Policy::none()
    };
    let mut builder = Client::builder()
        .user_agent(format!("Pulse/{} (local API client)", env!("CARGO_PKG_VERSION")))
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(redirect);

    if !ssl_verify {
        builder = builder.danger_accept_invalid_certs(true);
    }

    // 代理：支持 http://、https://、socks5://、socks5h://；URL 内可带 user:pass@ 代理认证
    match normalize_proxy_mode(&settings.proxy_mode).as_str() {
        "none" => {
            builder = builder.no_proxy();
        }
        "custom" => {
            let url = settings.proxy_url.trim();
            if url.is_empty() {
                return Err(PulseError::BadInput("自定义代理地址不能为空".into()));
            }
            let lower = url.to_ascii_lowercase();
            if !(lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("socks5://")
                || lower.starts_with("socks5h://")
                || lower.starts_with("socks4://"))
            {
                return Err(PulseError::BadInput(
                    "代理地址需以 http://、https://、socks5:// 或 socks5h:// 开头（如 socks5://127.0.0.1:1080 或 http://user:pass@127.0.0.1:7890）".into(),
                ));
            }
            let mut proxy = reqwest::Proxy::all(url)
                .map_err(|e| PulseError::BadInput(format!("代理地址无效：{e}")))?;
            let bypass = settings.proxy_bypass.trim();
            if !bypass.is_empty() {
                if let Some(no_proxy) = reqwest::NoProxy::from_string(bypass) {
                    proxy = proxy.no_proxy(Some(no_proxy));
                }
            }
            builder = builder.proxy(proxy);
        }
        _ => {
            // "system"：沿用 reqwest 默认的系统代理探测
        }
    }

    let timeout_ms = settings.connect_timeout_ms.clamp(0, MAX_CONNECT_TIMEOUT_MS);
    if timeout_ms > 0 {
        builder = builder.connect_timeout(Duration::from_millis(timeout_ms as u64));
    }

    let ca_path = settings.ca_cert_path.trim();
    if !ca_path.is_empty() {
        let bytes = std::fs::read(ca_path)
            .map_err(|e| PulseError::BadInput(format!("读取 CA 证书失败：{e}（{ca_path}）")))?;
        match reqwest::Certificate::from_pem_bundle(&bytes) {
            Ok(certs) if !certs.is_empty() => {
                for cert in certs {
                    builder = builder.add_root_certificate(cert);
                }
            }
            Ok(_) => {
                return Err(PulseError::BadInput(format!("解析 CA 证书失败：{ca_path} 中未找到有效证书")));
            }
            Err(bundle_err) => {
                // 兼容单证书 PEM 或 DER（.cer）文件
                let single = reqwest::Certificate::from_pem(&bytes)
                    .or_else(|_| reqwest::Certificate::from_der(&bytes));
                match single {
                    Ok(cert) => builder = builder.add_root_certificate(cert),
                    Err(_) => {
                        return Err(PulseError::BadInput(format!("解析 CA 证书失败：{bundle_err}")));
                    }
                }
            }
        }
    }

    let cert_path = settings.client_cert_path.trim();
    if !cert_path.is_empty() {
        let bytes = std::fs::read(cert_path)
            .map_err(|e| PulseError::BadInput(format!("读取客户端证书失败：{e}（{cert_path}）")))?;
        let identity = reqwest::Identity::from_pkcs12_der(&bytes, &settings.client_cert_password)
            .map_err(|_| PulseError::BadInput("客户端证书解析失败（请检查 PKCS#12 格式与密码）".into()))?;
        builder = builder.identity(identity);
    }

    builder.build().map_err(|e| PulseError::Other(format!("构建 HTTP 客户端失败：{e}")))
}

/// 客户端缓存键：包含影响连接行为的扩展设置与请求级选项。
pub fn cache_key(settings: &ExtSettings, follow_redirects: bool, ssl_verify: bool) -> String {
    format!(
        "proxy_mode={};proxy_url={};proxy_bypass={};connect_timeout_ms={};ca_cert_path={};client_cert_path={};client_cert_password={};follow_redirects={follow_redirects};ssl_verify={ssl_verify}",
        normalize_proxy_mode(&settings.proxy_mode),
        settings.proxy_url.trim(),
        settings.proxy_bypass.trim(),
        settings.connect_timeout_ms.clamp(0, MAX_CONNECT_TIMEOUT_MS),
        settings.ca_cert_path.trim(),
        settings.client_cert_path.trim(),
        settings.client_cert_password,
    )
}

/// 手动备份数据库到 target 路径（VACUUM INTO）。
pub fn backup_database(conn: &Connection, target: &str) -> PulseResult<String> {
    let target = target.trim();
    if target.is_empty() {
        return Err(PulseError::BadInput("备份路径不能为空".into()));
    }
    let path = Path::new(target);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    db::backup_to(conn, path)?;
    Ok(target.to_string())
}

pub fn data_info(conn: &Connection, data_dir: &Path) -> PulseResult<DataInfo> {
    let _ = conn;
    let db_path = data_dir.join("pulse.db");
    let db_size = std::fs::metadata(&db_path).map(|m| m.len() as i64).unwrap_or(0);

    let mut blob_count = 0usize;
    let mut blob_size = 0i64;
    let blobs_dir = data_dir.join("blobs");
    if let Ok(entries) = std::fs::read_dir(&blobs_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    blob_count += 1;
                    blob_size += meta.len() as i64;
                }
            }
        }
    }

    let backup_exists = data_dir.join("pulse.db.bak").exists();
    Ok(DataInfo {
        db_path: db_path.to_string_lossy().to_string(),
        db_size,
        blob_count,
        blob_size,
        backup_exists,
        data_dir: data_dir.to_string_lossy().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        conn
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pulse_netclient_{tag}_{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put_raw(conn: &Connection, key: &str, value: &str) {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .unwrap();
    }

    #[test]
    fn ext_settings_defaults_roundtrip_and_clamp() {
        let conn = setup();
        // 空表 → 默认值
        assert_eq!(load_ext_settings(&conn).unwrap(), ExtSettings::default());
        let d = ExtSettings::default();
        assert_eq!(d.proxy_mode, "system");
        assert_eq!(d.connect_timeout_ms, 10_000);
        assert!(d.auto_backup);
        assert_eq!(d.history_limit, 2000);

        // 保存 / 加载往返（trim + 规范化）
        let custom = ExtSettings {
            proxy_mode: " CUSTOM ".into(),
            proxy_url: " http://127.0.0.1:7890 ".into(),
            proxy_bypass: " localhost,.internal ".into(),
            connect_timeout_ms: 5000,
            ca_cert_path: " /tmp/ca.pem ".into(),
            client_cert_path: " /tmp/client.p12 ".into(),
            client_cert_password: "p@ss".into(),
            auto_backup: false,
            history_limit: 500,
        };
        save_ext_settings(&conn, &custom).unwrap();
        let loaded = load_ext_settings(&conn).unwrap();
        assert_eq!(
            loaded,
            ExtSettings {
                proxy_mode: "custom".into(),
                proxy_url: "http://127.0.0.1:7890".into(),
                proxy_bypass: "localhost,.internal".into(),
                connect_timeout_ms: 5000,
                ca_cert_path: "/tmp/ca.pem".into(),
                client_cert_path: "/tmp/client.p12".into(),
                client_cert_password: "p@ss".into(),
                auto_backup: false,
                history_limit: 500,
            }
        );

        // clamp：超时 0..=600000，历史上限 50..=100000
        save_ext_settings(
            &conn,
            &ExtSettings { proxy_mode: "bogus".into(), connect_timeout_ms: 9_999_999, history_limit: 1, ..Default::default() },
        )
        .unwrap();
        let clamped = load_ext_settings(&conn).unwrap();
        assert_eq!(clamped.proxy_mode, "system");
        assert_eq!(clamped.connect_timeout_ms, 600_000);
        assert_eq!(clamped.history_limit, 50);

        save_ext_settings(
            &conn,
            &ExtSettings { connect_timeout_ms: -100, history_limit: 999_999, ..Default::default() },
        )
        .unwrap();
        let clamped2 = load_ext_settings(&conn).unwrap();
        assert_eq!(clamped2.connect_timeout_ms, 0);
        assert_eq!(clamped2.history_limit, 100_000);
    }

    #[test]
    fn ext_settings_invalid_rows_fall_back() {
        let conn = setup();
        put_raw(&conn, KEY_PROXY_MODE, "evil");
        put_raw(&conn, KEY_CONNECT_TIMEOUT, "abc");
        put_raw(&conn, KEY_HISTORY_LIMIT, "many");
        put_raw(&conn, KEY_AUTO_BACKUP, "maybe");
        let s = load_ext_settings(&conn).unwrap();
        assert_eq!(s.proxy_mode, "system");
        assert_eq!(s.connect_timeout_ms, 10_000);
        assert_eq!(s.history_limit, 2000);
        assert!(s.auto_backup);

        put_raw(&conn, KEY_CONNECT_TIMEOUT, "-5");
        put_raw(&conn, KEY_HISTORY_LIMIT, "10");
        put_raw(&conn, KEY_AUTO_BACKUP, "0");
        put_raw(&conn, KEY_PROXY_MODE, "NONE");
        let s2 = load_ext_settings(&conn).unwrap();
        assert_eq!(s2.connect_timeout_ms, 0);
        assert_eq!(s2.history_limit, 50);
        assert!(!s2.auto_backup);
        assert_eq!(s2.proxy_mode, "none");

        put_raw(&conn, KEY_CONNECT_TIMEOUT, "99999999");
        put_raw(&conn, KEY_HISTORY_LIMIT, "99999999");
        put_raw(&conn, KEY_AUTO_BACKUP, "true");
        let s3 = load_ext_settings(&conn).unwrap();
        assert_eq!(s3.connect_timeout_ms, 600_000);
        assert_eq!(s3.history_limit, 100_000);
        assert!(s3.auto_backup);
    }

    #[test]
    fn create_client_defaults_and_modes() {
        let conn = setup();
        let _ = conn;
        assert!(create_client(&ExtSettings::default(), true, true).is_ok());
        assert!(create_client(&ExtSettings::default(), false, false).is_ok());

        let none = ExtSettings { proxy_mode: "none".into(), connect_timeout_ms: 0, ..Default::default() };
        assert!(create_client(&none, true, true).is_ok());

        let custom = ExtSettings {
            proxy_mode: "custom".into(),
            proxy_url: "http://127.0.0.1:7890".into(),
            proxy_bypass: "localhost,127.0.0.1,.internal".into(),
            ..Default::default()
        };
        assert!(create_client(&custom, true, true).is_ok());
    }

    #[test]
    fn create_client_rejects_bad_proxy_and_bad_cert_paths() {
        let empty_url = ExtSettings { proxy_mode: "custom".into(), proxy_url: "   ".into(), ..Default::default() };
        let err = create_client(&empty_url, true, true).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m == "自定义代理地址不能为空"), "got {err:?}");

        let bad_url = ExtSettings { proxy_mode: "custom".into(), proxy_url: "not a url".into(), ..Default::default() };
        let err = create_client(&bad_url, true, true).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m.starts_with("代理地址需以")), "got {err:?}");

        let missing_ca = ExtSettings { ca_cert_path: "Z:/definitely/missing/ca.pem".into(), ..Default::default() };
        let err = create_client(&missing_ca, true, true).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m.starts_with("读取 CA 证书失败：")), "got {err:?}");

        let missing_cert = ExtSettings { client_cert_path: "Z:/definitely/missing/client.p12".into(), ..Default::default() };
        let err = create_client(&missing_cert, true, true).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m.starts_with("读取客户端证书失败：")), "got {err:?}");

        let dir = temp_dir("badcert");
        let ca_file = dir.join("bad-ca.pem");
        std::fs::write(&ca_file, b"this is not a certificate").unwrap();
        let bad_ca = ExtSettings { ca_cert_path: ca_file.to_string_lossy().to_string(), ..Default::default() };
        let err = create_client(&bad_ca, true, true).unwrap_err();
        assert!(matches!(err, PulseError::BadInput(ref m) if m.starts_with("解析 CA 证书失败：")), "got {err:?}");

        let p12_file = dir.join("bad.p12");
        std::fs::write(&p12_file, b"not a pkcs12 file").unwrap();
        let bad_cert = ExtSettings {
            client_cert_path: p12_file.to_string_lossy().to_string(),
            client_cert_password: "wrong".into(),
            ..Default::default()
        };
        let err = create_client(&bad_cert, true, true).unwrap_err();
        assert!(
            matches!(err, PulseError::BadInput(ref m) if m == "客户端证书解析失败（请检查 PKCS#12 格式与密码）"),
            "got {err:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_key_is_sensitive_to_connection_settings() {
        let base = ExtSettings::default();
        assert_eq!(cache_key(&base, true, true), cache_key(&base.clone(), true, true));

        let custom_a = ExtSettings { proxy_mode: "custom".into(), proxy_url: "http://127.0.0.1:7890".into(), ..Default::default() };
        let custom_b = ExtSettings { proxy_mode: "custom".into(), proxy_url: "http://127.0.0.1:7891".into(), ..Default::default() };
        assert_ne!(cache_key(&base, true, true), cache_key(&custom_a, true, true));
        assert_ne!(cache_key(&custom_a, true, true), cache_key(&custom_b, true, true));

        let bypass = ExtSettings { proxy_bypass: "localhost".into(), ..custom_a.clone() };
        assert_ne!(cache_key(&custom_a, true, true), cache_key(&bypass, true, true));

        let none = ExtSettings { proxy_mode: "none".into(), ..Default::default() };
        assert_ne!(cache_key(&base, true, true), cache_key(&none, true, true));

        let timeout = ExtSettings { connect_timeout_ms: 3000, ..Default::default() };
        assert_ne!(cache_key(&base, true, true), cache_key(&timeout, true, true));

        assert_ne!(cache_key(&base, true, true), cache_key(&base, false, true));
        assert_ne!(cache_key(&base, true, true), cache_key(&base, true, false));

        let ca = ExtSettings { ca_cert_path: "/tmp/ca.pem".into(), ..Default::default() };
        assert_ne!(cache_key(&base, true, true), cache_key(&ca, true, true));

        let cert = ExtSettings { client_cert_path: "/tmp/c.p12".into(), client_cert_password: "a".into(), ..Default::default() };
        let cert2 = ExtSettings { client_cert_password: "b".into(), ..cert.clone() };
        assert_ne!(cache_key(&cert, true, true), cache_key(&cert2, true, true));
    }

    #[test]
    fn backup_database_creates_file_and_validates_target() {
        let conn = setup();
        let dir = temp_dir("backup");
        let target = dir.join("nested").join("pulse-backup.db");
        let target_str = target.to_string_lossy().to_string();
        let returned = backup_database(&conn, &target_str).unwrap();
        assert_eq!(returned, target_str);
        assert!(target.exists());
        let size = std::fs::metadata(&target).unwrap().len();
        assert!(size > 0);

        assert!(matches!(backup_database(&conn, "  "), Err(PulseError::BadInput(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_info_reports_sizes_and_backup_flag() {
        let conn = setup();
        let dir = temp_dir("info");
        std::fs::write(dir.join("pulse.db"), b"abc").unwrap();
        let blobs = dir.join("blobs");
        std::fs::create_dir_all(&blobs).unwrap();
        std::fs::write(blobs.join("b1"), b"1234").unwrap();
        std::fs::write(blobs.join("b2"), b"567").unwrap();

        let no_backup = data_info(&conn, &dir).unwrap();
        assert_eq!(no_backup.db_size, 3);
        assert_eq!(no_backup.blob_count, 2);
        assert_eq!(no_backup.blob_size, 7);
        assert!(!no_backup.backup_exists);
        assert_eq!(no_backup.db_path, dir.join("pulse.db").to_string_lossy().to_string());
        assert_eq!(no_backup.data_dir, dir.to_string_lossy().to_string());

        std::fs::write(dir.join("pulse.db.bak"), b"x").unwrap();
        let with_backup = data_info(&conn, &dir).unwrap();
        assert!(with_backup.backup_exists);

        // 目录不存在时不报错，计数为 0
        let empty_dir = dir.join("missing");
        let info = data_info(&conn, &empty_dir).unwrap();
        assert_eq!(info.db_size, 0);
        assert_eq!(info.blob_count, 0);
        assert_eq!(info.blob_size, 0);
        assert!(!info.backup_exists);

        // 仅用于类型检查 serde 输出 camelCase
        let json = serde_json::to_value(&no_backup).unwrap();
        assert_eq!(json, json!({"dbPath": no_backup.db_path, "dbSize": 3, "blobCount": 2, "blobSize": 7, "backupExists": false, "dataDir": no_backup.data_dir}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn proxy_url_is_validated_and_bypass_list_is_normalized() {
        // 自定义代理必须带受支持的协议前缀
        let err = create_client(&ExtSettings { proxy_mode: "custom".into(), proxy_url: String::new(), ..Default::default() }, true, true)
            .unwrap_err();
        assert!(err.to_string().contains("不能为空"), "{err}");
        let err = create_client(&ExtSettings { proxy_mode: "custom".into(), proxy_url: "127.0.0.1:7890".into(), ..Default::default() }, true, true)
            .unwrap_err();
        assert!(err.to_string().contains("socks5://"), "{err}");
        // http / https / socks5 / socks5h 均可用；URL 内可内嵌认证
        for url in ["http://user:pass@127.0.0.1:7890", "https://127.0.0.1:8443", "socks5://127.0.0.1:1080", "socks5h://user:pass@127.0.0.1:1080"] {
            assert!(create_client(&ExtSettings { proxy_mode: "custom".into(), proxy_url: url.into(), ..Default::default() }, true, true).is_ok(), "{url}");
        }

        // 绕过主机兼容中文逗号 / 换行 / 分号并规范化
        let conn = Connection::open_in_memory().unwrap();
        crate::db::init(&conn).unwrap();
        let settings = ExtSettings {
            proxy_mode: "custom".into(),
            proxy_url: "socks5://127.0.0.1:1080".into(),
            proxy_bypass: "localhost\n.internal，foo; bar ,, ".into(),
            ..Default::default()
        };
        save_ext_settings(&conn, &settings).unwrap();
        let loaded = load_ext_settings(&conn).unwrap();
        assert_eq!(loaded.proxy_bypass, "localhost,.internal,foo,bar");
    }

    #[tokio::test]
    async fn socks5_proxy_carries_http_requests_end_to_end() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        // 极简 SOCKS5 服务：完成无认证握手 + CONNECT 应答后直接返回一个 HTTP 响应
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut hdr = [0u8; 2];
            sock.read_exact(&mut hdr).await.unwrap();
            let mut methods = vec![0u8; hdr[1] as usize];
            sock.read_exact(&mut methods).await.unwrap();
            sock.write_all(&[0x05, 0x00]).await.unwrap();
            let mut req = [0u8; 4];
            sock.read_exact(&mut req).await.unwrap();
            match req[3] {
                0x01 => {
                    let mut a = [0u8; 4];
                    sock.read_exact(&mut a).await.unwrap();
                }
                0x03 => {
                    let mut l = [0u8; 1];
                    sock.read_exact(&mut l).await.unwrap();
                    let mut d = vec![0u8; l[0] as usize];
                    sock.read_exact(&mut d).await.unwrap();
                }
                0x04 => {
                    let mut a = [0u8; 16];
                    sock.read_exact(&mut a).await.unwrap();
                }
                _ => {}
            }
            let mut port = [0u8; 2];
            sock.read_exact(&mut port).await.unwrap();
            sock.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0]).await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 512];
            loop {
                let n = sock.read(&mut tmp).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nok")
                .await
                .unwrap();
            sock.flush().await.unwrap();
        });

        let settings = ExtSettings {
            proxy_mode: "custom".into(),
            proxy_url: format!("socks5://{addr}"),
            ..Default::default()
        };
        let client = create_client(&settings, false, true).unwrap();
        let resp = tokio::time::timeout(std::time::Duration::from_secs(8), client.get("http://192.0.2.10/ping").send())
            .await
            .expect("请求超时")
            .expect("SOCKS5 代理请求失败");
        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(resp.text().await.unwrap(), "ok");
    }
}
