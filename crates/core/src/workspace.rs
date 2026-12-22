//! Local ownership is independent of a renewable sign-in. A binding can only
//! advance from absent to pending to ready for the same verified principal.
mod catalog;
mod copy;
pub(crate) mod files;
mod upgrade;

use crate::credentials::{SecretStore, KEY_WORKSPACE_OWNER};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
pub use catalog::{WorkspaceCatalog, WorkspaceContext, WorkspacePlan};
pub use files::{private_dir, rename_closed};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqliteConnectOptions, Connection, SqliteConnection};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub struct Owner(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    New,
    Legacy,
    Matched,
}

enum Disk {
    Missing,
    Legacy,
    Pending,
    Bound(String),
}

impl Owner {
    /// Both inputs must originate from a verified OIDC identity.
    pub fn from_subject(issuer: &str, subject: &str) -> CoreResult<Self> {
        if issuer.trim().is_empty() || subject.trim().is_empty() {
            return Err(CoreError::AuthRequired);
        }
        let mut hash = Sha256::new();
        for part in [issuer, subject] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        Ok(Self(hex::encode(hash.finalize())))
    }

    pub fn digest(&self) -> &str {
        &self.0
    }

    fn pending(&self) -> String {
        format!("pending:{}", self.0)
    }
    fn ready(&self) -> String {
        format!("ready:{}", self.0)
    }

    pub async fn probe(&self, path: &Path, store: Arc<dyn SecretStore>) -> CoreResult<Binding> {
        files::check_closed_db(path).await?;
        let key = on_worker(move || store.get_secret(KEY_WORKSPACE_OWNER)).await?;
        let pending = key.as_deref() == Some(&self.pending());
        if key.is_some() && !pending && key.as_deref() != Some(&self.ready()) {
            // Do not touch the database when the local anchor already rejects the account.
            return Err(CoreError::OwnerMismatch);
        }
        match inspect(path).await? {
            Disk::Bound(digest) if digest == self.0 => Ok(Binding::Matched),
            Disk::Bound(_) => Err(CoreError::OwnerMismatch),
            _ if pending => Ok(Binding::Matched),
            Disk::Missing if key.is_none() => Ok(Binding::New),
            Disk::Legacy if key.is_none() => Ok(Binding::Legacy),
            _ => Err(CoreError::OwnerMismatch),
        }
    }

    /// Called under the desktop instance lock. Only an explicit user action
    /// can accept a previously unowned workspace, never a silent refresh.
    pub async fn open(
        &self,
        path: &Path,
        store: Arc<dyn SecretStore>,
        confirmed: Option<Binding>,
    ) -> CoreResult<Database> {
        let state = self.probe(path, store.clone()).await?;
        if state != Binding::Matched && Some(state) != confirmed {
            return Err(CoreError::AuthRequired);
        }
        let (pending, ready) = (self.pending(), self.ready());
        let anchor = store.clone();
        let established = on_worker(move || {
            match anchor.get_secret(KEY_WORKSPACE_OWNER)? {
                Some(existing) if existing == ready => return Ok(true),
                Some(existing) if existing != pending => return Err(CoreError::OwnerMismatch),
                Some(_) => {}
                None => anchor.set_secret(KEY_WORKSPACE_OWNER, &pending)?,
            }
            Ok(false)
        })
        .await?;
        // Only existing workspaces without the binding schema need an upgrade backup.
        let needs_backup = matches!(inspect(path).await?, Disk::Legacy);
        let db = Database::open_file(path, needs_backup).await?;
        let result = async {
            self.seal(&db, !established).await?;
            if !established {
                let (pending, ready) = (self.pending(), self.ready());
                on_worker(move || {
                    if store.get_secret(KEY_WORKSPACE_OWNER)?.as_deref() != Some(&pending) {
                        return Err(CoreError::OwnerMismatch);
                    }
                    store.set_secret(KEY_WORKSPACE_OWNER, &ready)?;
                    if store.get_secret(KEY_WORKSPACE_OWNER)?.as_deref() != Some(&ready) {
                        return Err(CoreError::OwnerMismatch);
                    }
                    Ok(())
                })
                .await?;
            }
            Ok(())
        }
        .await;
        if let Err(err) = result {
            db.close().await;
            return Err(err);
        }
        Ok(db)
    }

    async fn seal(&self, db: &Database, may_insert: bool) -> CoreResult<()> {
        let mut tx = db.pool().begin().await?;
        if may_insert {
            sqlx::query("INSERT INTO workspace_owner(id, identity_hash) VALUES(1, ?) ON CONFLICT(id) DO NOTHING")
                .bind(&self.0).execute(&mut *tx).await?;
        }
        let entries: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, identity_hash FROM workspace_owner LIMIT 2")
                .fetch_all(&mut *tx)
                .await?;
        if entries != [(1, self.0.clone())] {
            return Err(CoreError::OwnerMismatch);
        }
        tx.commit().await?;
        Ok(())
    }

    /// Only operate on a private staging file, never the running database.
    /// Automatic takeover must always leave allow_legacy set to false.
    pub async fn prepare_snapshot(&self, staged: &Path, allow_legacy: bool) -> CoreResult<()> {
        files::check_closed_db(staged).await?;
        let legacy = match inspect(staged).await? {
            Disk::Bound(digest) if digest == self.0 => false,
            Disk::Legacy if allow_legacy => true,
            Disk::Legacy => return Err(CoreError::LegacySnapshot),
            _ => return Err(CoreError::OwnerMismatch),
        };
        let db = Database::open_file(staged, false).await?;
        let result = async {
            copy::validate(&db).await?;
            self.seal(&db, legacy).await?;
            copy::normalize_images(&db, None).await?;
            copy::validate(&db).await
        }
        .await;
        db.close().await;
        result?;
        Database::checkpoint_for_restore(staged).await
    }
}

async fn on_worker<T: Send + 'static>(
    job: impl FnOnce() -> CoreResult<T> + Send + 'static,
) -> CoreResult<T> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| CoreError::Internal("无法访问系统钥匙串".into()))?
}

async fn inspect(path: &Path) -> CoreResult<Disk> {
    if !path.try_exists()? || std::fs::metadata(path)?.len() == 0 {
        return Ok(Disk::Missing);
    }
    let opts = SqliteConnectOptions::new().filename(path).read_only(true);
    let mut conn = SqliteConnection::connect_with(&opts).await?;
    let result = inspect_schema(&mut conn).await;
    conn.close().await?;
    result
}

async fn inspect_schema(conn: &mut SqliteConnection) -> CoreResult<Disk> {
    // A crash can leave just the SQLite header, or SQLx's empty migration
    // table. Only the principal with the pending keyring entry may resume.
    let (migrator, other): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = '_sqlx_migrations' AND type = 'table'),
                EXISTS(SELECT 1 FROM sqlite_schema WHERE name != '_sqlx_migrations' AND name NOT GLOB 'sqlite_*')",
    )
    .fetch_one(&mut *conn)
    .await?;
    if !other {
        if !migrator
            || !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM _sqlx_migrations)")
                .fetch_one(&mut *conn)
                .await?
        {
            return Ok(Disk::Pending);
        }
        return Err(CoreError::OwnerMismatch);
    }
    if !migrator {
        return Err(CoreError::OwnerMismatch);
    }
    let version: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version),0) FROM _sqlx_migrations WHERE success = 1",
    )
    .fetch_one(&mut *conn)
    .await?;
    let present: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'workspace_owner' AND type = 'table')"
    ).fetch_one(&mut *conn).await?;
    if !present {
        if (1..4).contains(&version) {
            return Ok(Disk::Legacy);
        }
        return Err(CoreError::OwnerMismatch);
    }
    if version < 4 {
        return Err(CoreError::OwnerMismatch);
    }
    let entries: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, identity_hash FROM workspace_owner LIMIT 2")
            .fetch_all(conn)
            .await?;
    match entries.as_slice() {
        [] => Ok(Disk::Pending),
        [(1, digest)] if valid_digest(digest) => Ok(Disk::Bound(digest.clone())),
        _ => Err(CoreError::OwnerMismatch),
    }
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
