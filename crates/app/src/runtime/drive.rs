//! Drive state is scoped to one open workspace. Never hold the grant write
//! lock while waiting for the browser or for the user to confirm an account.
use super::background::AppRuntime;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use ozon_sel_core::{
    credentials::GoogleDriveCredential,
    drive::{DriveError, DriveIssue, DriveStage, DriveToken},
    error::{CoreError, CoreResult},
    service::{DriveAuthorization, DriveLock, DriveStatus},
};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OnceCell, RwLock, RwLockReadGuard};

const CHECK_LIMIT: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct DriveControl {
    pub(super) authorizing: Mutex<()>,
    // Replacement and disconnect drain previously admitted Drive operations.
    binding: RwLock<()>,
    // Serializes only lock checks, not long snapshot transfers.
    checking: Mutex<Option<Instant>>,
    refresh: Mutex<RefreshState>,
}

#[derive(Default)]
struct RefreshState {
    rejected: bool,
    last_error: Option<(Instant, DriveError)>,
    last_success: Option<Instant>,
}

fn keyring_error(err: CoreError) -> CoreError {
    match err {
        CoreError::AuthRequired => err,
        _ => DriveError::new(DriveStage::Keyring, DriveIssue::Keyring).into(),
    }
}

fn issue(error: &CoreError) -> DriveIssue {
    match error {
        CoreError::Drive(e) => e.issue,
        CoreError::OwnerMismatch => DriveIssue::LockInvalid,
        _ => DriveIssue::RequestFailed,
    }
}

fn failed(rt: &AppRuntime, error: &CoreError) -> DriveStatus {
    let current = rt.service.drive_status();
    if !rt.service.session().active() {
        return current;
    }
    let problem = issue(error);
    let status = current.failed(problem);
    rt.service.set_drive_status(status.clone());
    status
}

fn date(value: Option<&str>) -> Option<DateTime<Utc>> {
    value
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
}

pub(super) async fn stored(rt: &AppRuntime) -> CoreResult<Option<GoogleDriveCredential>> {
    rt.service
        .load_google_drive_credential()
        .await
        .map_err(keyring_error)
}

async fn refresh(
    rt: &AppRuntime,
    state: &mut RefreshState,
    rejected_access: Option<&str>,
) -> CoreResult<Option<GoogleDriveCredential>> {
    let Some(mut cred) = stored(rt).await? else {
        if rt.service.drive_status().authorization != DriveAuthorization::Disconnected {
            return Err(DriveError::new(DriveStage::Keyring, DriveIssue::Keyring).into());
        }
        return Ok(None);
    };
    if rt.service.drive_status().authorization == DriveAuthorization::Disconnected {
        rt.service.set_drive_status(DriveStatus {
            authorization: DriveAuthorization::Stored,
            lock: DriveLock::Checking,
            refresh_expires_at: date(cred.refresh_token_expires_at.as_deref()),
        });
    }
    let now = Utc::now();
    let expired = DriveError::new(DriveStage::Refresh, DriveIssue::GrantExpired);
    if state.rejected
        || cred.reauthorization_required
        || date(cred.refresh_token_expires_at.as_deref()).is_some_and(|t| t <= now)
    {
        return Err(expired.into());
    }
    let valid_for = date(cred.expires_at.as_deref())
        .map(|exp| exp - now)
        .unwrap_or_default();
    let force = rejected_access.is_some_and(|old| old == cred.access_token);
    let fresh = state
        .last_success
        .is_some_and(|at| at.elapsed() < Duration::from_secs(30));
    if !force
        && !cred.access_token.is_empty()
        && valid_for > ChronoDuration::zero()
        && (valid_for > ChronoDuration::minutes(5) || fresh || cred.refresh_token.is_empty())
    {
        return Ok(Some(cred));
    }
    if cred.refresh_token.trim().is_empty() {
        return Err(DriveError::new(DriveStage::Refresh, DriveIssue::MissingRefresh).into());
    }
    let refreshed = tokio::time::timeout(CHECK_LIMIT, rt.drive.refresh_access_token(&cred))
        .await
        .map_err(|_| DriveError::new(DriveStage::Refresh, DriveIssue::Timeout))?;
    rt.service.session().check()?;
    let updated = match refreshed {
        Ok(cred) => cred,
        Err(CoreError::Drive(e)) if e.issue == DriveIssue::GrantExpired => {
            state.rejected = true;
            cred.reauthorization_required = true;
            // A vault error cannot make a rejected grant eligible for retries.
            if rt.service.store_drive_grant(&cred).await.is_err() {
                tracing::warn!("Cannot mark rejected Drive grant in keyring");
            }
            return Err(e.into());
        }
        Err(e) => return Err(e),
    };
    rt.service
        .store_drive_grant(&updated)
        .await
        .map_err(keyring_error)?;
    state.last_success = Some(Instant::now());
    if rt.service.drive_status().can_backup() {
        update_metadata(rt, &updated).await;
    }
    Ok(Some(updated))
}

async fn update_metadata(rt: &AppRuntime, cred: &GoogleDriveCredential) {
    if rt.service.record_drive_metadata(cred).await.is_err() {
        tracing::warn!("Drive credential metadata update failed");
    }
}

async fn credential(
    rt: &AppRuntime,
    rejected_access: Option<&str>,
) -> CoreResult<Option<GoogleDriveCredential>> {
    let start = Instant::now();
    let mut state = rt.drive_control.refresh.lock().await;
    rt.service.session().check()?;
    // Waiters share the result, including a transient error. A new manual
    // check after that failure is free to try again.
    if let Some((at, error)) = state.last_error {
        if at >= start {
            return Err(error.into());
        }
    }
    let result = refresh(rt, &mut state, rejected_access).await;
    if let Err(CoreError::Drive(e)) = &result {
        state.last_error = Some((Instant::now(), *e));
        failed(rt, &CoreError::Drive(*e));
    } else if result.is_ok() {
        state.last_error = None;
    }
    result
}

pub(super) struct Access<'a> {
    rt: &'a AppRuntime,
    _binding: Option<RwLockReadGuard<'a, ()>>,
    original: String,
    replacement: OnceCell<String>,
    writing: bool,
}

impl<'a> Access<'a> {
    fn new(rt: &'a AppRuntime, cred: GoogleDriveCredential) -> Self {
        Self {
            rt,
            _binding: None,
            original: cred.access_token,
            replacement: OnceCell::new(),
            writing: false,
        }
    }
}

impl DriveToken for Access<'_> {
    fn bearer(&self) -> CoreResult<&str> {
        self.rt.service.session().check()?;
        if self.writing {
            require_backup(self.rt)?;
        }
        Ok(self.replacement.get().unwrap_or(&self.original))
    }

    async fn refresh_after_401(&self) -> CoreResult<bool> {
        if self.replacement.get().is_some() {
            return Ok(false);
        }
        let fresh = credential(self.rt, Some(&self.original))
            .await?
            .ok_or_else(|| DriveError::new(DriveStage::Keyring, DriveIssue::Keyring))?;
        Ok(self.replacement.set(fresh.access_token).is_ok())
    }

    fn rejected(&self, error: DriveError) {
        if error.issue.needs_authorization() {
            failed(self.rt, &error.into());
        }
    }
}

fn require_backup(rt: &AppRuntime) -> CoreResult<()> {
    rt.service.ensure_writable()?;
    if !rt.service.drive_status().can_backup() {
        return Err(CoreError::Validation(
            "请先授权 Google Drive 并核验设备状态。".into(),
        ));
    }
    Ok(())
}

pub(super) async fn access(rt: &AppRuntime, writing: bool) -> CoreResult<Access<'_>> {
    let binding = rt.drive_control.binding.read().await;
    if writing {
        require_backup(rt)?;
    }
    let status = rt.service.drive_status();
    if status.needs_authorization() {
        return Err(DriveError::new(
            DriveStage::Refresh,
            status.issue().unwrap_or(DriveIssue::GrantExpired),
        )
        .into());
    }
    let cred = credential(rt, None)
        .await?
        .ok_or_else(|| CoreError::Validation("请先授权 Google Drive。".into()))?;
    let mut scope = Access::new(rt, cred);
    scope._binding = Some(binding);
    scope.writing = writing;
    Ok(scope)
}

async fn verify(rt: &AppRuntime, takeover_from: Option<&str>) -> CoreResult<DriveStatus> {
    let Some(cred) = credential(rt, None).await? else {
        rt.service.set_drive_status(DriveStatus::default());
        return Ok(DriveStatus::default());
    };
    let access = Access::new(rt, cred);
    let start = Utc::now();
    let lock = tokio::time::timeout(
        CHECK_LIMIT,
        rt.drive
            .acquire_device_lock(&access, &rt.device_id, &rt.hostname, takeover_from),
    )
    .await
    .map_err(|_| DriveError::new(DriveStage::CheckLock, DriveIssue::Timeout))??;
    rt.service.session().check()?;
    // A 401 may have rotated the credential during the check. Publish only
    // the current grant and never override a concurrent terminal failure.
    let refresh = rt.drive_control.refresh.lock().await;
    if refresh.rejected {
        return Err(DriveError::new(DriveStage::Refresh, DriveIssue::GrantExpired).into());
    }
    let latest = rt.service.drive_status();
    if latest.needs_authorization() {
        return Ok(latest);
    }
    let current = stored(rt)
        .await?
        .ok_or_else(|| DriveError::new(DriveStage::Keyring, DriveIssue::Keyring))?;
    let status = DriveStatus::checked(
        lock,
        start,
        date(current.refresh_token_expires_at.as_deref()),
    );
    rt.service.set_drive_status(status.clone());
    if status.can_backup() {
        update_metadata(rt, &current).await;
    }
    Ok(status)
}

async fn verify_bound(rt: &AppRuntime, takeover_from: Option<&str>) -> DriveStatus {
    let started = Instant::now();
    match verify(rt, takeover_from).await {
        Ok(status) => status,
        Err(error) => {
            let problem = issue(&error);
            tracing::warn!(
                code = problem.code(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                "Drive lock check failed"
            );
            failed(rt, &error)
        }
    }
}

pub async fn check_drive_lock(rt: &AppRuntime, takeover_from: Option<&str>) -> DriveStatus {
    let start = Instant::now();
    let mut last = rt.drive_control.checking.lock().await;
    let _binding = rt.drive_control.binding.read().await;
    let status = rt.service.drive_status();
    if status.authorization == DriveAuthorization::Reauthorize
        || (takeover_from.is_none() && last.is_some_and(|done| done >= start))
    {
        return status;
    }
    let result = verify_bound(rt, takeover_from).await;
    *last = Some(Instant::now());
    result
}

pub(super) async fn install(
    rt: &AppRuntime,
    grant: &GoogleDriveCredential,
) -> CoreResult<DriveStatus> {
    let _binding = rt.drive_control.binding.write().await;
    rt.service.session().check()?;
    let previous = rt.service.drive_status();
    if previous.remote().is_some() {
        rt.service.ensure_writable()?;
    }
    rt.service.set_drive_status(DriveStatus {
        authorization: DriveAuthorization::Authorized,
        lock: DriveLock::Checking,
        refresh_expires_at: date(grant.refresh_token_expires_at.as_deref()),
    });
    if let Err(error) = rt.service.store_drive_grant(grant).await {
        rt.service.set_drive_status(previous);
        return Err(keyring_error(error));
    }
    *rt.drive_control.refresh.lock().await = RefreshState::default();
    let status = verify_bound(rt, None).await;
    rt.service.session().check()?;
    Ok(status)
}

pub async fn disconnect(rt: &AppRuntime) -> CoreResult<()> {
    let _attempt = rt
        .drive_control
        .authorizing
        .try_lock()
        .map_err(|_| CoreError::Conflict("请先完成或取消云盘授权。".into()))?;
    let _binding = rt.drive_control.binding.write().await;
    rt.service.delete_credential("google_drive").await?;
    *rt.drive_control.refresh.lock().await = RefreshState::default();
    rt.service.set_drive_status(DriveStatus::default());
    Ok(())
}
