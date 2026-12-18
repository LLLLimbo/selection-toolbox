//! The disk flag carries no identity. A missing/invalid flag denies recovery
//! even when the OS failed to delete a previous refresh credential.
use super::{AuthError, Refresh};
use ozon_sel_core::credentials::{SecretStore, KEY_LOGTO_REFRESH};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Vault {
    pub dir: PathBuf,
    pub store: Arc<dyn SecretStore>,
}

impl Vault {
    async fn work<T: Send + 'static>(
        &self,
        f: impl FnOnce(Self) -> Result<T, AuthError> + Send + 'static,
    ) -> Result<T, AuthError> {
        let this = self.clone();
        tokio::task::spawn_blocking(move || f(this))
            .await
            .map_err(|_| AuthError::Keyring)?
    }

    fn flag(&self) -> PathBuf {
        self.dir.join("login-state")
    }

    fn set_flag(&self, value: &[u8]) -> Result<(), AuthError> {
        let mut file =
            tempfile::NamedTempFile::new_in(&self.dir).map_err(|_| AuthError::Workspace)?;
        file.write_all(value)
            .and_then(|_| file.as_file().sync_all())
            .map_err(|_| AuthError::Workspace)?;
        file.persist(self.flag())
            .map_err(|_| AuthError::Workspace)?;
        Ok(())
    }

    pub async fn load(&self) -> Result<(Option<Refresh>, bool), AuthError> {
        self.work(|v| {
            match std::fs::read(v.flag()) {
                Ok(value) if value == b"resume" => {}
                Ok(_) => return Ok((None, true)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((None, false)),
                Err(_) => return Err(AuthError::Workspace),
            }
            let value = v
                .store
                .get_secret(KEY_LOGTO_REFRESH)
                .map_err(|_| AuthError::Keyring)?;
            match value {
                Some(raw) => Ok((
                    Some(serde_json::from_str(&raw).map_err(|_| AuthError::Invalid)?),
                    false,
                )),
                None => Ok((None, true)),
            }
        })
        .await
    }

    /// Serialized by the login controller. Only an explicit new login may
    /// change the recovery flag from denied to enabled.
    pub async fn save(
        &self,
        refresh: Option<&Refresh>,
        interactive: bool,
    ) -> Result<(), AuthError> {
        let Some(refresh) = refresh else {
            return self.clear().await;
        };
        let encoded = serde_json::to_string(refresh).map_err(|_| AuthError::Keyring)?;
        self.work(move |v| {
            v.store
                .set_secret(KEY_LOGTO_REFRESH, &encoded)
                .map_err(|_| AuthError::Keyring)?;
            if interactive {
                v.set_flag(b"resume")?;
            }
            Ok(())
        })
        .await
    }

    pub async fn clear(&self) -> Result<(), AuthError> {
        self.work(|v| {
            let disabled =
                v.set_flag(b"signed-out").is_ok() || std::fs::remove_file(v.flag()).is_ok();
            let deleted = v.store.delete_secret(KEY_LOGTO_REFRESH).is_ok();
            if disabled && deleted {
                Ok(())
            } else {
                Err(AuthError::Cleanup)
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ozon_sel_core::credentials::MemorySecretStore;
    use ozon_sel_core::error::{CoreError, CoreResult};

    struct Undeletable(MemorySecretStore);
    impl SecretStore for Undeletable {
        fn get_secret(&self, k: &str) -> CoreResult<Option<String>> {
            self.0.get_secret(k)
        }
        fn set_secret(&self, k: &str, v: &str) -> CoreResult<()> {
            self.0.set_secret(k, v)
        }
        fn delete_secret(&self, _: &str) -> CoreResult<()> {
            Err(CoreError::AuthRequired)
        }
    }

    #[tokio::test]
    async fn failed_keyring_delete_and_a_late_rotation_cannot_reenable_resume() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault {
            dir: dir.path().to_owned(),
            store: Arc::new(Undeletable(MemorySecretStore::new())),
        };
        let refresh = Refresh {
            issuer: "issuer".into(),
            client: "app".into(),
            owner: "owner".into(),
            nonce: "n".into(),
            token: "temporary fixture".into(),
        };
        assert!(vault.load().await.unwrap().0.is_none());
        vault.save(Some(&refresh), true).await.unwrap();
        assert_eq!(std::fs::read(vault.flag()).unwrap(), b"resume");
        assert!(vault.load().await.unwrap().0.is_some());
        assert_eq!(vault.clear().await, Err(AuthError::Cleanup));
        vault.save(Some(&refresh), false).await.unwrap();
        assert!(vault.load().await.unwrap().0.is_none());
    }
}
