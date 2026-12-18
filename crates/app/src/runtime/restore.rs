//! Never replace a live pool's file. Download and validate in a private sibling
//! directory, then hand ownership to the login controller for a quiescent swap.
use super::background::{ensure_fresh_drive_cred, AppRuntime};
use ozon_sel_core::{
    credentials::SecretStore,
    db::Database,
    error::CoreError,
    workspace::{Binding, Owner},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;

pub struct Staged {
    dir: TempDir,
    pub takeover: bool,
}

impl Staged {
    fn file(&self) -> PathBuf {
        self.dir.path().join("restore.db")
    }

    /// The session that queued this restore has already been drained and
    /// its database pool is closed. The staging directory is on the same volume.
    pub async fn install(
        self,
        target: &Path,
        owner: &Owner,
        store: Arc<dyn SecretStore>,
    ) -> anyhow::Result<()> {
        for path in [target, &self.file()] {
            if owner.probe(path, store.clone()).await? != Binding::Matched {
                return Err(CoreError::OwnerMismatch.into());
            }
            Database::checkpoint_for_restore(path).await?;
        }
        let path = target.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let backup = path.with_extension(format!(
                "{}.before-restore.bak",
                uuid::Uuid::new_v4().simple()
            ));
            std::fs::copy(&path, &backup)?;
            std::fs::OpenOptions::new()
                .write(true)
                .open(backup)?
                .sync_all()?;
            std::fs::rename(self.file(), path)
        })
        .await??;
        Ok(())
    }
}

async fn stage(
    state: &AppRuntime,
    file_id: &str,
    token: &str,
    takeover: bool,
    allow_legacy: bool,
) -> anyhow::Result<()> {
    let staged = Staged {
        dir: tempfile::tempdir_in(&state.data_dir)?,
        takeover,
    };
    let compressed = staged.dir.path().join("snapshot.zst");
    state
        .drive
        .download_file(token, file_id, &compressed)
        .await?;
    let staged = state
        .service
        .session()
        .blocking(move || {
            Database::restore_compressed_snapshot(compressed, staged.file())?;
            Ok(staged)
        })
        .await?;
    if let Err(err) = state
        .owner
        .prepare_snapshot(&staged.file(), allow_legacy && !takeover)
        .await
    {
        return Err(match err {
            CoreError::OwnerMismatch => anyhow::anyhow!("备份账号与本机账号不一致，无法恢复。"),
            CoreError::LegacySnapshot => err.into(),
            _ => anyhow::anyhow!("备份不完整或版本不兼容，本机数据未更改。"),
        });
    }
    state.service.session().check()?;
    state
        .restore
        .try_send(staged)
        .map_err(|_| anyhow::anyhow!("工作区已关闭或正在恢复。"))?;
    Ok(())
}

pub async fn restore_drive_snapshot(
    state: &AppRuntime,
    file_id: &str,
    allow_legacy: bool,
) -> anyhow::Result<String> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    stage(state, file_id, &cred.access_token, false, allow_legacy).await?;
    Ok("备份已验证，正在重新打开工作区。".into())
}

pub async fn takeover_device_lock(state: &AppRuntime) -> anyhow::Result<()> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    let snaps = state.drive.list_snapshots(&cred.access_token).await?;
    if let Some(latest) = snaps.first() {
        return stage(state, &latest.file_id, &cred.access_token, true, false).await;
    }
    state.service.session().check()?;
    state
        .drive
        .write_device_lock(&cred.access_token, &state.device_id, &state.hostname)
        .await?;
    state.service.session().check()?;
    state.service.set_read_only_lock(None);
    Ok(())
}
