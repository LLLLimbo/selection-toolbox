//! Manual recovery of snapshots made before account-scoped Drive metadata.
//! No normal listing, takeover or retention path calls this code.
use super::{
    request::authorized,
    snapshots::{entry, parse_name},
    storage::untagged,
    DriveSnapshotEntry, DriveStage, DriveToken, GoogleDriveClient,
};
use crate::{
    db::Database,
    error::{CoreError, CoreResult},
    session::Session,
    workspace::private_dir,
};
use reqwest::header;
use serde_json::{json, Value};
use std::path::Path;
use tempfile::TempDir;

fn cannot_claim() -> CoreError {
    CoreError::Conflict("无法确认该旧备份的唯一归属，已暂停导入。本机数据未更改。".into())
}

impl GoogleDriveClient {
    fn legacy_kind<'a>(&self, file: &'a Value) -> Option<&'a str> {
        let kind = parse_name(file, "ozon_snapshot_")?;
        (untagged(file) || (self.owns(file, "legacy") && file["appProperties"]["ostKind"] == kind))
            .then_some(kind)
    }

    async fn inspect_old(
        &self,
        session: &Session,
        root: &Path,
        token: &(impl DriveToken + ?Sized),
        file: &Value,
    ) -> CoreResult<(TempDir, bool)> {
        session.check()?;
        let dir = tempfile::tempdir_in(private_dir(&root.join("staging"))?)?;
        let compressed = dir.path().join("snapshot.zst");
        self.download_verified(token, file, &compressed).await?;
        let dir = session
            .blocking(move || {
                Database::restore_compressed_snapshot(compressed, dir.path().join("restore.db"))?;
                Ok(dir)
            })
            .await?;
        let path = dir.path().join("restore.db");
        let unbound = match self.owner.prepare_snapshot(&path, false).await {
            Ok(()) => false,
            Err(CoreError::LegacySnapshot) => {
                // Validate migrations and integrity on a disposable copy only.
                self.owner.prepare_snapshot(&path, true).await?;
                true
            }
            Err(e) => return Err(e),
        };
        session.check()?;
        Ok((dir, unbound))
    }

    pub async fn list_legacy_snapshots(
        &self,
        session: &Session,
        root: &Path,
        token: &(impl DriveToken + ?Sized),
    ) -> CoreResult<Vec<DriveSnapshotEntry>> {
        let files = self
            .list_files(token, "name contains 'ozon_snapshot_'")
            .await?;
        let mut list = Vec::new();
        for file in files {
            session.check()?;
            let Some(kind) = self.legacy_kind(&file) else {
                continue;
            };
            let legacy = match self.inspect_old(session, root, token, &file).await {
                Ok((_, legacy)) => legacy,
                Err(err @ (CoreError::Drive(_) | CoreError::AuthRequired)) => return Err(err),
                Err(_) => continue,
            };
            list.push(entry(&file, kind, true, legacy && untagged(&file))?);
        }
        session.check()?;
        Ok(list)
    }

    pub async fn prepare_legacy_restore(
        &self,
        session: &Session,
        root: &Path,
        token: &(impl DriveToken + ?Sized),
        selected: &DriveSnapshotEntry,
        confirmed: bool,
    ) -> CoreResult<TempDir> {
        let id = &selected.file_id;
        let (file, etag) = self.metadata(token, id).await?;
        if !selected.legacy
            || self.legacy_kind(&file) != Some(&selected.kind)
            || selected.version.as_deref() != file["version"].as_str()
        {
            return Err(CoreError::OwnerMismatch);
        }
        let (dir, legacy) = self.inspect_old(session, root, token, &file).await?;
        if legacy && untagged(&file) {
            if !confirmed || !selected.unbound {
                return Err(CoreError::LegacySnapshot);
            }
            let tag = etag
                .filter(|t| {
                    let bytes = t.as_bytes();
                    bytes.len() > 2 && bytes.starts_with(b"\"") && bytes.ends_with(b"\"")
                })
                .ok_or_else(cannot_claim)?;
            if selected.version.is_none() {
                return Err(cannot_claim());
            }
            // Refuse providers which ignore preconditions. Never try an
            // unconditional update after a concurrent claim or a lost response.
            let url = self.file_url(id)?;
            let probe = self.http.get(&url).query(&[("fields", "id")]).header(
                header::IF_MATCH,
                format!("\"{}\"", uuid::Uuid::new_v4().simple()),
            );
            let probe = authorized(probe, token, DriveStage::ClaimProbe).await?;
            if probe.status() != reqwest::StatusCode::PRECONDITION_FAILED {
                return Err(cannot_claim());
            }
            session.check()?;
            let request = self
                .http
                .patch(url)
                .header(header::IF_MATCH, tag)
                .json(&json!({"appProperties": self.properties("legacy", &selected.kind)}));
            authorized(request, token, DriveStage::Claim).await?;
            let (claimed, _) = self.metadata(token, id).await?;
            if !self.owns(&claimed, "legacy") || self.legacy_kind(&claimed) != Some(&selected.kind)
            {
                return Err(cannot_claim());
            }
        }
        session.check()?;
        Ok(dir)
    }
}
