use ozon_sel_core::credentials::{MemorySecretStore, SecretStore, KEY_WORKSPACE_OWNER};
use ozon_sel_core::db::Database;
use ozon_sel_core::error::CoreError;
use ozon_sel_core::workspace::{Binding, Owner};
use std::path::Path;
use std::sync::Arc;

fn owner() -> Owner {
    Owner::from_subject("https://tenant/oidc", "person-a").unwrap()
}
fn other() -> Owner {
    Owner::from_subject("https://tenant/oidc", "person-b").unwrap()
}

async fn legacy(path: &Path) {
    let db = Database::open(path).await.unwrap();
    for table in ["research_tasks", "session_locks"] {
        sqlx::query(&format!("ALTER TABLE {table} DROP COLUMN desktop_run"))
            .execute(db.pool())
            .await
            .unwrap();
    }
    sqlx::query("DROP TABLE workspace_owner")
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version >= 4")
        .execute(db.pool())
        .await
        .unwrap();
    db.pool().close().await;
    // Establish a stable byte-for-byte baseline after the fixture's own WAL
    // writes, before the read-only ownership checks start.
    Database::checkpoint_for_restore(path).await.unwrap();
}

#[tokio::test]
async fn legacy_consent_is_explicit_and_stable_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");
    legacy(&path).await;
    let store = Arc::new(MemorySecretStore::new());
    let original = std::fs::read(&path).unwrap();
    assert_eq!(
        owner().probe(&path, store.clone()).await.unwrap(),
        Binding::Legacy
    );
    for consent in [None, Some(Binding::New)] {
        assert!(matches!(
            owner().open(&path, store.clone(), consent).await,
            Err(CoreError::AuthRequired)
        ));
        assert!(store.get_secret(KEY_WORKSPACE_OWNER).unwrap().is_none());
        assert!(
            std::fs::read(&path).unwrap() == original,
            "unconfirmed workspace was modified"
        );
    }
    let db = owner()
        .open(&path, store.clone(), Some(Binding::Legacy))
        .await
        .unwrap();
    let digest: String = sqlx::query_scalar("SELECT identity_hash FROM workspace_owner")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(digest, owner().digest());
    assert_eq!(digest.len(), 64);
    db.pool().close().await;
    assert_eq!(
        owner().probe(&path, store.clone()).await.unwrap(),
        Binding::Matched
    );
    assert!(matches!(
        other().probe(&path, store.clone()).await,
        Err(CoreError::OwnerMismatch)
    ));
    let wrong_issuer = Owner::from_subject("https://other/oidc", "person-a").unwrap();
    assert!(wrong_issuer
        .open(&path, store.clone(), Some(Binding::Legacy))
        .await
        .is_err());
    store.delete_secret(KEY_WORKSPACE_OWNER).unwrap();
    assert!(other()
        .open(&path, store.clone(), Some(Binding::New))
        .await
        .is_err());
    owner()
        .open(&path, store.clone(), None)
        .await
        .unwrap()
        .pool()
        .close()
        .await;
    assert!(store
        .get_secret(KEY_WORKSPACE_OWNER)
        .unwrap()
        .unwrap()
        .starts_with("ready:"));
    assert_eq!(
        std::fs::read_dir(dir.path().join("pre_migration_backups"))
            .unwrap()
            .count(),
        1
    );
    // A ready keyring anchor must not silently create a missing database.
    let missing = dir.path().join("missing.db");
    assert!(matches!(
        owner().open(&missing, store, None).await,
        Err(CoreError::OwnerMismatch)
    ));
    assert!(!missing.exists());
}

#[tokio::test]
async fn interrupted_bind_only_allows_original_principal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.db");
    let store = Arc::new(MemorySecretStore::new());
    assert_eq!(
        owner().probe(&path, store.clone()).await.unwrap(),
        Binding::New
    );
    assert!(owner().open(&path, store.clone(), None).await.is_err());
    assert!(!path.exists());
    store
        .set_secret(
            KEY_WORKSPACE_OWNER,
            &format!("pending:{}", owner().digest()),
        )
        .unwrap();
    assert!(other()
        .open(&path, store.clone(), Some(Binding::New))
        .await
        .is_err());
    assert!(!path.exists());
    Database::open(&path).await.unwrap().pool().close().await;
    assert!(other().open(&path, store.clone(), None).await.is_err());
    let db = owner().open(&path, store.clone(), None).await.unwrap();
    sqlx::query("DELETE FROM workspace_owner")
        .execute(db.pool())
        .await
        .unwrap();
    db.pool().close().await;
    for marker in [Some("corrupt"), None] {
        if let Some(value) = marker {
            store.set_secret(KEY_WORKSPACE_OWNER, value).unwrap();
        } else {
            store.delete_secret(KEY_WORKSPACE_OWNER).unwrap();
        }
        assert!(owner()
            .open(&path, store.clone(), Some(Binding::Legacy))
            .await
            .is_err());
        assert!(owner().prepare_snapshot(&path, true).await.is_err());
    }
}

#[tokio::test]
async fn only_a_pending_owner_can_resume_before_the_first_migration() {
    use sqlx::{migrate::Migrate, sqlite::SqliteConnectOptions, Connection, SqliteConnection};
    let dir = tempfile::tempdir().unwrap();
    for migrated in [false, true] {
        let path = dir.path().join(format!("blank-{migrated}.db"));
        let opts = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let mut conn = SqliteConnection::connect_with(&opts).await.unwrap();
        sqlx::query("PRAGMA user_version = 1")
            .execute(&mut conn)
            .await
            .unwrap();
        if migrated {
            conn.ensure_migrations_table().await.unwrap();
        }
        conn.close().await.unwrap();
        assert!(path.metadata().unwrap().len() > 0);
        let store = Arc::new(MemorySecretStore::new());
        assert!(owner()
            .open(&path, store.clone(), Some(Binding::New))
            .await
            .is_err());
        assert!(owner().prepare_snapshot(&path, true).await.is_err());
        store
            .set_secret(
                KEY_WORKSPACE_OWNER,
                &format!("pending:{}", owner().digest()),
            )
            .unwrap();
        assert!(other().open(&path, store.clone(), None).await.is_err());
        owner()
            .open(&path, store.clone(), None)
            .await
            .unwrap()
            .pool()
            .close()
            .await;
        assert_eq!(owner().probe(&path, store).await.unwrap(), Binding::Matched);
    }
}

#[tokio::test]
async fn legacy_snapshot_requires_consent_and_foreign_snapshot_is_never_adopted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("import.db");
    legacy(&path).await;
    assert!(matches!(
        owner().prepare_snapshot(&path, false).await,
        Err(CoreError::LegacySnapshot)
    ));
    owner().prepare_snapshot(&path, true).await.unwrap();
    for manual in [true, false] {
        assert!(matches!(
            other().prepare_snapshot(&path, manual).await,
            Err(CoreError::OwnerMismatch)
        ));
        owner().prepare_snapshot(&path, manual).await.unwrap();
    }
    assert_ne!(
        Owner::from_subject("abc", "d").unwrap().digest(),
        Owner::from_subject("ab", "cd").unwrap().digest()
    );
}

#[tokio::test]
async fn logout_only_requeues_locally_claimed_tasks_and_invalidates_old_handles() {
    use ozon_sel_core::{service::AppService, session::Session};
    let db = Database::open_in_memory().await.unwrap();
    let launch = || {
        AppService::new(
            db.clone(),
            Arc::new(MemorySecretStore::new()),
            None,
            Session::until(chrono::Utc::now() + chrono::TimeDelta::minutes(5)),
        )
    };
    let service = launch();
    service
        .acquire_session_lock("seerfar", "worker", 600, "mcp")
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO research_tasks(task_id,product_key,sku,title_ru,status,created_at,updated_at)
        VALUES('one','p1','1','a','queued','t','t')",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let claim = service
        .claim_research_task("worker", 600, "mcp")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claim.attempt, 1);
    sqlx::query("INSERT INTO research_tasks(task_id,product_key,sku,title_ru,status,desktop_run,attempts,created_at,updated_at)
        VALUES('two','p2','2','b','running','another-process',2,'t','t')").execute(db.pool()).await.unwrap();
    service.pause_workspace().await.unwrap();
    let stats: Vec<(String, i64, Option<String>)> =
        sqlx::query_as("SELECT status, attempts, lease_token FROM research_tasks ORDER BY task_id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(
        stats,
        vec![("queued".into(), 0, None), ("running".into(), 2, None)]
    );
    let audit_count =
        || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM audit_log").fetch_one(db.pool());
    let before = audit_count().await.unwrap();
    assert!(matches!(
        service.ping("mcp").await,
        Err(CoreError::AuthRequired)
    ));
    assert!(matches!(
        service.list_research_tasks().await,
        Err(CoreError::AuthRequired)
    ));
    assert!(matches!(
        service.get_credential_for_mcp("seerfar", "mcp").await,
        Err(CoreError::AuthRequired)
    ));
    assert_eq!(audit_count().await.unwrap(), before);
    let fresh = launch();
    fresh
        .acquire_session_lock("seerfar", "new-worker", 600, "mcp")
        .await
        .unwrap();
    let task = fresh
        .claim_research_task("new-worker", 600, "mcp")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(task.task_id, claim.task_id);
    assert_eq!(task.attempt, 1);
    assert_ne!(claim.lease_token, task.lease_token);
}
