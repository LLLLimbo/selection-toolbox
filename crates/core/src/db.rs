use crate::error::{CoreError, CoreResult};
use chrono::Utc;
use sha2::{Digest, Sha384};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
    db_path: Option<PathBuf>,
}

impl Database {
    /// Opens a file-backed SQLite database in WAL mode, takes a pre-migration backup if the file already exists,
    /// and runs embedded forward-only migrations.
    pub async fn open(db_path: impl AsRef<Path>) -> CoreResult<Self> {
        Self::open_file(db_path.as_ref(), true).await
    }

    pub(crate) async fn open_file(db_path: &Path, backup: bool) -> CoreResult<Self> {
        let path = db_path.to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Pre-migration safety backup if existing database is non-empty
        if backup && path.try_exists()? && fs::metadata(&path)?.len() > 0 {
            if let Some(parent) = path.parent() {
                let backups_dir = parent.join("pre_migration_backups");
                fs::create_dir_all(&backups_dir)?;
                let stamp = Utc::now().format("%Y%m%dT%H%M%S%.9fZ");
                let backup_file = backups_dir.join(format!("ozon_selection_{stamp}.db.bak"));
                // Include committed WAL pages in the safety copy.
                use sqlx::{Connection, SqliteConnection};
                let opts = SqliteConnectOptions::new().filename(&path).read_only(true);
                let mut source = SqliteConnection::connect_with(&opts).await?;
                sqlx::query("VACUUM INTO ?")
                    .bind(backup_file.to_string_lossy().as_ref())
                    .execute(&mut source)
                    .await?;
                source.close().await?;
            }
        }

        let opts = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await?;

        let migrator = sqlx::migrate!("./migrations");
        reconcile_eol_migration_checksums(&pool, &migrator).await?;
        migrator.run(&pool).await.map_err(sqlx::Error::from)?;

        Ok(Self {
            pool,
            db_path: Some(path),
        })
    }

    /// Opens an in-memory SQLite database (single shared connection) for fast, isolated tests.
    pub async fn open_in_memory() -> CoreResult<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;

        let migrator = sqlx::migrate!("./migrations");
        reconcile_eol_migration_checksums(&pool, &migrator).await?;
        migrator.run(&pool).await.map_err(sqlx::Error::from)?;

        Ok(Self {
            pool,
            db_path: None,
        })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Close all SQLite handles before moving or reopening a workspace.
    /// SQLx 0.8 can return from close while a connection is still being
    /// returned, especially if the pool also had idle connections.
    pub async fn close(&self) {
        self.pool.close().await;
        while self.pool.size() != 0 {
            // Acquisitions are disabled. Let pending releases run and drain
            // any connections that rejoined the idle queue after the sweep.
            tokio::time::sleep(Duration::from_millis(1)).await;
            self.pool.close().await;
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    /// Called after closing the workspace pool, before moving a SQLite file.
    /// A read-only connection or a previous crash can leave a persistent WAL.
    /// Never remove a WAL to force a restore past an active reader/writer.
    pub async fn checkpoint_for_restore(path: &Path) -> CoreResult<()> {
        use sqlx::{Connection, SqliteConnection};
        let opts = SqliteConnectOptions::new().filename(path)
            .create_if_missing(false).busy_timeout(Duration::from_secs(5));
        let mut conn = SqliteConnection::connect_with(&opts).await?;
        let (busy, _, _): (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
            .fetch_one(&mut conn).await?;
        conn.close().await?;
        let mut wal = path.as_os_str().to_os_string();
        wal.push("-wal");
        let wal = PathBuf::from(wal);
        if busy != 0 || (wal.try_exists()? && wal.metadata()?.len() > 0) {
            return Err(CoreError::Conflict("数据库仍在使用，无法安全替换。".into()));
        }
        Ok(())
    }

    /// Creates a consistent SQLite snapshot via `VACUUM INTO` and compresses it with zstd.
    pub async fn create_compressed_snapshot(&self, output_zst_path: impl AsRef<Path>) -> CoreResult<u64> {
        let out_path = output_zst_path.as_ref();
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp_raw = out_path.with_extension("sqlite.tmp");
        if temp_raw.exists() {
            let _ = fs::remove_file(&temp_raw);
        }

        let escaped = temp_raw.to_string_lossy().replace('\'', "''");
        let sql = format!("VACUUM INTO '{escaped}'");
        sqlx::query(&sql).execute(&self.pool).await?;

        let mut input = File::open(&temp_raw)?;
        let out_file = File::create(out_path)?;
        let mut encoder = zstd::stream::Encoder::new(out_file, 6)
            .map_err(|e| CoreError::Internal(format!("zstd encoder init failed: {e}")))?;

        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            encoder.write_all(&buf[..n])?;
        }
        encoder.finish()?;
        drop(input);
        let _ = fs::remove_file(&temp_raw);

        let size = fs::metadata(out_path)?.len();
        Ok(size)
    }

    /// Only decompress into an unused staging path. Never delete SQLite sidecars.
    pub fn restore_compressed_snapshot(
        snapshot_zst_path: impl AsRef<Path>,
        target_db_path: impl AsRef<Path>,
    ) -> CoreResult<()> {
        let target = target_db_path.as_ref();
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        crate::workspace::files::check_db(target)?;
        let mut staged = tempfile::NamedTempFile::new_in(target.parent().unwrap_or(Path::new(".")))?;
        let in_file = File::open(snapshot_zst_path.as_ref())?;
        let mut decoder = zstd::stream::Decoder::new(in_file)
            .map_err(|e| CoreError::Internal(format!("zstd decoder init failed: {e}")))?;
        std::io::copy(&mut decoder, &mut staged)?;
        staged.as_file().sync_all()?;
        staged.persist_noclobber(target).map_err(|e| e.error)?;
        Ok(())
    }
}

/// Reconciles pure LF <-> CRLF line-ending checksum differences in `_sqlx_migrations`
/// (e.g. when a DB initialized on a Windows CI CRLF build is opened by an LF build,
/// or when restoring a Drive snapshot across macOS/Windows). Genuine SQL modifications
/// whose checksum matches neither the LF nor CRLF form of the embedded migration are untouched.
async fn reconcile_eol_migration_checksums(
    pool: &SqlitePool,
    migrator: &Migrator,
) -> CoreResult<()> {
    let table_exists: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(pool)
    .await?;
    if table_exists.is_none() {
        return Ok(());
    }

    let applied: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
            .fetch_all(pool)
            .await?;

    for (version, stored_checksum) in applied {
        let Some(mig) = migrator.migrations.iter().find(|m| m.version == version) else {
            continue;
        };
        if stored_checksum.as_slice() == mig.checksum.as_ref() {
            continue;
        }
        let lf = mig.sql.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let lf_sum = Sha384::digest(lf.as_bytes());
        let crlf_sum = Sha384::digest(crlf.as_bytes());
        if stored_checksum.as_slice() == lf_sum.as_slice()
            || stored_checksum.as_slice() == crlf_sum.as_slice()
        {
            sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
                .bind(mig.checksum.as_ref())
                .bind(version)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn closing_a_workspace_drains_a_connection_returned_during_shutdown() {
        use std::sync::Arc;
        use tokio::sync::Notify;
        let returning = Arc::new(Notify::new());
        let resume = Arc::new(Notify::new());
        let (started, proceed) = (returning.clone(), resume.clone());
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .after_release(move |_, _| {
                let (started, proceed) = (started.clone(), proceed.clone());
                Box::pin(async move {
                    started.notify_one();
                    proceed.notified().await;
                    Ok(true)
                })
            })
            .connect_lazy("sqlite::memory:").unwrap();
        let db = Database { pool, db_path: None };
        tokio::time::timeout(Duration::from_secs(5), async {
            drop(db.pool().acquire().await.unwrap());
            returning.notified().await;
            tokio::join!(biased; db.close(), async {
                assert!(db.pool().is_closed());
                resume.notify_one();
            });
        }).await.unwrap();
        assert_eq!(db.pool().size(), 0);
        assert!(db.pool().acquire().await.is_err());
    }

    #[tokio::test]
    async fn closing_an_idle_connection_also_waits_for_active_queries() {
        let pool = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_lazy("sqlite::memory:").unwrap();
        let db = Database { pool, db_path: None };
        let active = db.pool().acquire().await.unwrap();
        let mut idle = db.pool().acquire().await.unwrap();
        idle.return_to_pool().await;
        assert_eq!(db.pool().num_idle(), 1);
        let close = db.close();
        tokio::pin!(close);
        assert!(tokio::time::timeout(Duration::from_millis(50), &mut close).await.is_err());
        assert!(db.pool().is_closed());
        drop(active);
        tokio::time::timeout(Duration::from_secs(5), close).await.unwrap();
        assert_eq!(db.pool().size(), 0);
    }

    #[tokio::test]
    async fn test_snapshot_and_restore_roundtrip() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("main.db");
        let db = Database::open(&db_path).await.unwrap();

        sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES ('k1', '{\"a\":1}', '2026-12-14T00:00:00Z')")
            .execute(db.pool())
            .await
            .unwrap();

        let snap_path = dir.path().join("snap.db.zst");
        let bytes = db.create_compressed_snapshot(&snap_path).await.unwrap();
        assert!(bytes > 0);

        let restored_path = dir.path().join("restored.db");
        Database::restore_compressed_snapshot(&snap_path, &restored_path).unwrap();

        let db2 = Database::open(&restored_path).await.unwrap();
        let val: (String,) = sqlx::query_as("SELECT value_json FROM settings WHERE key = 'k1'")
            .fetch_one(db2.pool())
            .await
            .unwrap();
        assert_eq!(val.0, "{\"a\":1}");
    }

    #[tokio::test]
    async fn test_reconciles_crlf_lf_migration_checksum_mismatch() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("eol.db");
        let db = Database::open(&db_path).await.unwrap();

        let migrator = sqlx::migrate!("./migrations");
        let m1 = &migrator.migrations[0];
        let lf = m1.sql.replace("\r\n", "\n");
        let alt = if m1.sql.contains("\r\n") {
            lf
        } else {
            lf.replace('\n', "\r\n")
        };
        let alt_sum = Sha384::digest(alt.as_bytes());
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
            .bind(alt_sum.as_slice())
            .bind(m1.version)
            .execute(db.pool())
            .await
            .unwrap();
        drop(db);

        // Re-opening must succeed seamlessly despite CRLF/LF checksum difference
        let reopened = Database::open(&db_path).await;
        assert!(reopened.is_ok(), "EOL checksum reconciliation should succeed");
    }
}
