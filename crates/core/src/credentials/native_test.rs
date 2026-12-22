//! Opt-in native integration check with a unique, disposable keyring service.
use super::*;
use crate::{
    integrations::{Assistant, Connectors},
    workspace::{Binding, Owner, WorkspaceCatalog},
};
use std::sync::{Arc, Mutex};

struct TestVault {
    system: OsKeyringStore,
    keys: Mutex<Vec<String>>,
}

impl TestVault {
    fn clear(&self) -> CoreResult<()> {
        for key in self.keys.lock().unwrap().iter() {
            self.system.delete_secret(key)?;
            if self.system.get_secret(key)?.is_some() {
                return Err(CoreError::Conflict("test key cleanup failed".into()));
            }
        }
        Ok(())
    }
}
impl Drop for TestVault {
    fn drop(&mut self) {
        let _ = self.clear();
    }
}
impl SecretStore for TestVault {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        self.system.get_secret(key)
    }
    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        self.keys.lock().unwrap().push(key.into());
        self.system.set_secret(key, value)
    }
    fn delete_secret(&self, key: &str) -> CoreResult<()> {
        self.system.delete_secret(key)
    }
}

#[tokio::test]
#[ignore = "uses a dedicated disposable service in the native system keyring"]
async fn native_keyring_upgrade_and_switch() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(TestVault {
        system: OsKeyringStore {
            service: format!("{}.test-{}", KEYRING_SERVICE, uuid::Uuid::new_v4().simple()),
        },
        keys: Mutex::default(),
    });
    let cat = WorkspaceCatalog::new(dir.path().to_owned(), vault.clone());
    let a = Owner::from_subject("https://test.invalid", "a").unwrap();
    let b = Owner::from_subject("https://test.invalid", "b").unwrap();
    let keys = [KEY_SEERFAR, KEY_DIANXIAOMI, KEY_GOOGLE_DRIVE];
    let legacy = generate_random_token(32);
    let new = generate_random_token(32);
    let db = a
        .open(
            &dir.path().join("ozon_selection.db"),
            vault.clone(),
            Some(Binding::New),
        )
        .await
        .unwrap();
    db.pool().close().await;
    for key in keys {
        vault.set_secret(key, &legacy).unwrap();
    }
    let (other, db) = cat.open(&b, Some(Binding::New)).await.unwrap();
    for key in keys {
        assert!(other.secrets().get_secret(key).unwrap().is_none());
        other.secrets().set_secret(key, &new).unwrap();
    }
    db.pool().close().await;
    let (original, db) = cat.open(&a, None).await.unwrap();
    for key in keys {
        assert!(original.secrets().get_secret(key).unwrap().as_ref() == Some(&legacy));
        assert!(vault.get_secret(key).unwrap().is_none());
        assert!(other.secrets().get_secret(key).unwrap().as_ref() == Some(&new));
    }
    db.pool().close().await;
    let links = Connectors::load(&a, vault.clone()).unwrap();
    links.enable(Assistant::Antigravity).unwrap();
    assert!(Connectors::load(&a, vault.clone())
        .unwrap()
        .enabled(Assistant::Antigravity));
    assert!(!Connectors::load(&b, vault.clone())
        .unwrap()
        .enabled(Assistant::Antigravity));
    vault.clear().unwrap();
}
