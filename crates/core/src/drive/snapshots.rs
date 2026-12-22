use super::{
    request::authorized,
    storage::{file_id, unavailable},
    DriveSnapshotEntry, DriveStage, DriveToken, GoogleDriveClient,
};
use crate::error::{CoreError, CoreResult};
use chrono::{DateTime, NaiveDateTime, Utc};
use reqwest::header;
use serde_json::Value;
use std::path::Path;
use tokio::io::AsyncWriteExt;

pub(super) fn parse_name<'a>(file: &'a Value, prefix: &str) -> Option<&'a str> {
    let suffix = file["name"]
        .as_str()?
        .strip_prefix(prefix)?
        .strip_suffix(".db.zst")?;
    let (kind, stamp) = suffix.split_once('_')?;
    if !matches!(kind, "daily" | "weekly" | "manual") || stamp.len() != 15 {
        return None;
    }
    NaiveDateTime::parse_from_str(stamp, "%Y%m%d_%H%M%S").ok()?;
    Some(kind)
}

pub(super) fn entry(
    file: &Value,
    kind: &str,
    legacy: bool,
    unbound: bool,
) -> CoreResult<DriveSnapshotEntry> {
    let created = file["createdTime"].as_str().ok_or_else(unavailable)?;
    let created = DateTime::parse_from_rfc3339(created).map_err(|_| unavailable())?;
    let name = match (legacy, unbound, kind) {
        (_, true, _) => "旧版备份（无账号信息）",
        (true, ..) => "旧版备份（当前账号）",
        (_, _, "daily") => "每日备份",
        (_, _, "weekly") => "每周备份",
        _ => "手动备份",
    };
    Ok(DriveSnapshotEntry {
        file_id: file_id(file)?.to_owned(),
        name: name.into(),
        kind: kind.into(),
        created_time: created
            .with_timezone(&Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
        size_bytes: file["size"].as_str().and_then(|s| s.parse().ok()),
        legacy,
        unbound,
        version: file["version"].as_str().map(str::to_owned),
    })
}

impl GoogleDriveClient {
    fn snapshot_kind<'a>(&self, file: &'a Value) -> Option<&'a str> {
        if !self.owns(file, "snapshot") {
            return None;
        }
        let kind = parse_name(file, &self.prefix("snapshot_"))?;
        (file["appProperties"]["ostKind"] == kind).then_some(kind)
    }

    pub async fn list_snapshots(
        &self,
        token: &(impl DriveToken + ?Sized),
    ) -> CoreResult<Vec<DriveSnapshotEntry>> {
        let files = self.list_files(token, &self.scope("snapshot")).await?;
        let mut list = Vec::new();
        for file in files {
            if let Some(kind) = self.snapshot_kind(&file) {
                list.push(entry(&file, kind, false, false)?);
            } else if self.owns(&file, "snapshot") {
                return Err(unavailable());
            }
        }
        list.sort_by(|a, b| b.created_time.cmp(&a.created_time));
        Ok(list)
    }

    pub async fn upload_snapshot(
        &self,
        token: &(impl DriveToken + ?Sized),
        path: &Path,
        kind: &str,
    ) -> CoreResult<String> {
        if !matches!(kind, "manual" | "daily" | "weekly") {
            return Err(CoreError::Validation("备份类型无效".into()));
        }
        let bytes = tokio::fs::read(path).await?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let name = format!("{}_{kind}_{stamp}.db.zst", self.prefix("snapshot"));
        let id = self
            .upload(
                token,
                &name,
                self.properties("snapshot", kind),
                "application/zstd",
                bytes,
            )
            .await?;
        // A failed listing or a changed file must never expand retention cleanup.
        if let Ok(all) = self.list_snapshots(token).await {
            for (kind, keep) in [("daily", 14), ("weekly", 8)] {
                for old in all.iter().filter(|s| s.kind == kind).skip(keep) {
                    if old.file_id != id {
                        let _ = self.delete_snapshot(token, old).await;
                    }
                }
            }
        }
        Ok(id)
    }

    async fn delete_snapshot(
        &self,
        token: &(impl DriveToken + ?Sized),
        old: &DriveSnapshotEntry,
    ) -> CoreResult<()> {
        let (file, tag) = self.metadata(token, &old.file_id).await?;
        if self.snapshot_kind(&file) != Some(&old.kind)
            || entry(&file, &old.kind, false, false)?.created_time != old.created_time
        {
            return Err(CoreError::OwnerMismatch);
        }
        let mut req = self.http.delete(self.file_url(&old.file_id)?);
        if let Some(tag) = tag {
            req = req.header(header::IF_MATCH, tag);
        }
        authorized(req, token, DriveStage::Delete).await?;
        Ok(())
    }

    pub async fn upload_report_archive(
        &self,
        token: &(impl DriveToken + ?Sized),
        _product_key: &str,
        version: i64,
        markdown: &str,
        report_json: &str,
    ) -> CoreResult<(String, String)> {
        let common = format!(
            "{}_{}_v{version}",
            self.prefix("report"),
            uuid::Uuid::new_v4().simple()
        );
        let md = self
            .upload(
                token,
                &format!("{common}.md"),
                self.properties("report", "markdown"),
                "text/markdown; charset=utf-8",
                markdown.as_bytes().to_vec(),
            )
            .await?;
        let json = self
            .upload(
                token,
                &format!("{common}.json"),
                self.properties("report", "json"),
                "application/json; charset=utf-8",
                report_json.as_bytes().to_vec(),
            )
            .await?;
        Ok((md, json))
    }

    pub async fn download_snapshot(
        &self,
        token: &(impl DriveToken + ?Sized),
        id: &str,
        path: &Path,
    ) -> CoreResult<()> {
        let (file, _) = self.metadata(token, id).await?;
        self.snapshot_kind(&file).ok_or(CoreError::OwnerMismatch)?;
        self.download_verified(token, &file, path).await
    }

    pub(super) async fn download_verified(
        &self,
        token: &(impl DriveToken + ?Sized),
        file: &Value,
        path: &Path,
    ) -> CoreResult<()> {
        let mut response = self.media(token, file).await?;
        let mut target = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .await?;
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            target.write_all(&chunk).await?;
        }
        target.flush().await?;
        Ok(())
    }
}
