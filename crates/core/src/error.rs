use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiErrorPayload {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorEnvelope {
    pub error: ApiErrorPayload,
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Session lock is held by another worker: {0}")]
    LockHeld(String),

    #[error("Task lease lost or expired: {0}")]
    LeaseLost(String),

    #[error("Task was canceled: {0}")]
    TaskCanceled(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("当前工作区只读。{0}")]
    ReadOnly(String),

    #[error("{0}")]
    InactiveAssistant(String),

    #[error("请先在选品工具箱登录。自动任务请结束本轮，不要重试。")]
    AuthRequired,

    #[error("无法确认数据归属于当前账号，已停止操作。")]
    OwnerMismatch,

    #[error("此备份没有账号归属信息，请确认来源后手动恢复。")]
    LegacySnapshot,

    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    #[error("External API error ({code}): {message}")]
    ExternalApi { code: String, message: String },

    #[error(transparent)]
    Drive(#[from] crate::drive::DriveError),

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl CoreError {
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::LockHeld(_) => "LOCK_HELD",
            CoreError::LeaseLost(_) => "LEASE_LOST",
            CoreError::TaskCanceled(_) => "TASK_CANCELED",
            CoreError::Validation(_) => "VALIDATION",
            CoreError::NotFound(_) => "NOT_FOUND",
            CoreError::Conflict(_) => "CONFLICT",
            CoreError::ReadOnly(_) => "READ_ONLY",
            CoreError::InactiveAssistant(_) => "ASSISTANT_INACTIVE",
            CoreError::AuthRequired => "AUTH_REQUIRED",
            CoreError::OwnerMismatch => "OWNER_MISMATCH",
            CoreError::LegacySnapshot => "LEGACY_SNAPSHOT",
            CoreError::Unauthorized(_) => "UNAUTHORIZED",
            CoreError::ExternalApi { .. } => "EXTERNAL_API",
            CoreError::Drive(err) => err.issue.code(),
            CoreError::Database(_) => "DB_ERROR",
            CoreError::Io(_) => "IO_ERROR",
            CoreError::Serde(_) => "SERDE_ERROR",
            CoreError::Internal(_) => "INTERNAL",
        }
    }

    pub fn to_envelope(&self) -> ApiErrorEnvelope {
        ApiErrorEnvelope {
            error: ApiErrorPayload {
                code: self.code().to_string(),
                message: self.to_string(),
            },
        }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
