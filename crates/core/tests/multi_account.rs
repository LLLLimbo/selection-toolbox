use ozon_sel_core::{
    credentials::{
        MemorySecretStore, SecretStore, KEY_DIANXIAOMI, KEY_GOOGLE_DRIVE, KEY_LOGTO_REFRESH,
        KEY_MCP_TOKEN, KEY_SEERFAR, KEY_WORKSPACE_OWNER,
    },
    db::Database,
    error::{CoreError, CoreResult},
    images::ImageCache,
    service::AppService,
    session::Session,
    workspace::{Binding, Owner, WorkspaceCatalog, WorkspacePlan},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tempfile::tempdir;

const DB: &str = "ozon_selection.db";
fn owner(id: &str) -> Owner {
    Owner::from_subject("https://example.invalid/oidc", id).unwrap()
}
fn session() -> Session {
    Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC)
}

#[tokio::test]
async fn upgrade_includes_a_commit_present_only_in_the_legacy_wal() {
    let writer = tempdir().unwrap();
    let store = Arc::new(MemorySecretStore::new());
    let db = seed(writer.path(), store.clone()).await;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(db.pool())
        .await
        .unwrap();
    let before = fs::read(writer.path().join(DB)).unwrap();
    product(&db, "only in WAL", &[]).await;
    assert!(before == fs::read(writer.path().join(DB)).unwrap());
    let crash = tempdir().unwrap();
    // Reproduce a crashed source before the last open connection checkpoints.
    fs::write(crash.path().join(DB), before).unwrap();
    let wal = format!("{DB}-wal");
    assert!(fs::copy(writer.path().join(&wal), crash.path().join(&wal)).unwrap() > 32);
    db.pool().close().await;
    let catalog = WorkspaceCatalog::new(crash.path().to_owned(), store);
    let (ctx, migrated) = catalog.open(&owner("a"), None).await.unwrap();
    assert_eq!(title(&migrated).await.as_deref(), Some("only in WAL"));
    migrated.pool().close().await;
    let backup = Database::open(ctx.directory().join("upgrade_backup").join(DB))
        .await
        .unwrap();
    assert_eq!(title(&backup).await.as_deref(), Some("only in WAL"));
    backup.pool().close().await;
}

#[tokio::test]
async fn missing_keyring_anchor_uses_database_identity_and_ignores_stale_hints() {
    let tmp = tempdir().unwrap();
    let store = Arc::new(MemorySecretStore::new());
    let db = seed(tmp.path(), store.clone()).await;
    let svc = AppService::new(db, store.clone(), None, session());
    svc.save_seerfar_credential(ozon_sel_core::credentials::SeerfarCredential {
        username: "before".into(),
        password: "fixture".into(),
    })
    .await
    .unwrap();
    svc.db().pool().close().await;
    store.delete_secret(KEY_SEERFAR).unwrap();
    store.delete_secret(KEY_WORKSPACE_OWNER).unwrap();
    let cat = WorkspaceCatalog::new(tmp.path().to_owned(), store.clone());
    assert_eq!(cat.plan(&owner("b")).await.unwrap(), WorkspacePlan::New);
    let (ctx, db) = cat.open(&owner("a"), None).await.unwrap();
    let service = AppService::new(db, ctx.secrets(), None, session());
    let status = service.list_credential_statuses().await.unwrap();
    assert_eq!(status.len(), 3);
    assert!(status
        .iter()
        .all(|c| !c.configured && c.masked_hint.is_none()));
    service.db().pool().close().await;
}

#[tokio::test]
async fn corrupt_or_missing_bound_database_never_assigns_orphan_credentials() {
    for damaged in [true, false] {
        let tmp = tempdir().unwrap();
        let store = Arc::new(MemorySecretStore::new());
        let a = owner("a");
        store
            .set_secret(KEY_WORKSPACE_OWNER, &format!("ready:{}", a.digest()))
            .unwrap();
        store.set_secret(KEY_SEERFAR, "legacy").unwrap();
        if damaged {
            fs::write(tmp.path().join(DB), b"broken").unwrap();
        }
        let cat = WorkspaceCatalog::new(tmp.path().to_owned(), store.clone());
        let (ctx, db) = cat.open(&owner("b"), Some(Binding::New)).await.unwrap();
        assert!(ctx.secrets().get_secret(KEY_SEERFAR).unwrap().is_none());
        db.pool().close().await;
        assert!(cat.open(&a, Some(Binding::New)).await.is_err());
        assert!(cat.open(&a, Some(Binding::Legacy)).await.is_err());
        assert!(!cat.context(&a).directory().exists());
        assert_eq!(
            store.get_secret(KEY_SEERFAR).unwrap().as_deref(),
            Some("legacy")
        );
        assert_eq!(tmp.path().join(DB).exists(), damaged);
    }
}

#[tokio::test]
async fn damaged_or_swapped_targets_do_not_fall_back_to_an_empty_database() {
    let tmp = tempdir().unwrap();
    let store = Arc::new(MemorySecretStore::new());
    let cat = WorkspaceCatalog::new(tmp.path().to_owned(), store);
    for user in ["a", "b"] {
        let (_, db) = cat.open(&owner(user), Some(Binding::New)).await.unwrap();
        product(&db, user, &[]).await;
        db.pool().close().await;
        Database::checkpoint_for_restore(db.path().unwrap())
            .await
            .unwrap();
    }
    let b = cat.context(&owner("b"));
    let a = cat.context(&owner("a"));
    fs::copy(b.database(), a.database()).unwrap();
    for choice in [None, Some(Binding::New), Some(Binding::Legacy)] {
        assert!(cat.open(&owner("a"), choice).await.is_err());
    }
    let (_, db) = cat.open(&owner("b"), None).await.unwrap();
    assert_eq!(title(&db).await.as_deref(), Some("b"));
    db.pool().close().await;
}
async fn seed(path: &Path, store: Arc<dyn SecretStore>) -> Database {
    owner("a")
        .open(&path.join(DB), store, Some(Binding::New))
        .await
        .unwrap()
}

async fn product(db: &Database, name: &str, images: &[String]) {
    sqlx::query(
        "INSERT INTO products(product_key,sku,title_ru,cached_images,first_seen_at,updated_at)
                 VALUES ('ozon:123','123',?,?,'now','now')",
    )
    .bind(name)
    .bind(serde_json::to_string(images).unwrap())
    .execute(db.pool())
    .await
    .unwrap();
}

async fn title(db: &Database) -> Option<String> {
    sqlx::query_scalar("SELECT title_ru FROM products")
        .fetch_optional(db.pool())
        .await
        .unwrap()
}

async fn unbound(path: &Path) {
    let db = Database::open(path.join(DB)).await.unwrap();
    product(&db, "original", &[]).await;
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
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version>=4")
        .execute(db.pool())
        .await
        .unwrap();
    db.pool().close().await;
}

#[tokio::test]
async fn b_signs_in_first_a_keeps_database_images_and_all_connections() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let store = Arc::new(MemorySecretStore::new());
    let catalog = WorkspaceCatalog::new(root.to_owned(), store.clone());
    let a = owner("a");
    let b = owner("b");
    let db = seed(root, store.clone()).await;
    let pixels = b"cached contents";
    let filename = format!("{}.jpg", hex::encode(Sha256::digest(pixels)));
    fs::create_dir(root.join("images")).unwrap();
    let old = root.join("images").join(&filename);
    fs::write(&old, pixels).unwrap();
    fs::write(root.join("device_id"), "device-a").unwrap();
    product(
        &db,
        "A",
        &[old.display().to_string(), "../other/image.jpg".into()],
    )
    .await;
    db.pool().close().await;
    let creds = [
        (KEY_SEERFAR, r#"{"username":"before","password":"fixture"}"#),
        (
            KEY_DIANXIAOMI,
            r#"{"app_id":"dxm","app_secret":"s","access_token":"x","refresh_token":"y"}"#,
        ),
        (
            KEY_GOOGLE_DRIVE,
            r#"{"client_id":"drive","access_token":"x","refresh_token":"y"}"#,
        ),
    ];
    for (key, value) in creds {
        store.set_secret(key, value).unwrap();
    }
    Database::checkpoint_for_restore(&root.join(DB))
        .await
        .unwrap();
    let before = fs::read(root.join(DB)).unwrap();
    assert_eq!(catalog.plan(&b).await.unwrap(), WorkspacePlan::New);
    assert!(catalog.open(&b, None).await.is_err());
    let (ctx_b, db_b) = catalog.open(&b, Some(Binding::New)).await.unwrap();
    assert!(title(&db_b).await.is_none());
    for (key, value) in creds {
        assert!(ctx_b.secrets().get_secret(key).unwrap().is_none());
        assert_eq!(store.get_secret(key).unwrap().as_deref(), Some(value));
        ctx_b.secrets().set_secret(key, "b").unwrap();
    }
    for key in [KEY_LOGTO_REFRESH, KEY_MCP_TOKEN, "../other", ""] {
        assert!(ctx_b.secrets().get_secret(key).is_err());
    }
    product(&db_b, "B", &[]).await;
    db_b.pool().close().await;
    assert!(before == fs::read(root.join(DB)).unwrap());
    assert_eq!(catalog.plan(&a).await.unwrap(), WorkspacePlan::Upgrade);
    let (ctx_a, db_a) = catalog.open(&a, None).await.unwrap();
    assert_ne!(ctx_a.directory(), ctx_b.directory());
    assert_eq!(title(&db_a).await.as_deref(), Some("A"));
    assert!(ctx_a.directory().join("upgrade_backup").join(DB).is_file());
    assert_eq!(
        fs::read_to_string(ctx_a.directory().join("device_id")).unwrap(),
        "device-a"
    );
    let cached: String = sqlx::query_scalar("SELECT cached_images FROM products")
        .fetch_one(db_a.pool())
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&cached).unwrap(),
        std::slice::from_ref(&filename)
    );
    let cache = ImageCache::new(ctx_a.directory().join("images")).unwrap();
    assert_eq!(
        fs::read(cache.resolve_path(&filename).unwrap()).unwrap(),
        pixels
    );
    assert!(cache.resolve_path(old.to_str().unwrap()).is_none());
    assert!(cache
        .resolve_path(&format!("../images/{filename}"))
        .is_none());
    for (key, value) in creds {
        assert_eq!(
            ctx_a.secrets().get_secret(key).unwrap().as_deref(),
            Some(value)
        );
        assert!(store.get_secret(key).unwrap().is_none());
    }
    let svc = AppService::new(db_a, ctx_a.secrets(), None, session());
    assert!(svc
        .list_credential_statuses()
        .await
        .unwrap()
        .iter()
        .all(|c| c.configured));
    assert_eq!(
        svc.load_dianxiaomi_credential()
            .await
            .unwrap()
            .unwrap()
            .app_id,
        "dxm"
    );
    assert_eq!(
        svc.load_google_drive_credential()
            .await
            .unwrap()
            .unwrap()
            .client_id,
        "drive"
    );
    svc.delete_credential("seerfar").await.unwrap();
    svc.db().pool().close().await;
    let (_, db) = catalog.open(&b, None).await.unwrap();
    assert_eq!(title(&db).await.as_deref(), Some("B"));
    assert_eq!(
        ctx_b.secrets().get_secret(KEY_SEERFAR).unwrap().as_deref(),
        Some("b")
    );
    db.pool().close().await;
    let (again, db) = catalog.open(&a, None).await.unwrap();
    assert!(again.secrets().get_secret(KEY_SEERFAR).unwrap().is_none());
    assert_eq!(title(&db).await.as_deref(), Some("A"));
    db.pool().close().await;
}

#[tokio::test]
async fn skip_does_not_claim_then_explicit_import_can_only_replace_empty() {
    for edited in [false, true] {
        let tmp = tempdir().unwrap();
        let store = Arc::new(MemorySecretStore::new());
        let catalog = WorkspaceCatalog::new(tmp.path().to_owned(), store.clone());
        unbound(tmp.path()).await;
        store.set_secret(KEY_SEERFAR, "original").unwrap();
        let a = owner("a");
        assert_eq!(
            catalog.plan(&a).await.unwrap(),
            WorkspacePlan::ConfirmLegacy
        );
        assert!(catalog.open(&a, None).await.is_err());
        let (ctx, db) = catalog.open(&a, Some(Binding::New)).await.unwrap();
        assert!(ctx.secrets().get_secret(KEY_SEERFAR).unwrap().is_none());
        assert!(store.get_secret(KEY_WORKSPACE_OWNER).unwrap().is_none());
        if edited {
            product(&db, "new", &[]).await;
        }
        db.pool().close().await;
        assert_eq!(catalog.can_import(&a).await.unwrap(), !edited);
        let result = catalog.open(&a, Some(Binding::Legacy)).await;
        if edited {
            assert!(result.is_err());
            let (_, db) = catalog.open(&a, None).await.unwrap();
            assert_eq!(title(&db).await.as_deref(), Some("new"));
            db.pool().close().await;
            let (_, db) = catalog
                .open(&owner("b"), Some(Binding::Legacy))
                .await
                .unwrap();
            assert_eq!(title(&db).await.as_deref(), Some("original"));
            db.pool().close().await;
        } else {
            let (ctx, db) = result.unwrap();
            assert_eq!(title(&db).await.as_deref(), Some("original"));
            assert_eq!(
                ctx.secrets().get_secret(KEY_SEERFAR).unwrap().as_deref(),
                Some("original")
            );
            db.pool().close().await;
            assert_eq!(catalog.plan(&owner("b")).await.unwrap(), WorkspacePlan::New);
        }
    }
}

#[derive(Default)]
struct FailingVault {
    inner: MemorySecretStore,
    fail: AtomicBool,
    fail_cleanup: AtomicBool,
}
impl SecretStore for FailingVault {
    fn get_secret(&self, key: &str) -> CoreResult<Option<String>> {
        self.inner.get_secret(key)
    }
    fn set_secret(&self, key: &str, value: &str) -> CoreResult<()> {
        if key.starts_with("ws/")
            && key.ends_with(KEY_GOOGLE_DRIVE)
            && self.fail.swap(false, Ordering::SeqCst)
        {
            return Err(CoreError::AuthRequired);
        }
        self.inner.set_secret(key, value)
    }
    fn delete_secret(&self, key: &str) -> CoreResult<()> {
        if key == KEY_SEERFAR && self.fail_cleanup.swap(false, Ordering::SeqCst) {
            return Err(CoreError::AuthRequired);
        }
        self.inner.delete_secret(key)
    }
}

#[tokio::test]
async fn retry_before_publication_and_after_commit_never_replays_old_secrets() {
    let temp = tempdir().unwrap();
    let vault = Arc::new(FailingVault::default());
    let cat = WorkspaceCatalog::new(temp.path().to_owned(), vault.clone());
    unbound(temp.path()).await;
    vault.set_secret(KEY_SEERFAR, "previous").unwrap();
    let invalid = temp.path().join("device_id");
    fs::create_dir(&invalid).unwrap();
    assert!(cat.open(&owner("a"), Some(Binding::Legacy)).await.is_err());
    assert!(!cat.context(&owner("a")).database().exists());
    assert!(temp.path().join(DB).is_file());
    assert_eq!(cat.plan(&owner("b")).await.unwrap(), WorkspacePlan::New);
    fs::remove_dir(&invalid).unwrap();
    vault.fail_cleanup.store(true, Ordering::SeqCst);
    let (ctx, db) = cat.open(&owner("a"), None).await.unwrap();
    assert!(vault.get_secret(KEY_SEERFAR).unwrap().is_some());
    ctx.secrets().delete_secret(KEY_SEERFAR).unwrap();
    sqlx::query("UPDATE products SET title_ru='changed'")
        .execute(db.pool())
        .await
        .unwrap();
    db.pool().close().await;
    let (ctx, db) = cat.open(&owner("a"), None).await.unwrap();
    assert_eq!(title(&db).await.as_deref(), Some("changed"));
    assert!(ctx.secrets().get_secret(KEY_SEERFAR).unwrap().is_none());
    assert!(vault.get_secret(KEY_SEERFAR).unwrap().is_none());
    db.pool().close().await;
}

#[tokio::test]
async fn a_damaged_journal_cannot_claim_a_workspace_or_lock_an_independent_owner() {
    let temp = tempdir().unwrap();
    let vault = Arc::new(MemorySecretStore::new());
    let cat = WorkspaceCatalog::new(temp.path().to_owned(), vault.clone());
    unbound(temp.path()).await;
    let (_, db) = cat.open(&owner("b"), Some(Binding::New)).await.unwrap();
    product(&db, "independent", &[]).await;
    db.pool().close().await;
    let (_, db) = cat.open(&owner("a"), Some(Binding::Legacy)).await.unwrap();
    db.pool().close().await;
    fs::write(temp.path().join("migration/legacy.json"), "broken").unwrap();
    assert!(cat.open(&owner("a"), None).await.is_err());
    assert!(cat
        .open(&owner("other"), Some(Binding::Legacy))
        .await
        .is_err());
    let (_, db) = cat.open(&owner("b"), None).await.unwrap();
    assert_eq!(title(&db).await.as_deref(), Some("independent"));
    db.pool().close().await;
}

#[tokio::test]
async fn a_separately_authorized_assistant_prevents_replacing_a_skipped_workspace() {
    use ozon_sel_core::integrations::{Assistant, Connectors};
    let temp = tempdir().unwrap();
    let vault = Arc::new(MemorySecretStore::new());
    let cat = WorkspaceCatalog::new(temp.path().to_owned(), vault.clone());
    unbound(temp.path()).await;
    let (_, db) = cat.open(&owner("a"), Some(Binding::New)).await.unwrap();
    db.pool().close().await;
    let links = Connectors::load(&owner("a"), vault).unwrap();
    links.enable(Assistant::WorkBuddyCn).unwrap();
    assert!(!cat.can_import(&owner("a")).await.unwrap());
    assert!(cat.open(&owner("a"), Some(Binding::Legacy)).await.is_err());
}

#[tokio::test]
async fn interrupted_keychain_transfer_is_reserved_and_retried_without_replacing_data() {
    let tmp = tempdir().unwrap();
    let vault = Arc::new(FailingVault::default());
    unbound(tmp.path()).await;
    vault.set_secret(KEY_SEERFAR, "s").unwrap();
    vault.set_secret(KEY_GOOGLE_DRIVE, "g").unwrap();
    vault.fail.store(true, Ordering::SeqCst);
    let cat = WorkspaceCatalog::new(tmp.path().to_owned(), vault.clone());
    assert!(cat.open(&owner("a"), Some(Binding::Legacy)).await.is_err());
    assert!(tmp.path().join(DB).exists());
    assert_eq!(vault.get_secret(KEY_SEERFAR).unwrap().as_deref(), Some("s"));
    assert!(cat.open(&owner("b"), Some(Binding::Legacy)).await.is_err());
    let (ctx, b) = cat.open(&owner("b"), Some(Binding::New)).await.unwrap();
    assert!(ctx.secrets().get_secret(KEY_SEERFAR).unwrap().is_none());
    b.pool().close().await;
    let restart = WorkspaceCatalog::new(tmp.path().to_owned(), vault);
    let (ctx, db) = restart.open(&owner("a"), None).await.unwrap();
    assert_eq!(title(&db).await.as_deref(), Some("original"));
    assert_eq!(
        ctx.secrets()
            .get_secret(KEY_GOOGLE_DRIVE)
            .unwrap()
            .as_deref(),
        Some("g")
    );
    db.pool().close().await;
    Database::checkpoint_for_restore(&ctx.database())
        .await
        .unwrap();
    drop(db);
    ozon_sel_core::workspace::rename_closed(&ctx.database(), &tmp.path().join("missing.db"))
        .await
        .unwrap();
    assert!(restart.open(&owner("a"), Some(Binding::New)).await.is_err());
    assert!(!ctx.database().exists());
}

#[tokio::test]
async fn same_day_exports_and_image_names_cannot_cross_workspaces() {
    use ozon_sel_core::{
        html_export::write_run_html_report,
        models::{EconomicsConfig, RecRunDetailResponse},
    };
    let temp = tempdir().unwrap();
    let cat = WorkspaceCatalog::new(temp.path().to_owned(), Arc::new(MemorySecretStore::new()));
    let mut reports = Vec::new();
    let image_name = format!("{}.jpg", "a".repeat(64));
    for (user, other) in [
        ("private-alpha", "private-beta"),
        ("private-beta", "private-alpha"),
    ] {
        let (ctx, db) = cat.open(&owner(user), Some(Binding::New)).await.unwrap();
        let image = ImageCache::new(ctx.directory().join("images")).unwrap();
        assert!(image.resolve_path(&image_name).is_none());
        fs::write(image.cache_dir().join(&image_name), user).unwrap();
        assert_eq!(
            fs::read_to_string(image.resolve_path(&image_name).unwrap()).unwrap(),
            user
        );
        let mut detail = RecRunDetailResponse {
            run_id: "run".into(),
            run_date: "2026-12-01".into(),
            requested: 1,
            actual_count: 0,
            skill_version: "test".into(),
            status: "ok".into(),
            items: vec![],
            funnel: None,
            rejected_hot: vec![],
            notes: vec![user.to_owned()],
            insight: None,
        };
        let folder = ctx.directory().join("exports");
        let save = |d: &RecRunDetailResponse| {
            write_run_html_report(d, None, &[], &EconomicsConfig::default(), &folder)
        };
        let first = save(&detail).unwrap();
        let second = save(&detail).unwrap();
        assert_ne!(first.file_path, second.file_path);
        let html = fs::read_to_string(&first.file_path).unwrap();
        assert!(html.contains(user) && !html.contains(other));
        reports.push(first);
        detail.run_date = "../another".into();
        assert!(save(&detail).is_err());
        db.pool().close().await;
    }
    assert_eq!(reports[0].file_name, reports[1].file_name);
    assert_ne!(reports[0].dir_path, reports[1].dir_path);
    let a = cat.context(&owner("private-alpha"));
    let b = cat.context(&owner("private-beta"));
    let alias = format!("{}.jpg", "b".repeat(64));
    fs::hard_link(
        a.directory().join("images").join(&image_name),
        b.directory().join("images").join(&alias),
    )
    .unwrap();
    let b_cache = ImageCache::new(b.directory().join("images")).unwrap();
    assert!(b_cache.resolve_path(&alias).is_none());
    fs::hard_link(a.database(), b.directory().join("linked-db")).unwrap();
    assert!(cat.open(&owner("private-alpha"), None).await.is_err());
}
