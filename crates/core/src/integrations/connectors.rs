//! Connection IDs are public, device-local routing labels. Only the keyring
//! holds the corresponding random credential. Neither travels in snapshots.
use super::Assistant;
use crate::{
    credentials::{generate_random_token, SecretStore},
    error::{CoreError, CoreResult},
    workspace::Owner,
};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use subtle::ConstantTimeEq;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorId(String);

impl ConnectorId {
    pub fn parse(value: &str) -> CoreResult<Self> {
        if value.len() != 16
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(CoreError::Validation("助手连接标识无效".into()));
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn name(&self) -> String {
        format!("ozon-selection-{}", self.0)
    }
    pub fn label(&self, label: &str) -> String {
        format!("{label} · {}", self.0)
    }

    pub(crate) fn task_scope(&self) -> String {
        format!("本任务仅允许使用 {}。先调用此连接的 ping，失败或任何调用返回 AUTH_REQUIRED 时立即结束。不得切换连接、重试或代登录。使用独立浏览器会话并核对 Seerfar 登录账号与本连接的凭据一致，无法核对时停止，禁止复用其他账号会话。", self.name())
    }

    fn key(&self) -> String {
        format!("mcp/v2/{}", self.0)
    }
    pub fn credential(&self, vault: &dyn SecretStore) -> CoreResult<Option<String>> {
        vault.get_secret(&self.key())
    }
}

struct Link {
    slot: String,
    id: ConnectorId,
    secret: String,
    enabled: AtomicBool,
}

/// Immutable mapping for one verified workspace. Never expose the vault
/// itself or derive an ID from the currently selected global assistant.
pub struct Connectors {
    vault: Arc<dyn SecretStore>,
    links: BTreeMap<Assistant, Link>,
}

impl Connectors {
    fn slot(owner: &Owner, assistant: Assistant) -> String {
        format!("ws/v2/{}/connector/{}", owner.digest(), assistant.id())
    }

    pub(crate) fn configured(owner: &Owner, vault: &dyn SecretStore) -> CoreResult<bool> {
        for assistant in Assistant::ALL {
            if vault.get_secret(&Self::slot(owner, assistant))?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Invoke on a blocking worker. A new account starts with no grants.
    pub fn load(owner: &Owner, vault: Arc<dyn SecretStore>) -> CoreResult<Self> {
        let mut links = BTreeMap::new();
        for assistant in Assistant::ALL {
            let slot = Self::slot(owner, assistant);
            let (id, secret, enabled) = match vault.get_secret(&slot)? {
                Some(raw) => {
                    let (label, secret) = raw.split_once(':').ok_or(CoreError::OwnerMismatch)?;
                    let id = ConnectorId::parse(label)?;
                    if secret.len() != 48 {
                        return Err(CoreError::OwnerMismatch);
                    }
                    let enabled = id.credential(vault.as_ref())?.as_deref() == Some(secret);
                    (id, secret.to_owned(), enabled)
                }
                None => {
                    let id = ConnectorId(uuid::Uuid::new_v4().simple().to_string()[..16].into());
                    (id, generate_random_token(48), false)
                }
            };
            links.insert(
                assistant,
                Link {
                    slot,
                    id,
                    secret,
                    enabled: AtomicBool::new(enabled),
                },
            );
        }
        Ok(Self { vault, links })
    }

    pub fn id(&self, assistant: Assistant) -> &ConnectorId {
        &self.links[&assistant].id
    }

    pub fn enabled(&self, assistant: Assistant) -> bool {
        self.links[&assistant].enabled.load(Ordering::Acquire)
    }

    /// Invoked only by an explicit assistant connection setup.
    pub fn enable(&self, assistant: Assistant) -> CoreResult<()> {
        let link = &self.links[&assistant];
        let record = format!("{}:{}", link.id.as_str(), link.secret);
        let stored = self.vault.get_secret(&link.slot)?;
        let key = link.id.credential(self.vault.as_ref())?;
        if stored.as_ref().is_some_and(|s| s != &record)
            || key
                .as_ref()
                .is_some_and(|s| stored.is_none() || s != &link.secret)
        {
            return Err(CoreError::OwnerMismatch);
        }
        if stored.is_none() {
            self.vault.set_secret(&link.slot, &record)?;
        }
        if key.is_none() {
            self.vault.set_secret(&link.id.key(), &link.secret)?;
        }
        if self.vault.get_secret(&link.slot)?.as_deref() != Some(&record)
            || link.id.credential(self.vault.as_ref())?.as_deref() != Some(&link.secret)
        {
            return Err(CoreError::AuthRequired);
        }
        link.enabled.store(true, Ordering::Release);
        Ok(())
    }

    pub fn verify(&self, assistant: Assistant, id: &str, proof: &str) -> CoreResult<()> {
        let link = &self.links[&assistant];
        if !self.enabled(assistant) || link.id.as_str() != id {
            return Err(CoreError::AuthRequired);
        }
        if !bool::from(link.secret.as_bytes().ct_eq(proof.as_bytes())) {
            return Err(CoreError::Unauthorized("本机连接凭据无效".into()));
        }
        Ok(())
    }
}
