//! Never replace a live pool's file. Download and validate in a private sibling
//! directory, then hand ownership to the login controller for a quiescent swap.
use super::{
    background::AppRuntime,
    drive::{access, check_drive_lock, Access},
};
use ozon_sel_core::{
    credentials::SecretStore,
    db::Database,
    drive::DriveSnapshotEntry,
    error::CoreError,
    workspace::{private_dir, rename_closed, Binding, Owner},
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
    pub takeover_from: Option<String>,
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
            let mut dest = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(backup)?;
            std::io::copy(&mut std::fs::File::open(&path)?, &mut dest)?;
            dest.sync_all()
        })
        .await??;
        rename_closed(&self.file(), target).await?;
        Ok(())
    }
}

async fn stage(
    state: &AppRuntime,
    file_id: &str,
    token: &Access<'_>,
    takeover_from: Option<String>,
) -> anyhow::Result<()> {
    let staged = Staged {
        dir: tempfile::tempdir_in(private_dir(&state.data_dir.join("staging"))?)?,
        takeover_from,
    };
    let compressed = staged.dir.path().join("snapshot.zst");
    state
        .drive
        .download_snapshot(token, file_id, &compressed)
        .await?;
    let staged = state
        .service
        .session()
        .blocking(move || {
            Database::restore_compressed_snapshot(compressed, staged.file())?;
            Ok(staged)
        })
        .await?;
    if let Err(err) = state.owner.prepare_snapshot(&staged.file(), false).await {
        return Err(match err {
            CoreError::OwnerMismatch => anyhow::anyhow!("备份账号与本机账号不一致，无法恢复。"),
            _ => anyhow::anyhow!("备份不完整或版本不兼容，本机数据未更改。"),
        });
    }
    publish(state, staged)
}

fn publish(state: &AppRuntime, staged: Staged) -> anyhow::Result<()> {
    state.service.session().check()?;
    if let Some(expected) = &staged.takeover_from {
        if !state
            .service
            .drive_status()
            .remote()
            .is_some_and(|device| device.device_id == *expected)
        {
            anyhow::bail!("云盘设备状态已变更，请重新检查。");
        }
    } else {
        state.service.ensure_writable()?;
    }
    state
        .restore
        .try_send(staged)
        .map_err(|_| anyhow::anyhow!("工作区已关闭或正在恢复。"))?;
    Ok(())
}

pub async fn restore_drive_snapshot(state: &AppRuntime, file_id: &str) -> anyhow::Result<String> {
    state.service.ensure_writable()?;
    let token = access(state, true).await?;
    stage(state, file_id, &token, None).await?;
    Ok("备份已验证，正在重新打开工作区。".into())
}

pub async fn restore_old_snapshot(
    state: &AppRuntime,
    selected: &DriveSnapshotEntry,
    confirmed: bool,
) -> anyhow::Result<String> {
    state.service.ensure_writable()?;
    let token = access(state, true).await?;
    state.drive.ensure_legacy_idle(&token).await?;
    let dir = state
        .drive
        .prepare_legacy_restore(
            state.service.session(),
            &state.data_dir,
            &token,
            selected,
            confirmed,
        )
        .await?;
    publish(
        state,
        Staged {
            dir,
            takeover_from: None,
        },
    )?;
    Ok("备份已验证，正在重新打开工作区。".into())
}

pub async fn takeover_device_lock(state: &AppRuntime) -> anyhow::Result<()> {
    let status = state.service.drive_status();
    let Some(other) = status.remote() else {
        anyhow::bail!("未确认其他设备占用，请先重新检查云盘。");
    };
    let token = access(state, false).await?;
    state.drive.ensure_legacy_idle(&token).await?;
    let snaps = state.drive.list_snapshots(&token).await?;
    if let Some(latest) = snaps.first() {
        return stage(
            state,
            &latest.file_id,
            &token,
            Some(other.device_id.clone()),
        )
        .await;
    }
    drop(token);
    let status = check_drive_lock(state, Some(&other.device_id)).await;
    state.service.session().check()?;
    if !status.can_backup() {
        anyhow::bail!(
            "{}",
            status.warning().unwrap_or_else(|| "未能接管设备。".into())
        );
    }
    Ok(())
}
