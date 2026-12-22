use super::*;
use crate::runtime::background::{
    check_drive_lock, is_read_only, run_drive_snapshot_backup, workspace,
};
use chrono::{TimeDelta, Utc};
use ozon_sel_core::{
    credentials::{GoogleDriveCredential, MemorySecretStore},
    drive::GoogleDriveClient,
    service::{AppService, DriveStatus},
    session::Session,
};
use serde_json::json;
use tokio::sync::{mpsc, Notify};
use tokio::time::{timeout, Duration};
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, Request, ResponseTemplate,
};

#[path = "drive_tests.rs"]
mod drive_tests;

struct Drive {
    _dir: TempDir,
    remote: MockServer,
    store: Arc<dyn SecretStore>,
    runtime: Arc<AppRuntime>,
    restores: mpsc::Receiver<Staged>,
}

fn session() -> Session {
    Session::until(Utc::now() + TimeDelta::minutes(8))
}

fn owner(subject: &str) -> Owner {
    Owner::from_subject("https://example.invalid/oidc", subject).unwrap()
}

impl Drive {
    async fn setup() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let identity = owner("local");
        let db = identity
            .open(
                &dir.path().join("ozon_selection.db"),
                store.clone(),
                Some(Binding::New),
            )
            .await
            .unwrap();
        let service = AppService::new(db, store.clone(), None, session());
        service
            .save_google_drive_credential(GoogleDriveCredential {
                client_id: "fixture".into(),
                client_secret: None,
                access_token: "example".into(),
                refresh_token: String::new(),
                expires_at: Some((Utc::now() + TimeDelta::hours(1)).to_rfc3339()),
                account_email: None,
                account_id: None,
                refresh_token_expires_at: None,
                reauthorization_required: false,
            })
            .await
            .unwrap();
        service.set_drive_status(DriveStatus::checked(None, Utc::now(), None));
        let (tx, restores) = mpsc::channel(1);
        let links =
            ozon_sel_core::integrations::Connectors::load(&identity, store.clone()).unwrap();
        let mut runtime = workspace(
            service,
            dir.path().to_owned(),
            identity,
            Arc::new(links),
            false,
            tx,
        );
        let remote = MockServer::start().await;
        Arc::get_mut(&mut runtime).unwrap().drive = GoogleDriveClient::with_endpoints(
            &owner("local"),
            remote.uri(),
            remote.uri(),
            remote.uri(),
        );
        Self {
            _dir: dir,
            store,
            remote,
            runtime,
            restores,
        }
    }

    fn set_other_device(&self) {
        let now = Utc::now();
        self.runtime.service.set_drive_status(DriveStatus::checked(
            Some(ozon_sel_core::models::DeviceLockInfo {
                device_id: "remote".into(),
                hostname: "other".into(),
                heartbeat_at: now.to_rfc3339(),
                is_other_device: true,
            }),
            now,
            None,
        ));
    }

    async fn reopen(&self) -> Arc<AppRuntime> {
        let old = &self.runtime;
        old.service.session().drain().await;
        old.service.db().close().await;
        let db = old
            .owner
            .open(old.service.db().path().unwrap(), self.store.clone(), None)
            .await
            .unwrap();
        let mut runtime = workspace(
            AppService::new(db, self.store.clone(), None, session()),
            old.data_dir.clone(),
            old.owner.clone(),
            old.connectors.clone(),
            false,
            old.restore.clone(),
        );
        Arc::get_mut(&mut runtime).unwrap().drive = old.drive.clone();
        runtime
    }

    async fn mount_snapshot(&self, subject: &str) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Arc::new(MemorySecretStore::new());
        let db = owner(subject)
            .open(
                &dir.path().join("remote.db"),
                vault.clone(),
                Some(Binding::New),
            )
            .await
            .unwrap();
        let service = AppService::new(db, vault, None, session());
        let mut settings = service.get_settings().await.unwrap();
        settings.rec_count = 47;
        service.update_settings(settings).await.unwrap();
        let snapshot = dir.path().join("snap.zst");
        service
            .db()
            .create_compressed_snapshot(&snapshot)
            .await
            .unwrap();
        service.db().close().await;
        let env = if cfg!(debug_assertions) {
            "dev"
        } else {
            "prod"
        };
        let digest = owner("local").digest().to_owned();
        // Simulate a forged label: the file's own database must still match.
        let file = json!({
            "id":"latest", "name":format!("ost_v2_{env}_{digest}_snapshot_daily_20261214_000001.db.zst"),
            "createdTime":"2026-12-14T00:00:01Z", "trashed":false, "spaces":["appDataFolder"],
            "appProperties":{"ostEnv":env,"ostOwner":digest,"ostType":"snapshot","ostKind":"daily"}
        });
        let metadata = file.clone();
        Mock::given(method("GET"))
            .and(path("/files"))
            .respond_with(move |r: &Request| {
                let results = if r
                    .url
                    .query_pairs()
                    .any(|(k, v)| k == "q" && v.contains("device_lock.json"))
                {
                    json!({"files":[]})
                } else {
                    json!({"files":[file]})
                };
                ResponseTemplate::new(200).set_body_json(results)
            })
            .mount(&self.remote)
            .await;
        let bytes = std::fs::read(snapshot).unwrap();
        Mock::given(method("GET"))
            .and(path("/files/latest"))
            .respond_with(move |r: &Request| {
                if r.url.query_pairs().any(|(k, v)| k == "alt" && v == "media") {
                    ResponseTemplate::new(200).set_body_bytes(bytes.clone())
                } else {
                    ResponseTemplate::new(200).set_body_json(&metadata)
                }
            })
            .mount(&self.remote)
            .await;
    }
}

#[tokio::test]
async fn a_foreign_snapshot_can_neither_restore_nor_take_over() {
    let mut fixture = Drive::setup().await;
    fixture.mount_snapshot("other").await;
    let rt = &fixture.runtime;
    assert!(restore_drive_snapshot(rt, "latest").await.is_err());
    fixture.set_other_device();
    assert!(takeover_device_lock(rt).await.is_err());
    assert!(fixture.restores.try_recv().is_err());
    assert!(!rt.service.db().pool().is_closed());
    assert_ne!(rt.service.get_settings().await.unwrap().rec_count, 47);
    assert!(fixture
        .remote
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| r.method.as_str() == "GET"));
    rt.service.db().close().await;
}

#[tokio::test]
async fn same_owner_restore_is_staged_and_keeps_a_local_backup() {
    for takeover in [true, false] {
        let mut fixture = Drive::setup().await;
        fixture.mount_snapshot("local").await;
        let rt = &fixture.runtime;
        if takeover {
            fixture.set_other_device();
            takeover_device_lock(rt).await.unwrap();
        } else {
            restore_drive_snapshot(rt, "latest").await.unwrap();
        }
        let staged = fixture.restores.try_recv().unwrap();
        assert_eq!(staged.takeover_from.as_deref(), takeover.then_some("remote"));
        assert_ne!(rt.service.get_settings().await.unwrap().rec_count, 47);
        assert!(fixture
            .remote
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.method.as_str() == "GET"));
        rt.service.pause_workspace().await.unwrap();
        rt.service.db().close().await;
        let target = rt.service.db().path().unwrap();
        staged
            .install(target, &rt.owner, fixture.store.clone())
            .await
            .unwrap();
        assert!(std::fs::read_dir(&rt.data_dir).unwrap().flatten().any(|f| f
            .file_name()
            .to_string_lossy()
            .ends_with(".before-restore.bak")));
        let db = rt
            .owner
            .open(target, fixture.store.clone(), None)
            .await
            .unwrap();
        let reopened = AppService::new(db, fixture.store.clone(), None, session());
        assert_eq!(reopened.get_settings().await.unwrap().rec_count, 47);
        reopened.db().close().await;
    }
}

#[tokio::test]
async fn failure_to_check_drive_never_overwrites_a_lock_or_backs_up() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    Mock::given(method("GET"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(503))
        .expect(3)
        .mount(&fixture.remote)
        .await;
    check_drive_lock(rt, None).await;
    assert!(rt.service.drive_unverified() && is_read_only(&rt.service));
    assert!(run_drive_snapshot_backup(rt, "manual").await.is_err());
    let requests = fixture.remote.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests
        .iter()
        .all(|request| request.method.as_str() == "GET"));
    rt.service.db().close().await;
}

#[tokio::test]
async fn sign_out_during_a_download_never_applies_the_snapshot() {
    let mut fixture = Drive::setup().await;
    let started = Arc::new(Notify::new());
    let signal = started.clone();
    Mock::given(method("GET"))
        .and(path("/files/slow"))
        .respond_with(move |_: &Request| {
            signal.notify_one();
            ResponseTemplate::new(200).set_delay(Duration::from_secs(5))
        })
        .expect(1)
        .mount(&fixture.remote)
        .await;
    let rt = fixture.runtime.clone();
    let job = tokio::spawn(async move {
        rt.service
            .session()
            .run(restore_drive_snapshot(&rt, "slow"))
            .await
    });
    timeout(Duration::from_secs(3), started.notified())
        .await
        .unwrap();
    fixture.runtime.service.pause_workspace().await.unwrap();
    assert!(matches!(job.await.unwrap(), Err(CoreError::AuthRequired)));
    assert!(fixture.restores.try_recv().is_err());
    fixture.runtime.service.db().close().await;
}
