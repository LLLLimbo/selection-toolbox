use crate::error::{CoreError, CoreResult};
use rand::distributions::Alphanumeric;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::RwLock;

#[cfg(test)]
#[path = "credentials/native_test.rs"]
mod native_test;

pub const KEYRING_SERVICE: &str = if cfg!(debug_assertions) {
    "com.ozon-selection.toolbox.development"
} else {
    "com.ozon-selection.toolbox"
};

pub const KEY_SEERFAR: &str = "seerfar_credential";
pub const KEY_DIANXIAOMI: &str = "dianxiaomi_credential";
pub const KEY_GOOGLE_DRIVE: &str = "google_drive_credential";
pub const KEY_MCP_TOKEN: &str = "mcp_ipc_access_token";
pub const KEY_WORKSPACE_OWNER: &str = "workspace_owner_v1";
pub const KEY_LOGTO_REFRESH: &str = "logto_refresh_v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeerfarCredential {
    pub username: String,
    pub password: String,
}

impl SeerfarCredential {
    pub fn sanitize(&mut self) {
        self.username = sanitize_credential_token(&self.username);
    }

    pub fn sanitized(mut self) -> Self {
        self.sanitize();
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DianxiaomiCredential {
    pub app_id: String,
    pub app_secret: String,
    pub access_token: String,
    pub refresh_token: String,
    pub access_token_expires_at: Option<String>,
    pub refresh_token_expires_at: Option<String>,
}

impl DianxiaomiCredential {
    pub fn sanitize(&mut self) {
        self.app_id = sanitize_credential_token(&self.app_id);
        self.app_secret = sanitize_credential_token(&self.app_secret);
        self.access_token = sanitize_credential_token(&self.access_token);
        self.refresh_token = sanitize_credential_token(&self.refresh_token);
    }

    pub fn sanitized(mut self) -> Self {
        self.sanitize();
        self
    }
}

/// Strips whitespace, control characters, and invisible copy-paste characters
/// (BOM, zero-width spaces, NBSP, full-width spaces) from API keys, tokens, and IDs.
pub fn sanitize_credential_token(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !c.is_control()
                && !matches!(
                    *c,
                    '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}'
                )
        })
        .collect()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GoogleDriveCredential {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: Option<String>,
    pub account_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token_expires_at: Option<String>,
    /// Keep the original account binding but never replay a rejected grant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reauthorization_required: bool,
}

impl std::fmt::Debug for GoogleDriveCredential {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("GoogleDriveCredential").finish_non_exhaustive()
    }
}

pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>>;
    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()>;
    fn delete_secret(&self, key: &str) -> CoreResult<()>;
}

/// OS native keyring store (macOS Keychain, Windows Credential Manager, Linux Secret Service).
pub struct OsKeyringStore {
    service: String,
}

impl OsKeyringStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }
}

impl Default for OsKeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for OsKeyringStore {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|e| CoreError::Internal(format!("Keyring init failed: {e}")))?;
        match entry.get_password() {
            Ok(val) => Ok(Some(val)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CoreError::Internal(format!("Keyring read failed: {e}"))),
        }
    }

    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|e| CoreError::Internal(format!("Keyring init failed: {e}")))?;
        entry
            .set_password(value)
            .map_err(|e| CoreError::Internal(format!("Keyring write failed: {e}")))
    }

    fn delete_secret(&self, key: &str) -> CoreResult<()> {
        let entry = keyring::Entry::new(&self.service, key)
            .map_err(|e| CoreError::Internal(format!("Keyring init failed: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CoreError::Internal(format!("Keyring delete failed: {e}"))),
        }
    }
}

/// In-memory store for deterministic unit/integration tests and CI environments without a keyring daemon.
#[derive(Default)]
pub struct MemorySecretStore {
    inner: RwLock<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        let guard = self
            .inner
            .read()
            .map_err(|_| CoreError::Internal("Secret store lock poisoned".to_string()))?;
        Ok(guard.get(key).cloned())
    }

    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::Internal("Secret store lock poisoned".to_string()))?;
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete_secret(&self, key: &str) -> CoreResult<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| CoreError::Internal("Secret store lock poisoned".to_string()))?;
        guard.remove(key);
        Ok(())
    }
}

/// Returns a safe masked representation of a secret for UI display (never exposes full secret).
pub fn mask_secret(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 4 {
        return "••••".to_string();
    }
    if chars.len() <= 8 {
        let prefix: String = chars[..2].iter().collect();
        return format!("{prefix}••••");
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 3..].iter().collect();
    format!("{prefix}••••{suffix}")
}

/// Generates a cryptographically strong random token for local MCP IPC authentication.
pub fn generate_random_token(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

/// Ensures an MCP IPC token exists in the secret store and returns it.
pub fn get_or_create_mcp_token(store: &dyn SecretStore) -> CoreResult<String> {
    if let Some(existing) = store.get_secret(KEY_MCP_TOKEN)? {
        if !existing.is_empty() {
            return Ok(existing);
        }
    }
    let token = generate_random_token(48);
    store.set_secret(KEY_MCP_TOKEN, &token)?;
    Ok(token)
}
