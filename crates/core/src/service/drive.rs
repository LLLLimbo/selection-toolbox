use super::{AppEvent, AppService};
use crate::credentials::{mask_secret, GoogleDriveCredential, KEY_GOOGLE_DRIVE};
use crate::drive::{DriveIssue, LOCK_TTL_MINUTES};
use crate::error::{CoreError, CoreResult};
use crate::models::DeviceLockInfo;
use chrono::{DateTime, Duration, Utc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DriveAuthorization {
    #[default]
    Disconnected,
    Stored,
    Authorized,
    Reauthorize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DriveLock {
    #[default]
    Local,
    Checking,
    Owned {
        until: DateTime<Utc>,
    },
    Other(DeviceLockInfo),
    Unverified(DriveIssue),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveStatus {
    pub authorization: DriveAuthorization,
    pub lock: DriveLock,
    pub refresh_expires_at: Option<DateTime<Utc>>,
}

impl DriveStatus {
    pub fn checked(
        remote: Option<DeviceLockInfo>,
        started: DateTime<Utc>,
        refresh_expires_at: Option<DateTime<Utc>>,
    ) -> Self {
        let lock = match remote {
            Some(info) => DriveLock::Other(info),
            None => DriveLock::Owned {
                until: started + Duration::minutes(LOCK_TTL_MINUTES),
            },
        };
        Self {
            authorization: DriveAuthorization::Authorized,
            lock,
            refresh_expires_at,
        }
    }

    pub fn issue(&self) -> Option<DriveIssue> {
        if self
            .refresh_expires_at
            .is_some_and(|date| date <= Utc::now())
        {
            return Some(DriveIssue::GrantExpired);
        }
        match self.lock {
            DriveLock::Owned { until } if until <= Utc::now() => Some(DriveIssue::LeaseExpired),
            DriveLock::Other(ref device) if !active(device) => Some(DriveIssue::LeaseExpired),
            DriveLock::Unverified(issue) => Some(issue),
            _ => None,
        }
    }

    pub fn can_backup(&self) -> bool {
        self.authorization == DriveAuthorization::Authorized
            && self.refresh_expires_at.is_none_or(|date| date > Utc::now())
            && matches!(self.lock, DriveLock::Owned { until } if until > Utc::now())
    }

    pub fn needs_authorization(&self) -> bool {
        self.authorization == DriveAuthorization::Reauthorize
            || self.issue().is_some_and(DriveIssue::needs_authorization)
    }

    pub fn read_only(&self) -> bool {
        !(self.can_backup()
            || (self.authorization == DriveAuthorization::Disconnected
                && self.lock == DriveLock::Local))
    }

    pub fn remote(&self) -> Option<&DeviceLockInfo> {
        match &self.lock {
            DriveLock::Other(device) if self.issue().is_none() => Some(device),
            _ => None,
        }
    }

    pub fn warning(&self) -> Option<String> {
        if let Some(issue) = self.issue() {
            return Some(issue.message());
        }
        if self.remote().is_some() {
            return Some("另一台电脑正在使用当前工作区。".into());
        }
        if self.read_only() {
            return Some("正在检查 Google Drive 设备状态。".into());
        }
        self.refresh_expires_at
            .filter(|date| *date <= Utc::now() + Duration::days(3))
            .map(|date| {
                format!(
                    "Google Drive 授权将于 {} 到期，请重新授权。",
                    date.with_timezone(&chrono::Local).format("%m-%d %H:%M")
                )
            })
    }

    pub fn failed(mut self, issue: DriveIssue) -> Self {
        self.lock = DriveLock::Unverified(issue);
        if issue.needs_authorization() {
            self.authorization = DriveAuthorization::Reauthorize;
        } else if self.authorization == DriveAuthorization::Disconnected
            && issue != DriveIssue::Keyring
        {
            self.authorization = DriveAuthorization::Stored;
        }
        self
    }
}

fn active(device: &DeviceLockInfo) -> bool {
    !device.device_id.trim().is_empty()
        && device.is_other_device
        && DateTime::parse_from_rfc3339(&device.heartbeat_at).is_ok_and(|time| {
            Utc::now() - time.with_timezone(&Utc) < Duration::minutes(LOCK_TTL_MINUTES)
        })
}

impl AppService {
    pub fn drive_status(&self) -> DriveStatus {
        self.drive_status
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| DriveStatus::default().failed(DriveIssue::LockInvalid))
    }

    pub fn set_drive_status(&self, status: DriveStatus) {
        if !self.session.active() {
            return;
        }
        if let Ok(mut state) = self.drive_status.write() {
            let changed = *state != status;
            *state = status;
            drop(state);
            if changed {
                self.emit(AppEvent::DeviceLockChanged);
            }
        }
    }

    pub fn get_read_only_lock(&self) -> Option<DeviceLockInfo> {
        self.drive_status().remote().cloned()
    }

    pub fn drive_unverified(&self) -> bool {
        let status = self.drive_status();
        status.read_only() && status.remote().is_none()
    }

    pub fn ensure_writable(&self) -> CoreResult<()> {
        self.session.check()?;
        let status = self.drive_status();
        if status.read_only() {
            return Err(CoreError::ReadOnly(
                status.warning().unwrap_or_else(|| "工作区只读。".into()),
            ));
        }
        Ok(())
    }

    /// A repaired or rotated grant must survive a failed device check. It
    /// belongs to this session's keyring, never to the database being restored.
    pub async fn store_drive_grant(&self, cred: &GoogleDriveCredential) -> CoreResult<()> {
        let encoded = serde_json::to_string(cred)?;
        let vault = self.secrets.clone();
        // The OS write can outlive a timed-out request. Keep the barrier
        // inside the blocking job so a later authorization is always last.
        let guard = self.drive_vault.clone().lock_owned().await;
        self.session
            .blocking(move || {
                let _guard = guard;
                vault.set_secret(KEY_GOOGLE_DRIVE, &encoded)
            })
            .await
    }

    pub async fn record_drive_metadata(&self, cred: &GoogleDriveCredential) -> CoreResult<()> {
        self.ensure_writable()?;
        let hint = mask_secret(cred.account_email.as_deref().unwrap_or(&cred.client_id));
        sqlx::query(
            r#"INSERT INTO credentials_meta (system, configured, masked_hint, token_expires_at, refresh_token_expires_at, updated_at)
               VALUES ('google_drive', 1, ?, ?, ?, ?)
               ON CONFLICT(system) DO UPDATE SET
                 configured = 1,
                 masked_hint = excluded.masked_hint,
                 token_expires_at = excluded.token_expires_at,
                 refresh_token_expires_at = excluded.refresh_token_expires_at,
                 updated_at = excluded.updated_at
               WHERE configured != 1 OR masked_hint IS NOT excluded.masked_hint
                 OR token_expires_at IS NOT excluded.token_expires_at
                 OR refresh_token_expires_at IS NOT excluded.refresh_token_expires_at"#,
        )
        .bind(hint)
        .bind(&cred.expires_at)
        .bind(&cred.refresh_token_expires_at)
        .bind(Utc::now().to_rfc3339())
        .execute(self.db.pool())
        .await?;
        Ok(())
    }
}
