//! P0-2 数据备份恢复与全量迁移包。
//!
//! - 备份列表：扫描数据目录下的 `pulse.db*.bak`（升级前 / 启动自动 / 恢复前保护）。
//! - 一键恢复：校验备份文件 → 自动保留当前库 → 替换 `pulse.db` 并清理 `-wal/-shm` → 前端重启应用。
//! - 全量迁移包：导出一个目录（`pulse.db` + `blobs/` + `selftest-images/` + `pulse-backup.json` 清单），
//!   用于换机 / 内网拷给同事；导入时同样先保护当前库，再替换并重启。
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::{PulseError, PulseResult};

const MANIFEST_FILE: &str = "pulse-backup.json";
const DB_FILE: &str = "pulse.db";
const BEFORE_RESTORE_FILE: &str = "pulse.db.before-restore.bak";
const FULL_BACKUP_FORMAT: &str = "pulse-full-backup";
const FULL_BACKUP_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub name: String,
    pub path: String,
    pub size: i64,
    pub modified_at: i64,
    /// upgrade | auto | before-restore | other
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullBackupManifest {
    pub format: String,
    pub version: u32,
    pub created_at: i64,
    pub app_version: String,
    pub includes_history: bool,
    pub db_size: i64,
    pub blob_files: usize,
    pub selftest_images: usize,
}

/// 校验一个备份文件是否为可用的 Pulse SQLite 数据库；返回其 schema 版本号。
pub fn validate_backup(path: &Path) -> PulseResult<i64> {
    if !path.is_file() {
        return Err(PulseError::BadInput(format!("备份文件不存在：{}", path.display())));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| PulseError::BadInput(format!("无法打开备份文件：{e}")))?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| PulseError::BadInput(format!("备份文件校验失败：{e}")))?;
    if integrity.to_ascii_lowercase() != "ok" {
        return Err(PulseError::BadInput(format!("备份文件完整性校验未通过：{integrity}")));
    }
    let has_projects: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'projects'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| PulseError::BadInput(format!("备份文件结构异常：{e}")))?;
    if has_projects == 0 {
        return Err(PulseError::BadInput("备份文件不是有效的 Pulse 数据库（缺少 projects 表）".into()));
    }
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| PulseError::BadInput(format!("读取备份版本失败：{e}")))?;
    if version > db::SCHEMA_VERSION {
        return Err(PulseError::BadInput(format!(
            "备份文件来自更新版本的 Pulse（schema v{version}，当前仅支持到 v{}）",
            db::SCHEMA_VERSION
        )));
    }
    Ok(version)
}

/// 扫描数据目录下可恢复的备份文件（`pulse.db.bak` / `pulse.db.auto.bak` / `pulse.db.before-restore.bak` 等）。
pub fn list_backups(data_dir: &Path) -> Vec<BackupEntry> {
    let mut out: Vec<BackupEntry> = Vec::new();
    let Ok(entries) = fs::read_dir(data_dir) else { return out };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("pulse.db") || !name.ends_with(".bak") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let kind = match name.as_str() {
            "pulse.db.bak" => "upgrade",
            "pulse.db.auto.bak" => "auto",
            "pulse.db.before-restore.bak" => "before-restore",
            _ => "other",
        };
        out.push(BackupEntry {
            name,
            path: entry.path().to_string_lossy().to_string(),
            size: meta.len() as i64,
            modified_at,
            kind: kind.to_string(),
        });
    }
    // 最新修改的排在前面
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out
}

/// 用 `source` 替换当前数据库（就地热恢复）：
/// 1. 校验备份 → 2. 快照当前库到 `pulse.db.before-restore.bak` → 3. 释放旧连接（Windows 文件锁）
/// → 4. 清理 WAL 边车并原子替换文件 → 5. 重新打开连接并跑一次迁移检查。
/// 调用后内存缓存（搜索索引 / JSON 文档缓存）已过期，前端会重启应用。
pub fn restore_database_live(conn: &mut Connection, data_dir: &Path, source: &Path) -> PulseResult<()> {
    validate_backup(source)?;
    let current = data_dir.join(DB_FILE);
    if source.exists() && source.canonicalize().ok() == current.canonicalize().ok() {
        return Err(PulseError::BadInput("不能用当前正在使用的数据库文件覆盖自身".into()));
    }
    // 先保留当前库，恢复出错还能找回
    let protect = data_dir.join(BEFORE_RESTORE_FILE);
    db::backup_to(conn, &protect)?;
    // 关键：先关闭旧连接并换成内存占位库，否则 Windows 下文件被映射无法替换
    let placeholder = Connection::open_in_memory()?;
    let old = std::mem::replace(conn, placeholder);
    drop(old);
    // 先复制到临时文件再原子重命名，避免半截写入
    let tmp = data_dir.join("pulse.db.restore-tmp");
    fs::copy(source, &tmp)?;
    for suffix in ["pulse.db-wal", "pulse.db-shm"] {
        let sidecar = data_dir.join(suffix);
        if sidecar.exists() {
            let _ = fs::remove_file(sidecar);
        }
    }
    let result = fs::rename(&tmp, &current);
    if let Err(e) = result {
        // 极端情况下把原库恢复回连接，保持应用可用
        if let Ok(reopened) = Connection::open(&current) {
            *conn = reopened;
        }
        return Err(e.into());
    }
    // 重新打开并确保 schema 已升级到当前版本（旧备份会自动迁移）
    let reopened = Connection::open(&current)?;
    reopened.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
    db::init(&reopened)?;
    *conn = reopened;
    Ok(())
}

fn copy_dir_files(from: &Path, to: &Path) -> PulseResult<usize> {
    if !from.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(to)?;
    let mut count = 0usize;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_file() {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
            count += 1;
        }
    }
    Ok(count)
}

/// 全量数据包导出到目录：pulse.db 快照 + blobs/ + selftest-images/ + 清单。
pub fn export_full_backup(
    conn: &Connection,
    data_dir: &Path,
    target_dir: &Path,
    include_history: bool,
    app_version: &str,
) -> PulseResult<FullBackupManifest> {
    if target_dir.as_os_str().is_empty() {
        return Err(PulseError::BadInput("导出目录不能为空".into()));
    }
    if data_dir.canonicalize().ok() == target_dir.canonicalize().ok() {
        return Err(PulseError::BadInput("导出目录不能是当前数据目录".into()));
    }
    fs::create_dir_all(target_dir)?;
    let target_db = target_dir.join(DB_FILE);
    db::backup_to(conn, &target_db)?;
    if !include_history {
        // 在导出副本上删除历史，再 VACUUM 压缩体积（不动源库）
        let copy = Connection::open(&target_db)?;
        copy.execute("DELETE FROM history", [])?;
        copy.execute_batch("VACUUM")?;
    }
    let blobs = copy_dir_files(&data_dir.join("blobs"), &target_dir.join("blobs"))?;
    let images = copy_dir_files(&data_dir.join("selftest-images"), &target_dir.join("selftest-images"))?;
    let db_size = fs::metadata(&target_db).map(|m| m.len() as i64).unwrap_or(0);
    let manifest = FullBackupManifest {
        format: FULL_BACKUP_FORMAT.into(),
        version: FULL_BACKUP_VERSION,
        created_at: chrono::Utc::now().timestamp_millis(),
        app_version: app_version.to_string(),
        includes_history: include_history,
        db_size,
        blob_files: blobs,
        selftest_images: images,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| PulseError::Other(e.to_string()))?;
    fs::write(target_dir.join(MANIFEST_FILE), manifest_json)?;
    Ok(manifest)
}

/// 从目录导入全量数据包：校验清单与数据库 → 保护当前库 → 替换数据库 → 覆盖 blobs / 自测截图。
pub fn import_full_backup(conn: &mut Connection, data_dir: &Path, source_dir: &Path) -> PulseResult<FullBackupManifest> {
    if !source_dir.is_dir() {
        return Err(PulseError::BadInput("全量数据包目录不存在".into()));
    }
    if data_dir.canonicalize().ok() == source_dir.canonicalize().ok() {
        return Err(PulseError::BadInput("不能从当前数据目录自身导入".into()));
    }
    let manifest_path = source_dir.join(MANIFEST_FILE);
    let manifest_text = fs::read_to_string(&manifest_path)
        .map_err(|_| PulseError::BadInput(format!("目录内缺少 {MANIFEST_FILE}，不是 Pulse 全量数据包")))?;
    let manifest: FullBackupManifest = serde_json::from_str(&manifest_text)
        .map_err(|e| PulseError::BadInput(format!("数据包清单格式错误：{e}")))?;
    if manifest.format != FULL_BACKUP_FORMAT {
        return Err(PulseError::BadInput("数据包格式标识不匹配".into()));
    }
    if manifest.version > FULL_BACKUP_VERSION {
        return Err(PulseError::BadInput("数据包版本高于当前应用支持的版本".into()));
    }
    let source_db = source_dir.join(DB_FILE);
    restore_database_live(conn, data_dir, &source_db)?;
    copy_dir_files(&source_dir.join("blobs"), &data_dir.join("blobs"))?;
    copy_dir_files(&source_dir.join("selftest-images"), &data_dir.join("selftest-images"))?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Project;
    use std::path::PathBuf;
    use uuid::Uuid;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pulse_backup_{tag}_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn project(id: &str, name: &str) -> Project {
        Project {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            icon: String::new(),
            created_at: 1,
            updated_at: 1,
            interface_count: 0,
            environment_count: 0,
        }
    }

    fn open_db(path: &Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;").unwrap();
        db::init(&conn).unwrap();
        conn
    }

    #[test]
    fn validate_rejects_non_sqlite_files() {
        let dir = temp_dir("validate");
        let bad = dir.join("bad.bak");
        fs::write(&bad, b"not a sqlite database").unwrap();
        assert!(validate_backup(&bad).is_err());
        assert!(validate_backup(&dir.join("missing.bak")).is_err());
    }

    #[test]
    fn restore_database_keeps_protection_backup_and_switches_content() {
        let data_dir = temp_dir("restore-data");
        let other_dir = temp_dir("restore-src");
        let live_path = data_dir.join("pulse.db");
        let mut conn = open_db(&live_path);
        db::insert_project(&conn, &project("a", "当前项目")).unwrap();

        // 构造一个含“恢复目标”项目的备份文件（VACUUM INTO 生成单文件快照）
        let src_conn = open_db(&other_dir.join("src.db"));
        db::insert_project(&src_conn, &project("b", "备份项目")).unwrap();
        let backup_file = data_dir.join("pulse.db.manual.bak");
        db::backup_to(&src_conn, &backup_file).unwrap();
        drop(src_conn);

        restore_database_live(&mut conn, &data_dir, &backup_file).unwrap();

        let projects = db::list_projects(&conn).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "备份项目");

        // 原库被保留到 before-restore 备份里
        let protected = Connection::open(data_dir.join(BEFORE_RESTORE_FILE)).unwrap();
        let old = db::list_projects(&protected).unwrap();
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].name, "当前项目");

        // 备份列表能扫描到保护备份与手动备份
        let entries = list_backups(&data_dir);
        assert!(entries.iter().any(|e| e.name == "pulse.db.before-restore.bak" && e.kind == "before-restore"));
        assert!(entries.iter().any(|e| e.name == "pulse.db.manual.bak" && e.kind == "other"));
    }

    #[test]
    fn full_backup_roundtrip_copies_db_blobs_and_images() {
        let src_dir = temp_dir("full-src");
        let src_conn = open_db(&src_dir.join("pulse.db"));
        db::insert_project(&src_conn, &project("p1", "源项目")).unwrap();
        db::insert_history(
            &src_conn,
            &db::NewHistory {
                id: "h1",
                project_id: Some("p1"),
                interface_id: None,
                name: "历史",
                method: "GET",
                url: "https://example.local",
                request_json: "{}",
                resolved_request_json: "",
                status: Some(200),
                ttfb_ms: 1.0,
                total_ms: 1.0,
                size_bytes: 1,
                error: None,
                created_at: 1,
            },
        )
        .unwrap();
        fs::create_dir_all(src_dir.join("blobs")).unwrap();
        fs::write(src_dir.join("blobs").join("abc.bin"), b"blob-data").unwrap();
        fs::create_dir_all(src_dir.join("selftest-images")).unwrap();
        fs::write(src_dir.join("selftest-images").join("img.png"), b"png").unwrap();

        let export_dir = temp_dir("full-export");
        fs::remove_dir_all(&export_dir).unwrap(); // 导出时应自行创建目标目录
        let manifest = export_full_backup(&src_conn, &src_dir, &export_dir, false, "0.1.1").unwrap();
        assert_eq!(manifest.blob_files, 1);
        assert_eq!(manifest.selftest_images, 1);
        assert!(export_dir.join(MANIFEST_FILE).is_file());
        assert!(export_dir.join("blobs").join("abc.bin").is_file());
        assert!(export_dir.join("selftest-images").join("img.png").is_file());
        // 不含历史时导出副本中历史已清空，源库不受影响
        {
            let copy = Connection::open(export_dir.join("pulse.db")).unwrap();
            let n: i64 = copy.query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0)).unwrap();
            assert_eq!(n, 0);
            let src_n: i64 = src_conn.query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0)).unwrap();
            assert_eq!(src_n, 1);
        }

        // 导入到全新数据目录
        let dst_dir = temp_dir("full-dst");
        let mut dst_conn = open_db(&dst_dir.join("pulse.db"));
        db::insert_project(&dst_conn, &project("x", "旧数据")).unwrap();
        let imported = import_full_backup(&mut dst_conn, &dst_dir, &export_dir).unwrap();
        assert_eq!(imported.app_version, "0.1.1");
        let projects = db::list_projects(&dst_conn).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].name, "源项目");
        assert!(dst_dir.join("blobs").join("abc.bin").is_file());
        assert!(dst_dir.join("selftest-images").join("img.png").is_file());
    }

    #[test]
    fn restore_rejects_self_and_invalid_source() {
        let dir = temp_dir("restore-guard");
        let path = dir.join("pulse.db");
        let mut conn = open_db(&path);
        db::insert_project(&conn, &project("a", "A")).unwrap();
        assert!(restore_database_live(&mut conn, &dir, &path).is_err());
        let bad = dir.join("bad.bak");
        fs::write(&bad, b"x").unwrap();
        assert!(restore_database_live(&mut conn, &dir, &bad).is_err());
    }
}
