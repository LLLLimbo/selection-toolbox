use super::{
    catalog::{WorkspaceContext, DB, PLATFORMS},
    files, on_worker, Owner,
};
use crate::{
    credentials::{MemorySecretStore, SecretStore, KEY_WORKSPACE_OWNER},
    db::Database,
    error::{CoreError, CoreResult},
    images::valid_name,
};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqliteConnectOptions, Connection, SqliteConnection};
use std::{collections::BTreeSet, fs, path::Path, sync::Arc};

async fn readonly(path: &Path) -> CoreResult<SqliteConnection> {
    files::check_closed_db(path).await?;
    let opts = SqliteConnectOptions::new().filename(path).read_only(true);
    Ok(SqliteConnection::connect_with(&opts).await?)
}

async fn tables(db: &mut SqliteConnection) -> CoreResult<Vec<String>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM main.sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*'",
    )
    .fetch_all(db)
    .await?;
    if tables
        .iter()
        .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    {
        return Err(CoreError::OwnerMismatch);
    }
    Ok(tables)
}

impl WorkspaceContext {
    /// A skipped upgrade can only replace a pristine account. Never rely on a
    /// UI snapshot of the queue to decide whether the database is empty.
    pub(super) async fn empty(&self) -> CoreResult<bool> {
        let store = self.secrets();
        if on_worker(move || {
            for key in PLATFORMS {
                if store.get_secret(key)?.is_some() {
                    return Ok(true);
                }
            }
            Ok(false)
        })
        .await?
        {
            return Ok(false);
        }
        let mut db = readonly(&self.database()).await?;
        if !matches!(super::inspect_schema(&mut db).await?, super::Disk::Bound(d) if d == self.owner.digest())
        {
            return Err(CoreError::OwnerMismatch);
        }
        for table in tables(&mut db).await? {
            if matches!(table.as_str(), "_sqlx_migrations" | "workspace_owner") {
                continue;
            }
            let any: bool = sqlx::query_scalar(&format!("SELECT EXISTS(SELECT 1 FROM [{table}])"))
                .fetch_one(&mut db)
                .await?;
            if any {
                db.close().await?;
                return Ok(false);
            }
        }
        db.close().await?;
        Ok(true)
    }
}

async fn snapshot(source: &Path, target: &Path) -> CoreResult<()> {
    let mut db = readonly(source).await?;
    let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(&mut db)
        .await?;
    let free: i64 = sqlx::query_scalar("PRAGMA freelist_count")
        .fetch_one(&mut db)
        .await?;
    let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
        .fetch_one(&mut db)
        .await?;
    let required = pages.saturating_sub(free).saturating_mul(page_size);
    let volume = target.parent().ok_or(CoreError::OwnerMismatch)?;
    if required <= 0 || fs2::available_space(volume)? < required as u64 {
        return Err(CoreError::Conflict("工作区可用空间不足".into()));
    }
    let path = target.to_str().ok_or(CoreError::OwnerMismatch)?;
    sqlx::query("VACUUM INTO ?")
        .bind(path)
        .execute(&mut db)
        .await?;
    // Check keys and counts before any forward migrations change the schema.
    sqlx::query("ATTACH DATABASE ? AS staged")
        .bind(path)
        .execute(&mut db)
        .await?;
    for table in tables(&mut db).await? {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM pragma_table_info(?, 'main') WHERE pk > 0 ORDER BY pk",
        )
        .bind(&table)
        .fetch_all(&mut db)
        .await?;
        let fields = keys
            .iter()
            .map(|v| format!("\"{}\"", v.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(",");
        let fields = if fields.is_empty() { "*" } else { &fields };
        let sql = format!("SELECT (SELECT COUNT(*) FROM main.[{table}]) = (SELECT COUNT(*) FROM staged.[{table}])
          AND NOT EXISTS(SELECT {fields} FROM main.[{table}] EXCEPT SELECT {fields} FROM staged.[{table}])");
        if !sqlx::query_scalar::<_, bool>(&sql)
            .fetch_one(&mut db)
            .await?
        {
            return Err(CoreError::Conflict("旧库与迁移副本的记录不一致".into()));
        }
    }
    db.close().await?;
    Ok(())
}

pub(super) async fn validate(db: &Database) -> CoreResult<()> {
    let valid: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(db.pool())
        .await?;
    if valid != "ok"
        || sqlx::query("PRAGMA foreign_key_check")
            .fetch_optional(db.pool())
            .await?
            .is_some()
    {
        return Err(CoreError::Conflict("数据库完整性检查失败".into()));
    }
    Ok(())
}

pub(super) async fn build(owner: &Owner, root: &Path, stage: &Path) -> CoreResult<()> {
    let target = stage.join(DB);
    snapshot(&root.join(DB), &target).await?;
    // Never use the live keyring to bind a disposable staging copy.
    let anchor = Arc::new(MemorySecretStore::new());
    anchor.set_secret(KEY_WORKSPACE_OWNER, &owner.pending())?;
    let db = owner.open(&target, anchor, None).await?;
    let res = async {
        normalize_images(&db, Some((root, stage))).await?;
        validate(&db).await
    }
    .await;
    db.close().await;
    res?;
    Database::checkpoint_for_restore(&target).await?;
    if files::check(&root.join("device_id"), false)? {
        fs::copy(root.join("device_id"), stage.join("device_id"))?;
    }
    fs::OpenOptions::new()
        .write(true)
        .open(&target)?
        .sync_all()?;
    Ok(())
}

/// Only the content hash is portable. Never dereference a path supplied by
/// an old database, including a snapshot made on a different OS.
pub(super) async fn normalize_images(
    db: &Database,
    dirs: Option<(&Path, &Path)>,
) -> CoreResult<()> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT product_key,cached_images FROM products WHERE cached_images != '[]'",
    )
    .fetch_all(db.pool())
    .await?;
    let mut names = BTreeSet::new();
    let mut tx = db.pool().begin().await?;
    for (key, raw) in rows {
        let original: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
        let normalized: Vec<&str> = original
            .iter()
            .filter_map(|s| s.rsplit(['/', '\\']).next().filter(|s| valid_name(s)))
            .collect();
        if dirs.is_some() {
            names.extend(normalized.iter().map(|s| s.to_string()));
        }
        let safe = serde_json::to_string(&normalized)?;
        if raw != safe {
            sqlx::query("UPDATE products SET cached_images=? WHERE product_key=?")
                .bind(safe)
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    if let Some((root, stage)) = dirs {
        let src = root.join("images");
        let dest = stage.join("images");
        on_worker(move || {
            if !files::check(&src, true).unwrap_or(false) {
                return Ok(());
            }
            files::private_dir(&dest)?;
            for name in names {
                let file = src.join(&name);
                if !files::check(&file, false).unwrap_or(false)
                    || !file.metadata().is_ok_and(|m| m.len() <= 15 * 1024 * 1024)
                {
                    continue;
                }
                let Ok(bytes) = fs::read(file) else {
                    continue;
                };
                if hex::encode(Sha256::digest(&bytes)) == name[..64] {
                    fs::write(dest.join(name), bytes)?;
                }
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}
