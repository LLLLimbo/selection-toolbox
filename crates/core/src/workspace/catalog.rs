use super::{
    files, inspect, on_worker,
    upgrade::{Import, Phase},
    valid_digest, Binding, Disk, Owner,
};
use crate::credentials::{
    SecretStore, KEY_DIANXIAOMI, KEY_GOOGLE_DRIVE, KEY_SEERFAR, KEY_WORKSPACE_OWNER,
};
use crate::{
    db::Database,
    error::{CoreError, CoreResult},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) const DB: &str = "ozon_selection.db";
pub(super) const PLATFORMS: [&str; 3] = [KEY_SEERFAR, KEY_DIANXIAOMI, KEY_GOOGLE_DRIVE];

struct ScopedStore {
    owner: Owner,
    vault: Arc<dyn SecretStore>,
}

impl ScopedStore {
    fn key(&self, key: &str) -> CoreResult<String> {
        if !PLATFORMS.contains(&key) && key != KEY_WORKSPACE_OWNER {
            return Err(CoreError::AuthRequired);
        }
        Ok(format!("ws/v2/{}/{key}", self.owner.digest()))
    }
}

impl SecretStore for ScopedStore {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        self.vault.get_secret(&self.key(key)?)
    }
    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        self.vault.set_secret(&self.key(key)?, value)
    }
    fn delete_secret(&self, key: &str) -> CoreResult<()> {
        self.vault.delete_secret(&self.key(key)?)
    }
}

/// Only the serialized login controller can access the original, unscoped vault.
#[derive(Clone)]
pub struct WorkspaceCatalog {
    pub(super) root: PathBuf,
    pub(super) vault: Arc<dyn SecretStore>,
}

/// All storage passed into a business session is derived from a verified owner.
#[derive(Clone)]
pub struct WorkspaceContext {
    pub(super) owner: Owner,
    pub(super) dir: PathBuf,
    pub(super) store: Arc<dyn SecretStore>,
}

impl WorkspaceContext {
    pub fn owner(&self) -> &Owner {
        &self.owner
    }
    pub fn directory(&self) -> &Path {
        &self.dir
    }
    pub fn database(&self) -> PathBuf {
        self.dir.join(DB)
    }
    pub fn secrets(&self) -> Arc<dyn SecretStore> {
        self.store.clone()
    }

    pub(super) async fn existing(&self) -> CoreResult<Database> {
        self.owner
            .open(&self.database(), self.secrets(), None)
            .await
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspacePlan {
    Existing,
    New,
    ConfirmLegacy,
    Upgrade,
}

impl WorkspaceCatalog {
    pub fn new(root: PathBuf, vault: Arc<dyn SecretStore>) -> Self {
        Self { root, vault }
    }

    pub fn context(&self, owner: &Owner) -> WorkspaceContext {
        WorkspaceContext {
            dir: self.root.join("workspaces").join(owner.digest()),
            owner: owner.clone(),
            store: Arc::new(ScopedStore {
                owner: owner.clone(),
                vault: self.vault.clone(),
            }),
        }
    }

    /// No database is created during inspection. A foreign legacy anchor
    /// short-circuits *before* any SQLite or platform-secret access.
    pub(super) async fn legacy(&self, owner: &Owner) -> CoreResult<WorkspacePlan> {
        let vault = self.vault.clone();
        let anchor = on_worker(move || vault.get_secret(KEY_WORKSPACE_OWNER)).await?;
        let pending = if let Some(anchor) = &anchor {
            let (state, digest) = anchor.split_once(':').ok_or(CoreError::OwnerMismatch)?;
            if !matches!(state, "pending" | "ready") || !valid_digest(digest) {
                return Err(CoreError::OwnerMismatch);
            }
            if digest != owner.digest() {
                return Ok(WorkspacePlan::New);
            }
            state == "pending"
        } else {
            false
        };

        let path = self.root.join(DB);
        files::check_closed_db(&path).await?;
        match inspect(&path).await? {
            Disk::Bound(digest) if digest == owner.digest() => Ok(WorkspacePlan::Upgrade),
            Disk::Bound(_) if anchor.is_none() => Ok(WorkspacePlan::New),
            Disk::Missing if anchor.is_none() && !path.try_exists()? => Ok(WorkspacePlan::New),
            Disk::Legacy if anchor.is_none() => Ok(WorkspacePlan::ConfirmLegacy),
            Disk::Pending | Disk::Legacy if pending => Ok(WorkspacePlan::Upgrade),
            _ => Err(CoreError::OwnerMismatch),
        }
    }

    pub async fn plan(&self, owner: &Owner) -> CoreResult<WorkspacePlan> {
        let ctx = self.context(owner);
        files::check(&self.root.join("workspaces"), true)?;
        files::validate_workspace(&ctx.dir).await?;
        let marked = files::check(&ctx.dir.join("legacy-import"), false)?;
        let journal = match Import::read(&self.root) {
            Ok(journal) => journal,
            // Damage in the shared upgrade slot cannot invalidate an
            // independently bound workspace. No new import is allowed.
            Err(_)
                if !marked
                    && ctx.database().try_exists()?
                    && owner.probe(&ctx.database(), ctx.secrets()).await? == Binding::Matched =>
            {
                return Ok(WorkspacePlan::Existing);
            }
            Err(e) => return Err(e),
        };
        let mine = journal.as_ref().filter(|m| m.owner == owner.digest());
        if mine.is_some_and(|m| m.phase == Phase::Preparing) {
            return Ok(WorkspacePlan::Upgrade);
        }
        if let Some(import) = mine {
            if !import.published(&ctx)? {
                return Err(CoreError::OwnerMismatch);
            }
        } else if marked {
            return Err(CoreError::OwnerMismatch);
        }
        match owner.probe(&ctx.database(), ctx.secrets()).await? {
            Binding::Matched => Ok(WorkspacePlan::Existing),
            Binding::Legacy => Err(CoreError::OwnerMismatch),
            Binding::New if ctx.dir.try_exists()? => Err(CoreError::OwnerMismatch),
            Binding::New if journal.is_some() => Ok(WorkspacePlan::New),
            Binding::New => self.legacy(owner).await,
        }
    }

    /// The only place that can offer an earlier skipped, still unowned database.
    pub async fn can_import(&self, owner: &Owner) -> CoreResult<bool> {
        if Import::read(&self.root)?.is_some()
            || self.legacy(owner).await? != WorkspacePlan::ConfirmLegacy
        {
            return Ok(false);
        }
        let vault = self.vault.clone();
        let user = owner.clone();
        if on_worker(move || crate::integrations::Connectors::configured(&user, vault.as_ref()))
            .await?
        {
            return Ok(false);
        }
        self.context(owner).empty().await
    }

    /// None means a verified resume. A new database requires an interactive
    /// decision. Confirmation is rechecked after the user returns from the UI.
    pub async fn open(
        &self,
        owner: &Owner,
        decision: Option<Binding>,
    ) -> CoreResult<(WorkspaceContext, Database)> {
        let ctx = self.context(owner);
        let plan = self.plan(owner).await?;
        files::private_dir(&self.root.join("workspaces"))?;
        let db = match (plan, decision) {
            (WorkspacePlan::Existing, Some(Binding::Legacy)) if self.can_import(owner).await? => {
                self.upgrade(&ctx, true).await?
            }
            (WorkspacePlan::Existing, None) => {
                let cleanup = if ctx.dir.join("legacy-import").try_exists()? {
                    Import::read(&self.root)?
                        .filter(|m| m.owner == owner.digest() && m.phase == Phase::Committed)
                } else {
                    None
                };
                let db = ctx.existing().await?;
                if let Some(import) = cleanup {
                    import.finish(self, &ctx).await;
                }
                db
            }
            (WorkspacePlan::Upgrade, None)
            | (WorkspacePlan::ConfirmLegacy, Some(Binding::Legacy)) => {
                self.upgrade(&ctx, false).await?
            }
            (WorkspacePlan::New | WorkspacePlan::ConfirmLegacy, Some(Binding::New)) => {
                let store = ctx.secrets();
                on_worker(move || {
                    for key in PLATFORMS {
                        if store.get_secret(key)?.is_some() {
                            return Err(CoreError::OwnerMismatch);
                        }
                    }
                    Ok(())
                })
                .await?;
                owner
                    .open(&ctx.database(), ctx.secrets(), Some(Binding::New))
                    .await?
            }
            _ => return Err(CoreError::AuthRequired),
        };
        Ok((ctx, db))
    }
}
