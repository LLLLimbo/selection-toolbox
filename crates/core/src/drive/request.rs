//! Google error bodies can contain account, file and credential information.
//! Nothing from them crosses this boundary except an allowlisted classification.
use crate::error::{CoreError, CoreResult};
use reqwest::{header, RequestBuilder, Response, StatusCode};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveStage {
    Exchange,
    Profile,
    Refresh,
    Keyring,
    List,
    Metadata,
    Download,
    Upload,
    LockWrite,
    CheckLock,
    ClaimProbe,
    Claim,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DriveIssue {
    #[error("Google Drive 授权已失效，请重新授权。")]
    GrantExpired,
    #[error("未获得 Google Drive 离线授权，请重新授权。")]
    MissingRefresh,
    #[error("Google Drive 客户端配置无效，请检查客户端版本或联系管理员。")]
    ClientConfig,
    #[error("Google Drive 权限不足，请重新授权并允许云盘访问。")]
    Permissions,
    #[error("Google Drive 访问受限，请检查账号或组织的访问权限。")]
    Restricted,
    #[error("Google Drive 无法验证当前授权，请重新授权。")]
    Unauthorized,
    #[error("Google Drive 暂时无法连接，请检查网络后重试。")]
    Network,
    #[error("Google Drive 响应超时，请稍后重试。")]
    Timeout,
    #[error("Google Drive 请求过于频繁，请稍后重试。")]
    RateLimited,
    #[error("Google Drive 服务暂不可用，请稍后重试。")]
    Server,
    #[error("Google Drive 存储空间不足，请释放空间后重试。")]
    StorageFull,
    #[error("无法读取或保存云盘授权，请解锁系统钥匙串后重试。")]
    Keyring,
    #[error("旧版设备锁仍有效，请退出所有旧版客户端，等待 15 分钟后重试。")]
    LegacyLock,
    #[error("无法确认云盘设备锁的归属或完整性，已暂停写入。")]
    LockInvalid,
    #[error("Google Drive 设备锁已过期，请重新检查云盘。")]
    LeaseExpired,
    #[error("未能确认 Google 账号，请重新选择原云盘账号。")]
    Identity,
    #[error("Google Drive 授权未完成，请重试。")]
    ExchangeFailed,
    #[error("无法核实 Google Drive 返回的数据，请重试。")]
    InvalidResponse,
    #[error("Google Drive 请求失败，请重试。")]
    RequestFailed,
}

impl DriveIssue {
    pub fn code(self) -> &'static str {
        match self {
            Self::GrantExpired => "DRIVE_GRANT_EXPIRED",
            Self::MissingRefresh => "DRIVE_OFFLINE_ACCESS",
            Self::ClientConfig => "DRIVE_CLIENT_CONFIG",
            Self::Permissions => "DRIVE_PERMISSIONS",
            Self::Restricted => "DRIVE_RESTRICTED",
            Self::Unauthorized => "DRIVE_UNAUTHORIZED",
            Self::Network => "DRIVE_NETWORK",
            Self::Timeout => "DRIVE_TIMEOUT",
            Self::RateLimited => "DRIVE_RATE_LIMIT",
            Self::Server => "DRIVE_SERVER",
            Self::StorageFull => "DRIVE_STORAGE_FULL",
            Self::Keyring => "DRIVE_KEYRING",
            Self::LegacyLock => "DRIVE_LEGACY_LOCK",
            Self::LockInvalid => "DRIVE_LOCK_INVALID",
            Self::LeaseExpired => "DRIVE_LEASE_EXPIRED",
            Self::Identity => "DRIVE_IDENTITY",
            Self::ExchangeFailed => "DRIVE_EXCHANGE",
            Self::InvalidResponse => "DRIVE_INVALID_RESPONSE",
            Self::RequestFailed => "DRIVE_REQUEST_FAILED",
        }
    }

    pub fn retryable(self) -> bool {
        matches!(
            self,
            Self::Network | Self::Timeout | Self::RateLimited | Self::Server
        )
    }

    pub fn needs_authorization(self) -> bool {
        matches!(
            self,
            Self::GrantExpired | Self::MissingRefresh | Self::Permissions | Self::Unauthorized
        )
    }

    pub fn message(self) -> String {
        if matches!(self, Self::RequestFailed | Self::InvalidResponse) {
            format!("{self}（{}）", self.code())
        } else {
            self.to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{message}", message = .issue.message())]
pub struct DriveError {
    pub stage: DriveStage,
    pub issue: DriveIssue,
    pub status: Option<u16>,
}

impl DriveError {
    pub fn new(stage: DriveStage, issue: DriveIssue) -> Self {
        Self {
            stage,
            issue,
            status: None,
        }
    }

    pub(super) fn invalid(stage: DriveStage) -> CoreError {
        Self::new(stage, DriveIssue::InvalidResponse).into()
    }

    fn response(stage: DriveStage, status: StatusCode, body: &Value) -> Self {
        use DriveIssue::*;
        let oauth = matches!(stage, DriveStage::Exchange | DriveStage::Refresh);
        let reason = body["error"]["errors"][0]["reason"].as_str().unwrap_or("");
        let issue = match status.as_u16() {
            408 | 504 => Timeout,
            429 => RateLimited,
            500..=599 => Server,
            400..=499 if oauth => match body["error"].as_str() {
                Some("invalid_grant") if stage == DriveStage::Refresh && status == 400 => {
                    GrantExpired
                }
                Some("invalid_client" | "unauthorized_client" | "invalid_scope") => ClientConfig,
                Some("admin_policy_enforced" | "access_denied") => Restricted,
                _ if stage == DriveStage::Exchange => ExchangeFailed,
                _ => RequestFailed,
            },
            401 => Unauthorized,
            403 => match reason {
                "rateLimitExceeded" | "userRateLimitExceeded" | "sharingRateLimitExceeded" => {
                    RateLimited
                }
                "insufficientPermissions" | "authError" => Permissions,
                "accessNotConfigured" | "serviceDisabled" => ClientConfig,
                "storageQuotaExceeded" => StorageFull,
                _ => Restricted,
            },
            412 if stage == DriveStage::LockWrite => LockInvalid,
            _ => RequestFailed,
        };
        Self {
            stage,
            issue,
            status: Some(status.as_u16()),
        }
    }
}

/// One token scope per logical operation. A 401 can replace the bearer once
/// without replaying earlier uploads, conditional writes, or downloads.
pub trait DriveToken: Sync {
    fn bearer(&self) -> CoreResult<&str>;
    fn rejected(&self, _error: DriveError) {}
    fn refresh_after_401(&self) -> impl std::future::Future<Output = CoreResult<bool>> + Send {
        std::future::ready(Ok(false))
    }
}

impl DriveToken for str {
    fn bearer(&self) -> CoreResult<&str> {
        Ok(self)
    }
}

impl DriveToken for String {
    fn bearer(&self) -> CoreResult<&str> {
        Ok(self)
    }
}

pub(super) async fn authorized(
    request: RequestBuilder,
    token: &(impl DriveToken + ?Sized),
    stage: DriveStage,
) -> CoreResult<Response> {
    let first = request
        .try_clone()
        .ok_or_else(|| DriveError::invalid(stage))?;
    let mut result = send(first.bearer_auth(token.bearer()?), stage).await;
    if matches!(&result, Err(CoreError::Drive(e)) if e.issue == DriveIssue::Unauthorized)
        && token.refresh_after_401().await?
    {
        result = send(request.bearer_auth(token.bearer()?), stage).await;
    }
    if let Err(CoreError::Drive(error)) = &result {
        token.rejected(*error);
    }
    result
}

pub(super) async fn send(request: RequestBuilder, stage: DriveStage) -> CoreResult<Response> {
    let start = Instant::now();
    // Leave time in the device-check budget to read back an uncertain write.
    let request = if stage == DriveStage::LockWrite {
        request.timeout(Duration::from_secs(6))
    } else {
        request
    };
    let mut retries = 0;
    loop {
        let req = request
            .try_clone()
            .ok_or_else(|| DriveError::invalid(stage))?;
        let mut retry_after = 0;
        let failure = match req.send().await {
            Ok(response) => {
                let status = response.status();
                if status.is_success() || (stage == DriveStage::ClaimProbe && status == 412) {
                    return Ok(response);
                }
                retry_after = response
                    .headers()
                    .get(header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let body = response.json().await.unwrap_or(Value::Null);
                DriveError::response(stage, status, &body)
            }
            Err(e) => DriveError::new(
                stage,
                if e.is_timeout() {
                    DriveIssue::Timeout
                } else {
                    DriveIssue::Network
                },
            ),
        };
        tracing::warn!(?stage, code = failure.issue.code(), status = ?failure.status,
            elapsed_ms = start.elapsed().as_millis() as u64, retries, "Google Drive request failed");
        let safe_retry = matches!(
            stage,
            DriveStage::List | DriveStage::Metadata | DriveStage::Download | DriveStage::Profile
        ) || (stage == DriveStage::Refresh && failure.status.is_some());
        if !safe_retry || !failure.issue.retryable() || retries >= 2 || retry_after > 2 {
            return Err(failure.into());
        }
        let delay = Duration::from_millis(250 << retries).max(Duration::from_secs(retry_after));
        retries += 1;
        tokio::time::sleep(delay).await;
    }
}
