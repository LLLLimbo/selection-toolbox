//! A single legacy slot. The journal reserves it for exactly one principal
//! before writing any destination secrets. Never infer completion from the
//! existence of a directory or retry the copy after the commit point.
use super::{
    catalog::{WorkspaceCatalog, WorkspaceContext, WorkspacePlan, DB, PLATFORMS},
    copy, files, on_worker, valid_digest,
};
use crate::{
    credentials::KEY_WORKSPACE_OWNER,
    db::Database,
    error::{CoreError, CoreResult},
};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};
use uuid::Uuid;

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Phase {
    Preparing,
    Committed,
    Complete,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Import {
    pub owner: String,
    pub phase: Phase,
    id: Uuid,
    replace_empty: bool,
}

impl Import {
    pub fn read(root: &Path) -> CoreResult<Option<Self>> {
        let dir = root.join("migration");
        let path = dir.join("legacy.json");
        if !files::check(&dir, true)? || !files::check(&path, false)? {
            return Ok(None);
        }
        let journal: Self = serde_json::from_slice(&fs::read(path)?)?;
        if !valid_digest(&journal.owner) {
            return Err(CoreError::OwnerMismatch);
        }
        Ok(Some(journal))
    }

    fn save(&self, root: &Path) -> CoreResult<()> {
        let dir = files::private_dir(&root.join("migration"))?;
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(dir.join("legacy.json")).map_err(|e| e.error)?;
        sync_dir(&dir)
    }

    pub(super) fn published(&self, ctx: &WorkspaceContext) -> CoreResult<bool> {
        let marker = ctx.dir.join("legacy-import");
        if !files::check(&marker, false)? {
            return Ok(false);
        }
        if fs::read(marker)? != self.id.as_bytes() || !files::check(&ctx.database(), false)? {
            return Err(CoreError::OwnerMismatch);
        }
        Ok(true)
    }

    async fn publish(&self, catalog: &WorkspaceCatalog, ctx: &WorkspaceContext) -> CoreResult<()> {
        if self.published(ctx)? {
            return Ok(());
        }
        let root = &catalog.root;
        let blank = root.join("migration").join(format!("blank-{}", self.id));
        let replace = files::check(&ctx.dir, true)?;
        if replace && (!self.replace_empty || !ctx.empty().await? || blank.try_exists()?) {
            return Err(CoreError::Conflict("当前工作区已有数据，无法导入".into()));
        }

        let stage = tempfile::Builder::new()
            .prefix("legacy-")
            .tempdir_in(root.join("migration"))?;
        copy::build(&ctx.owner, root, stage.path()).await?;
        let mut marker = fs::File::create_new(stage.path().join("legacy-import"))?;
        marker.write_all(self.id.as_bytes())?;
        marker.sync_all()?;
        drop(marker);
        sync_dir(stage.path())?;

        if replace {
            Database::checkpoint_for_restore(&ctx.database()).await?;
            files::rename_closed(&ctx.dir, &blank).await?;
        }
        // The desktop instance lock serializes all writers. An unrelated
        // non-empty destination can never be replaced by a directory rename.
        if ctx.dir.try_exists()? {
            return Err(CoreError::OwnerMismatch);
        }
        if let Err(err) = files::rename_closed(stage.path(), &ctx.dir).await {
            if replace && !ctx.dir.try_exists()? {
                files::rename_closed(&blank, &ctx.dir).await?;
            }
            return Err(err.into());
        }
        sync_dir(&root.join("workspaces"))?;
        Ok(())
    }

    async fn transfer(&self, catalog: &WorkspaceCatalog, ctx: &WorkspaceContext) -> CoreResult<()> {
        let src = catalog.vault.clone();
        let dst = ctx.secrets();
        let owner = ctx.owner.clone();
        on_worker(move || {
            let pending = owner.pending();
            let ready = owner.ready();
            match src.get_secret(KEY_WORKSPACE_OWNER)? {
                Some(key) if key != pending && key != ready => {
                    return Err(CoreError::OwnerMismatch)
                }
                None => src.set_secret(KEY_WORKSPACE_OWNER, &pending)?,
                _ => {}
            }
            for key in PLATFORMS {
                let from = src.get_secret(key)?;
                match (from.as_deref(), dst.get_secret(key)?) {
                    (Some(value), None) => dst.set_secret(key, value)?,
                    (Some(value), Some(existing)) if existing == value => {}
                    (None, None) => continue,
                    _ => return Err(CoreError::OwnerMismatch),
                }
                if dst.get_secret(key)? != from {
                    return Err(CoreError::Internal("无法确认平台凭据已迁移".into()));
                }
            }
            Ok(())
        })
        .await
    }

    /// Cleanup is retried independently. After commit the scoped keyring is
    /// authoritative even if a connection has been removed or rotated.
    pub async fn finish(mut self, catalog: &WorkspaceCatalog, ctx: &WorkspaceContext) {
        if self.archive(catalog, ctx).await.is_ok() {
            self.phase = Phase::Complete;
            if self.save(&catalog.root).is_ok() {
                return;
            }
        }
        tracing::warn!("旧版工作区已迁移，待重试归档");
    }

    async fn archive(&self, catalog: &WorkspaceCatalog, ctx: &WorkspaceContext) -> CoreResult<()> {
        if !self.published(ctx)? {
            return Err(CoreError::OwnerMismatch);
        }
        let old = &catalog.root;
        let backup = files::private_dir(&ctx.dir.join("upgrade_backup"))?;
        if !backup.join(DB).try_exists()? {
            if catalog.legacy(&ctx.owner).await? != WorkspacePlan::Upgrade {
                return Err(CoreError::OwnerMismatch);
            }
            Database::checkpoint_for_restore(&old.join(DB)).await?;
            files::rename_closed(&old.join(DB), &backup.join(DB)).await?;
        }
        for name in ["images", "exports", "pre_migration_backups", "device_id"] {
            if !backup.join(name).try_exists()?
                && files::check(&old.join(name), name != "device_id")?
            {
                files::rename_closed(&old.join(name), &backup.join(name)).await?;
            }
        }
        for entry in fs::read_dir(old)? {
            let entry = entry?;
            let filename = entry.file_name();
            let name = filename.to_string_lossy();
            if name.starts_with("ozon_selection.")
                && name.ends_with(".before-restore.bak")
                && files::check(&entry.path(), false)?
                && !backup.join(&filename).try_exists()?
            {
                files::rename_closed(&entry.path(), &backup.join(&filename)).await?;
            }
        }
        sync_dir(&backup)?;
        let src = catalog.vault.clone();
        let owner = ctx.owner.clone();
        on_worker(move || {
            let key = src.get_secret(KEY_WORKSPACE_OWNER)?;
            if key.as_deref() != Some(&owner.pending()) && key.as_deref() != Some(&owner.ready()) {
                return Err(CoreError::OwnerMismatch);
            }
            // Leave an anchor behind so an old client cannot silently
            // bootstrap a second legacy workspace against orphaned keys.
            src.set_secret(KEY_WORKSPACE_OWNER, &owner.ready())?;
            for key in PLATFORMS {
                src.delete_secret(key)?;
            }
            Ok(())
        })
        .await
    }
}

impl WorkspaceCatalog {
    pub(super) async fn upgrade(
        &self,
        ctx: &WorkspaceContext,
        replace_empty: bool,
    ) -> CoreResult<Database> {
        let mut import = match Import::read(&self.root)? {
            Some(record)
                if record.owner == ctx.owner.digest() && record.phase == Phase::Preparing =>
            {
                record
            }
            Some(_) => return Err(CoreError::OwnerMismatch),
            None => {
                let record = Import {
                    owner: ctx.owner.digest().to_owned(),
                    id: Uuid::new_v4(),
                    phase: Phase::Preparing,
                    replace_empty,
                };
                record.save(&self.root)?;
                record
            }
        };
        if !matches!(
            self.legacy(&ctx.owner).await?,
            WorkspacePlan::Upgrade | WorkspacePlan::ConfirmLegacy
        ) {
            return Err(CoreError::OwnerMismatch);
        }
        import.publish(self, ctx).await?;
        let db = ctx.existing().await?;
        let result = async {
            copy::validate(&db).await?;
            import.transfer(self, ctx).await?;
            import.phase = Phase::Committed;
            import.save(&self.root)
        }
        .await;
        if let Err(e) = result {
            db.pool().close().await;
            return Err(e);
        }
        import.finish(self, ctx).await;
        Ok(db)
    }
}

fn sync_dir(_dir: &Path) -> CoreResult<()> {
    #[cfg(unix)]
    fs::File::open(_dir)?.sync_all()?;
    Ok(())
}
