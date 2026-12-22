use super::{
    request::authorized,
    storage::{file_id, untagged},
    DriveError, DriveIssue, DriveStage, DriveToken, GoogleDriveClient, ENVIRONMENT,
};
use crate::{
    error::{CoreError, CoreResult},
    models::DeviceLockInfo,
};
use chrono::{DateTime, Duration, Utc};
use reqwest::header;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const LEGACY_LOCK: &str = "device_lock.json";
pub(crate) const TTL: i64 = 15;

fn unavailable() -> CoreError {
    DriveError::new(DriveStage::CheckLock, DriveIssue::LockInvalid).into()
}

#[derive(Serialize, Deserialize)]
struct DeviceLock {
    #[serde(default)]
    owner: String,
    #[serde(default)]
    environment: String,
    device_id: String,
    hostname: String,
    heartbeat_at: String,
}

impl DeviceLock {
    fn active(&self) -> CoreResult<bool> {
        if self.device_id.trim().is_empty() {
            return Err(unavailable());
        }
        let heartbeat =
            DateTime::parse_from_rfc3339(&self.heartbeat_at).map_err(|_| unavailable())?;
        Ok(Utc::now() - heartbeat.with_timezone(&Utc) < Duration::minutes(TTL))
    }
}

struct Remote {
    id: String,
    etag: Option<header::HeaderValue>,
    payload: DeviceLock,
}

impl GoogleDriveClient {
    fn lock_name(&self) -> String {
        format!("{}.json", self.prefix("lock"))
    }

    fn matches_lock(&self, file: &Value) -> bool {
        self.owns(file, "lock")
            && file["name"] == self.lock_name()
            && file["appProperties"]["ostKind"] == "device"
    }

    async fn lock_payload(
        &self,
        token: &(impl DriveToken + ?Sized),
        file: &Value,
    ) -> CoreResult<DeviceLock> {
        self.media(token, file)
            .await?
            .json()
            .await
            .map_err(|_| unavailable())
    }

    /// A v1 lock has no verifiable owner. Never reveal its device details or
    /// overwrite it, including on a manual takeover.
    pub async fn ensure_legacy_idle(&self, token: &(impl DriveToken + ?Sized)) -> CoreResult<()> {
        let files = self
            .list_files(token, &format!("name = '{LEGACY_LOCK}'"))
            .await?;
        for file in files {
            if file["name"] != LEGACY_LOCK {
                return Err(unavailable());
            }
            if !untagged(&file) {
                return Err(unavailable());
            }
            if self.lock_payload(token, &file).await?.active()? {
                return Err(DriveError::new(DriveStage::CheckLock, DriveIssue::LegacyLock).into());
            }
        }
        Ok(())
    }

    async fn current_lock(&self, token: &(impl DriveToken + ?Sized)) -> CoreResult<Option<Remote>> {
        let query = format!("{} and name = '{}'", self.scope("lock"), self.lock_name());
        let files = self.list_files(token, &query).await?;
        let file = match files.as_slice() {
            [] => return Ok(None),
            [file] if self.matches_lock(file) => file,
            _ => return Err(unavailable()),
        };
        let id = file_id(file)?.to_owned();
        let (meta, etag) = self.metadata(token, &id).await?;
        if !self.matches_lock(&meta) {
            return Err(CoreError::OwnerMismatch);
        }
        let payload = self.lock_payload(token, &meta).await?;
        if payload.owner != self.owner.digest() || payload.environment != ENVIRONMENT {
            return Err(CoreError::OwnerMismatch);
        }
        Ok(Some(Remote { id, etag, payload }))
    }

    /// Read and update the same lock. A heartbeat can never take a live lock
    /// from another device. A transfer is only valid for the device the
    /// user saw. Re-read after creation to detect racing creates.
    pub async fn acquire_device_lock(
        &self,
        token: &(impl DriveToken + ?Sized),
        device_id: &str,
        hostname: &str,
        takeover_from: Option<&str>,
    ) -> CoreResult<Option<DeviceLockInfo>> {
        self.ensure_legacy_idle(token).await?;
        let existing = self.current_lock(token).await?;
        let lock = DeviceLock {
            owner: self.owner.digest().into(),
            environment: ENVIRONMENT.into(),
            device_id: device_id.to_owned(),
            hostname: hostname.to_owned(),
            heartbeat_at: Utc::now().to_rfc3339(),
        };
        let bytes = serde_json::to_vec(&lock)?;
        let write = if let Some(remote) = existing {
            let current = remote.payload;
            if current.active()?
                && current.device_id != device_id
                && takeover_from != Some(current.device_id.as_str())
            {
                return Ok(Some(DeviceLockInfo {
                    device_id: current.device_id,
                    hostname: current.hostname,
                    heartbeat_at: current.heartbeat_at,
                    is_other_device: true,
                }));
            }
            let mut request = self
                .http
                .patch(format!("{}/files/{}", self.upload_base, remote.id))
                .query(&[("uploadType", "media")])
                .header(header::CONTENT_TYPE, "application/json")
                .body(bytes);
            if let Some(tag) = remote.etag {
                request = request.header(header::IF_MATCH, tag);
            }
            authorized(request, token, DriveStage::LockWrite)
                .await
                .map(|_| ())
        } else {
            self.upload(
                token,
                &self.lock_name(),
                self.properties("lock", "device"),
                "application/json",
                bytes,
            )
            .await
            .map(|_| ())
        };
        // A lost response is not evidence that the mutation failed. Do not
        // create/patch a second time. Only the exact written heartbeat counts.
        let ambiguous = match write {
            Ok(()) => None,
            Err(CoreError::Drive(e))
                if e.issue.retryable() || e.issue == DriveIssue::InvalidResponse =>
            {
                Some(e)
            }
            Err(e) => return Err(e),
        };
        let saved = self.current_lock(token).await?;
        if !saved.is_some_and(|remote| {
            remote.payload.device_id == lock.device_id
                && remote.payload.heartbeat_at == lock.heartbeat_at
        }) {
            return Err(ambiguous.map(CoreError::Drive).unwrap_or_else(unavailable));
        }
        Ok(None)
    }
}
