use super::*;
use crate::runtime::{background::list_drive_snapshots, drive::disconnect, oauth::finish};
use ozon_sel_core::{
    credentials::KEY_GOOGLE_DRIVE,
    drive::DriveIssue,
    service::{DriveAuthorization, DriveLock},
};
use tokio::sync::oneshot;

#[path = "drive_test_cloud.rs"]
mod cloud;
use cloud::{grant, mount, refresh, renewal, stored};

#[tokio::test]
async fn rejected_refresh_is_quarantined_across_heartbeat_backup_and_restart() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let old = grant(rt, true).await;
    refresh(
        &fixture,
        ResponseTemplate::new(400).set_body_json(json!({
            "error":"invalid_grant","error_description":"Token has been expired or revoked."
        })),
        1,
    )
    .await;
    let (status, list) = tokio::join!(check_drive_lock(rt, None), list_drive_snapshots(rt));
    assert!(list.is_err());
    assert_eq!(status.authorization, DriveAuthorization::Reauthorize);
    assert_eq!(status.issue(), Some(DriveIssue::GrantExpired));
    assert!(status.read_only() && status.remote().is_none() && !status.can_backup());
    assert_eq!(check_drive_lock(rt, None).await, status);
    assert!(takeover_device_lock(rt).await.is_err());
    assert!(run_drive_snapshot_backup(rt, "manual").await.is_err());
    assert!(disconnect(rt).await.is_err());
    let settings = rt.service.get_settings().await.unwrap();
    assert!(matches!(
        rt.service.update_settings(settings).await,
        Err(CoreError::ReadOnly(_))
    ));
    let saved = stored(rt).await;
    assert!(saved.reauthorization_required && saved.refresh_token == old.refresh_token);
    let reopened = fixture.reopen().await;
    assert!(reopened.service.ensure_writable().is_err());
    assert!(check_drive_lock(&reopened, None)
        .await
        .needs_authorization());
    assert!(run_drive_snapshot_backup(&reopened, "daily").await.is_err());
    assert_eq!(fixture.remote.received_requests().await.unwrap().len(), 1);
    reopened.service.db().close().await;
}

#[tokio::test]
async fn temporary_refresh_failure_recovers_with_the_same_grant() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    grant(rt, true).await;
    refresh(
        &fixture,
        ResponseTemplate::new(503).set_body_json(json!({})),
        3,
    )
    .await;
    let status = check_drive_lock(rt, None).await;
    assert_eq!(status.issue(), Some(DriveIssue::Server));
    assert!(status.read_only() && !status.needs_authorization());
    assert!(!stored(rt).await.reauthorization_required);
    fixture.remote.verify().await;
    fixture.remote.reset().await;
    mount(&fixture).await;
    refresh(&fixture, renewal(), 1).await;
    let ok = check_drive_lock(rt, None).await;
    assert!(ok.can_backup() && ok.warning().is_none());
    assert!(rt.service.ensure_writable().is_ok());
    assert!(stored(rt).await.access_token == "renewed");
    rt.service.db().close().await;
}

#[tokio::test]
async fn heartbeats_and_backup_share_one_refresh_and_one_lock() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    grant(rt, true).await;
    mount(&fixture).await;
    refresh(&fixture, renewal().set_delay(Duration::from_millis(120)), 1).await;
    let (a, b, snapshot, list) = tokio::join!(
        check_drive_lock(rt, None),
        check_drive_lock(rt, None),
        run_drive_snapshot_backup(rt, "manual"),
        list_drive_snapshots(rt)
    );
    assert!(a.can_backup() && b.can_backup());
    assert!(list.is_ok());
    assert!(check_drive_lock(rt, None).await.can_backup());
    let id = snapshot.unwrap();
    assert_eq!(list_drive_snapshots(rt).await.unwrap()[0].file_id, id);
    let calls = fixture.remote.received_requests().await.unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|req| req.url.path() == "/files" && req.method.as_str() == "POST")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|req| req.method.as_str() == "PATCH")
            .count(),
        1
    );
    rt.service.db().close().await;
}

#[tokio::test]
async fn an_unauthorized_request_is_retried_once_and_only_once() {
    for recovered in [true, false] {
        let fixture = Drive::setup().await;
        let rt = &fixture.runtime;
        grant(rt, false).await;
        refresh(&fixture, renewal(), 1).await;
        let reject = Mock::given(method("GET"))
            .and(path("/files"))
            .respond_with(ResponseTemplate::new(401));
        if recovered {
            reject
                .up_to_n_times(1)
                .expect(1)
                .mount(&fixture.remote)
                .await;
            mount(&fixture).await;
        } else {
            reject.expect(2).mount(&fixture.remote).await;
        }
        let status = check_drive_lock(rt, None).await;
        assert_eq!(status.can_backup(), recovered);
        assert_eq!(status.needs_authorization(), !recovered);
        if !recovered {
            assert_eq!(status.issue(), Some(DriveIssue::Unauthorized));
            assert_eq!(check_drive_lock(rt, None).await, status);
            assert_eq!(fixture.remote.received_requests().await.unwrap().len(), 3);
            assert!(!stored(rt).await.reauthorization_required);
        }
        rt.service.db().close().await;
    }
}

#[tokio::test]
async fn reauthorization_waits_for_a_verified_lock_before_updating_metadata() {
    let mut fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let mut old = grant(rt, true).await;
    old.account_id = None;
    old.account_email = Some("Owner@example.invalid".into());
    rt.service.store_drive_grant(&old).await.unwrap();
    refresh(
        &fixture,
        ResponseTemplate::new(400).set_body_json(json!({"error":"invalid_grant"})),
        1,
    )
    .await;
    assert!(check_drive_lock(rt, None).await.needs_authorization());
    let old = stored(rt).await;
    assert!(old.reauthorization_required);
    fixture.remote.verify().await;
    fixture.remote.reset().await;
    refresh(&fixture,ResponseTemplate::new(200).set_body_json(json!({
        "access_token":"restored", "refresh_token":"restored-offline", "expires_in":3600,
        "scope":"email https://www.googleapis.com/auth/drive.appdata", "refresh_token_expires_in":172800
    })),1).await;
    Mock::given(method("GET"))
        .and(path("/userinfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id":"test-owner","email":"owner@example.invalid","verified_email":true
        })))
        .expect(1)
        .mount(&fixture.remote)
        .await;
    let new = rt
        .drive
        .exchange_code("fixture", None, "test-code", "http://127.0.0.1", "fixture")
        .await
        .unwrap();
    let metadata = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT refresh_token_expires_at FROM credentials_meta WHERE system='google_drive'",
        )
        .fetch_one(rt.service.db().pool())
        .await
        .unwrap()
    };
    Mock::given(method("GET"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "90"))
        .expect(1)
        .mount(&fixture.remote)
        .await;
    let status = finish(rt, Some(&old), new.clone(), oneshot::channel().0)
        .await
        .unwrap();
    assert_eq!(status.issue(), Some(DriveIssue::RateLimited));
    assert!(status.read_only() && !status.can_backup() && !status.needs_authorization());
    assert!(stored(rt).await.refresh_token == new.refresh_token);
    assert!(!stored(rt).await.reauthorization_required);
    assert!(metadata().await.is_none());
    assert!(run_drive_snapshot_backup(rt, "manual").await.is_err());
    fixture.remote.verify().await;
    fixture.remote.reset().await;
    mount(&fixture).await;
    let status = check_drive_lock(rt, None).await;
    assert!(status.can_backup());
    assert!(status.warning().unwrap().contains("到期"));
    assert_eq!(metadata().await, new.refresh_token_expires_at);
    let mut config = rt.service.get_settings().await.unwrap();
    config.rec_count = 42;
    rt.service.update_settings(config).await.unwrap();
    let mut events = rt.service.subscribe();
    let id = run_drive_snapshot_backup(rt, "manual").await.unwrap();
    assert!(matches!(
        events.try_recv(),
        Ok(ozon_sel_core::service::AppEvent::DriveSnapshotUploaded)
    ));
    let list = list_drive_snapshots(rt).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].file_id, id);
    assert_eq!(list[0].kind, "manual");
    let mut changed = rt.service.get_settings().await.unwrap();
    changed.rec_count = 37;
    rt.service.update_settings(changed).await.unwrap();
    restore_drive_snapshot(rt, &id).await.unwrap();
    let staged = fixture.restores.try_recv().unwrap();
    assert_eq!(rt.service.get_settings().await.unwrap().rec_count, 37);
    rt.service.pause_workspace().await.unwrap();
    rt.service.db().close().await;
    staged
        .install(
            rt.service.db().path().unwrap(),
            &rt.owner,
            fixture.store.clone(),
        )
        .await
        .unwrap();
    let reopened = fixture.reopen().await;
    assert_eq!(reopened.service.get_settings().await.unwrap().rec_count, 42);
    assert!(check_drive_lock(&reopened, None).await.can_backup());
    assert!(list_drive_snapshots(&reopened).await.is_ok());
    reopened.service.db().close().await;
}

#[tokio::test]
async fn reauthorized_account_does_not_take_over_a_remote_lock() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let old = grant(rt, false).await;
    mount(&fixture).await;
    rt.drive
        .acquire_device_lock("fixture", "remote", "other", None)
        .await
        .unwrap();
    rt.service
        .set_drive_status(DriveStatus::default().failed(DriveIssue::GrantExpired));
    let status = finish(rt, Some(&old), old.clone(), oneshot::channel().0)
        .await
        .unwrap();
    assert_eq!(status.remote().unwrap().device_id, "remote");
    assert!(!status.can_backup() && status.read_only());
    assert!(run_drive_snapshot_backup(rt, "daily").await.is_err());
    assert!(list_drive_snapshots(rt).await.unwrap().is_empty());
    assert!(!fixture
        .remote
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|req| req.method.as_str() == "PATCH"));
    takeover_device_lock(rt).await.unwrap();
    assert!(rt.service.drive_status().can_backup());
    rt.service.db().close().await;
}

#[tokio::test]
async fn repair_preserves_previous_binding_on_mismatch_cancel_or_missing_refresh() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let old = grant(rt, true).await;
    rt.service
        .set_drive_status(DriveStatus::default().failed(DriveIssue::GrantExpired));
    let mut new = old.clone();
    new.refresh_token = "different".into();
    new.account_id = Some("wrong".into());
    assert!(finish(rt, Some(&old), new.clone(), oneshot::channel().0)
        .await
        .is_err());
    new.account_id = old.account_id.clone();
    let mut missing = new.clone();
    missing.refresh_token.clear();
    assert!(finish(rt, Some(&old), missing, oneshot::channel().0)
        .await
        .is_err());
    let mut legacy = old.clone();
    legacy.account_id = None;
    legacy.account_email = Some("different@example.invalid".into());
    assert!(finish(rt, Some(&legacy), new.clone(), oneshot::channel().0)
        .await
        .is_err());
    legacy.account_email = None;
    let (send, receive) = oneshot::channel();
    let (result, ()) = tokio::join!(finish(rt, Some(&legacy), new, send), async {
        let prompt = receive.await.unwrap();
        assert!(!prompt.account.contains('@'));
        prompt.answer.send(false).await.unwrap();
    });
    assert!(result.is_err());
    assert!(stored(rt).await.refresh_token == old.refresh_token);
    assert!(rt.service.drive_status().needs_authorization());
    assert!(fixture.remote.received_requests().await.unwrap().is_empty());
    rt.service.db().close().await;
}

#[tokio::test]
async fn a_slow_rejected_refresh_cannot_overwrite_a_later_repair() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let before = grant(rt, true).await;
    let started = Arc::new(Notify::new());
    let signal = started.clone();
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(move |_: &Request| {
            signal.notify_one();
            ResponseTemplate::new(400)
                .set_body_json(json!({"error":"invalid_grant"}))
                .set_delay(Duration::from_millis(150))
        })
        .expect(1)
        .mount(&fixture.remote)
        .await;
    mount(&fixture).await;
    let mut after = before.clone();
    after.expires_at = Some((Utc::now() + TimeDelta::hours(1)).to_rfc3339());
    after.access_token = "new-access".into();
    after.refresh_token = "new-refresh".into();
    let (old, new) = tokio::join!(check_drive_lock(rt, None), async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        finish(rt, Some(&before), after.clone(), oneshot::channel().0)
            .await
            .unwrap()
    });
    assert!(old.needs_authorization());
    assert!(new.can_backup());
    let active = stored(rt).await;
    assert!(!active.reauthorization_required && active.refresh_token == after.refresh_token);
    assert!(rt.service.drive_status().can_backup());
    rt.service.db().close().await;
}

#[tokio::test]
async fn unknown_legacy_account_must_be_confirmed_in_the_initiating_session() {
    for cancel_session in [true, false] {
        let fixture = Drive::setup().await;
        let rt = &fixture.runtime;
        let legacy = stored(rt).await;
        let mut selected = legacy.clone();
        selected.account_email = Some("account@example.invalid".into());
        selected.account_id = Some("confirmed".into());
        selected.refresh_token = "replacement".into();
        mount(&fixture).await;
        let (tx, rx) = oneshot::channel();
        let (result, ()) = tokio::join!(finish(rt, Some(&legacy), selected, tx), async {
            let prompt = rx.await.unwrap();
            if cancel_session {
                rt.service.session().revoke();
            }
            prompt.answer.send(true).await.unwrap();
        });
        let active: GoogleDriveCredential =
            serde_json::from_str(&fixture.store.get_secret(KEY_GOOGLE_DRIVE).unwrap().unwrap())
                .unwrap();
        if cancel_session {
            assert!(result.is_err());
            assert!(active.refresh_token == legacy.refresh_token);
            assert!(fixture.remote.received_requests().await.unwrap().is_empty());
        } else {
            assert!(result.unwrap().can_backup());
            assert!(active.refresh_token == "replacement");
        }
        rt.service.db().close().await;
    }
}

#[tokio::test]
async fn an_eight_day_old_access_token_refreshes_after_restart_and_backs_up() {
    let fixture = Drive::setup().await;
    let original = grant(&fixture.runtime, true).await;
    mount(&fixture).await;
    refresh(&fixture, renewal(), 1).await;
    let rt = fixture.reopen().await;
    assert!(check_drive_lock(&rt, None).await.can_backup());
    assert!(check_drive_lock(&rt, None).await.can_backup());
    let saved = stored(&rt).await;
    assert!(
        saved.refresh_token == original.refresh_token && saved.refresh_token_expires_at.is_none()
    );
    let id = run_drive_snapshot_backup(&rt, "daily").await.unwrap();
    let snapshots = list_drive_snapshots(&rt).await.unwrap();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].file_id, id);
    assert_eq!(snapshots[0].kind, "daily");
    rt.service.db().close().await;
}

#[tokio::test]
async fn expired_or_missing_refresh_and_unreadable_keyring_fail_closed() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let mut cred = stored(rt).await;
    cred.expires_at = Some((Utc::now() - TimeDelta::hours(1)).to_rfc3339());
    rt.service.store_drive_grant(&cred).await.unwrap();
    assert_eq!(
        check_drive_lock(rt, None).await.issue(),
        Some(DriveIssue::MissingRefresh)
    );
    cred.refresh_token = "limited".into();
    cred.refresh_token_expires_at = Some((Utc::now() - TimeDelta::seconds(1)).to_rfc3339());
    rt.service.store_drive_grant(&cred).await.unwrap();
    rt.service.set_drive_status(DriveStatus::default());
    assert_eq!(
        check_drive_lock(rt, None).await.issue(),
        Some(DriveIssue::GrantExpired)
    );
    fixture
        .store
        .set_secret(KEY_GOOGLE_DRIVE, "unreadable")
        .unwrap();
    rt.service.set_drive_status(DriveStatus {
        authorization: DriveAuthorization::Stored,
        lock: DriveLock::Checking,
        ..Default::default()
    });
    assert_eq!(
        check_drive_lock(rt, None).await.issue(),
        Some(DriveIssue::Keyring)
    );
    fixture.store.delete_secret(KEY_GOOGLE_DRIVE).unwrap();
    assert_eq!(
        check_drive_lock(rt, None).await.issue(),
        Some(DriveIssue::Keyring)
    );
    assert!(rt.service.ensure_writable().is_err());
    assert!(fixture.remote.received_requests().await.unwrap().is_empty());
    rt.service.db().close().await;
}

#[tokio::test]
async fn a_timed_out_renewal_never_reaches_files_or_quarantines_the_grant() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    let original = grant(rt, true).await;
    refresh(&fixture, renewal().set_delay(Duration::from_secs(20)), 1).await;
    let (status, second) = tokio::join!(check_drive_lock(rt, None), check_drive_lock(rt, None));
    assert_eq!(status, second);
    assert_eq!(status.issue(), Some(DriveIssue::Timeout));
    assert!(status.read_only() && !status.needs_authorization());
    let saved = stored(rt).await;
    assert!(!saved.reauthorization_required && saved.refresh_token == original.refresh_token);
    assert_eq!(fixture.remote.received_requests().await.unwrap().len(), 1);
    rt.service.db().close().await;
}

#[tokio::test]
async fn unanswered_lock_create_reads_back_before_reporting_timeout() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    Mock::given(method("GET"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files":[]})))
        .expect(3)
        .mount(&fixture.remote)
        .await;
    Mock::given(method("POST"))
        .and(path("/files"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(10)))
        .expect(1)
        .mount(&fixture.remote)
        .await;
    let status = check_drive_lock(rt, None).await;
    assert_eq!(status.issue(), Some(DriveIssue::Timeout));
    assert!(!status.needs_authorization() && status.read_only());
    let calls = fixture.remote.received_requests().await.unwrap();
    assert_eq!(
        calls
            .iter()
            .map(|req| req.method.as_str())
            .collect::<Vec<_>>(),
        ["GET", "GET", "POST", "GET"]
    );
    rt.service.db().close().await;
}

#[tokio::test]
async fn archive_401_only_replays_the_rejected_file() {
    let fixture = Drive::setup().await;
    let rt = &fixture.runtime;
    grant(rt, false).await;
    refresh(&fixture, renewal(), 1).await;
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    Mock::given(method("POST"))
        .and(path("/files"))
        .respond_with(move |r: &Request| {
            let index = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let expected = if index == 0 { "markdown" } else { "json" };
            let body = String::from_utf8_lossy(&r.body);
            assert!(body.contains(&format!("\"ostKind\":\"{expected}\"")));
            if index == 1 {
                return ResponseTemplate::new(401);
            }
            if index == 2 {
                assert!(r.headers["authorization"] == "Bearer renewed");
            }
            ResponseTemplate::new(200).set_body_json(json!({"id":expected}))
        })
        .expect(3)
        .mount(&fixture.remote)
        .await;
    let token = access(rt, true).await.unwrap();
    let (first, second) = rt
        .drive
        .upload_report_archive(&token, "test", 1, "text", "{}")
        .await
        .unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("markdown", "json"));
    rt.service.db().close().await;
}

#[tokio::test]
async fn unlinked_workspace_stays_writable_and_never_uploads() {
    let fixture = Drive::setup().await;
    disconnect(&fixture.runtime).await.unwrap();
    let rt = fixture.reopen().await;
    assert!(rt.service.drive_status().read_only());
    assert_eq!(check_drive_lock(&rt, None).await, DriveStatus::default());
    assert!(rt.service.ensure_writable().is_ok());
    assert!(run_drive_snapshot_backup(&rt, "manual").await.is_err());
    assert!(fixture.remote.received_requests().await.unwrap().is_empty());
    rt.service.db().close().await;
}
