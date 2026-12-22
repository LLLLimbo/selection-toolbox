use chrono::Utc;
use ozon_sel_core::{drive::GoogleDriveClient, workspace::Owner};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use wiremock::{matchers::any, Mock, MockServer, Request, ResponseTemplate};

const ENV: &str = if cfg!(debug_assertions) {
    "dev"
} else {
    "prod"
};
fn owner(subject: &str) -> Owner {
    Owner::from_subject("https://example.invalid/oidc", subject).unwrap()
}

fn drive(remote: &MockServer, subject: &str) -> GoogleDriveClient {
    GoogleDriveClient::with_endpoints(&owner(subject), remote.uri(), remote.uri(), remote.uri())
}

fn meta(id: &str, name: &str) -> Value {
    json!({"id": id, "name": name, "createdTime": "2026-10-01T00:00:00Z",
        "trashed":false,"spaces":["appDataFolder"], "version":"8"})
}

fn snap(subject: &str, kind: &str, day: u8) -> Value {
    let digest = owner(subject).digest().to_owned();
    let id = format!("{subject}-{kind}-{day:02}");
    let name = format!("ost_v2_{ENV}_{digest}_snapshot_{kind}_202610{day:02}_121212.db.zst");
    let mut file = meta(&id, &name);
    file["createdTime"] = json!(format!("2026-10-{day:02}T12:12:12Z"));
    file["appProperties"] =
        json!({"ostEnv":ENV,"ostOwner":digest,"ostType":"snapshot","ostKind":kind});
    file
}

#[derive(Default)]
struct Cloud {
    files: BTreeMap<String, (Value, Vec<u8>)>,
    sequence: usize,
    changed: Option<String>,
    ignore_conditions: bool,
    lose_lock_response: bool,
    reject_update: bool,
}

impl Cloud {
    fn insert(&mut self, file: Value, bytes: Vec<u8>) {
        self.files
            .insert(file["id"].as_str().unwrap().into(), (file, bytes));
    }

    fn handle(&mut self, r: &Request) -> ResponseTemplate {
        let path = r.url.path();
        let q = |name: &str| {
            r.url
                .query_pairs()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        let ok = || ResponseTemplate::new(200);
        if path == "/files" && r.method.as_str() == "POST" {
            let split = b"\r\n\r\n";
            let start = r.body.windows(4).position(|w| w == split).unwrap() + 4;
            let end = start + r.body[start..].iter().position(|b| *b == 13).unwrap();
            let header: Value = serde_json::from_slice(&r.body[start..end]).unwrap();
            assert_eq!(header["parents"], json!(["appDataFolder"]));
            let body_at = end + r.body[end..].windows(4).position(|w| w == split).unwrap() + 4;
            let body_end = body_at
                + r.body[body_at..]
                    .windows(4)
                    .position(|w| w == b"\r\n--")
                    .unwrap();
            self.sequence += 1;
            let id = format!("new-{}", self.sequence);
            let mut file = meta(&id, header["name"].as_str().unwrap());
            file["createdTime"] = json!("2026-12-10T00:00:00Z");
            file["appProperties"] = header["appProperties"].clone();
            self.insert(file, r.body[body_at..body_end].to_vec());
            if self.lose_lock_response && header["appProperties"]["ostType"] == "lock" {
                return ResponseTemplate::new(503);
            }
            return ok().set_body_json(json!({"id":id}));
        }
        if path == "/files" {
            let query = q("q");
            assert_eq!(q("spaces"), "appDataFolder");
            assert!(q("fields").contains("nextPageToken"));
            let mut files: Vec<_> = self
                .files
                .values()
                .map(|(f, _)| f)
                .filter(|file| {
                    if query.contains("name = '") {
                        return query
                            .contains(&format!("name = '{}'", file["name"].as_str().unwrap()));
                    }
                    // Deliberately return other workspaces and old files to test
                    // client-side filtering, independently of the query.
                    true
                })
                .collect();
            if files.len() > 10 {
                if q("pageToken").is_empty() {
                    return ok()
                        .set_body_json(json!({"files":&files[..10], "nextPageToken":"more"}));
                }
                assert_eq!(q("pageToken"), "more");
                files.drain(0..10);
            }
            return ok().set_body_json(json!({"files":files}));
        }
        let id = path.strip_prefix("/files/").unwrap();
        if r.method.as_str() == "DELETE" {
            self.files.remove(id);
            return ResponseTemplate::new(204);
        }
        let Some((file, bytes)) = self.files.get_mut(id) else {
            return ResponseTemplate::new(404);
        };
        if !self.ignore_conditions && r.headers.get("if-match").is_some_and(|v| v != "\"v8\"") {
            return ResponseTemplate::new(412);
        }
        if r.method.as_str() == "PATCH" {
            if q("uploadType") == "media" {
                assert_eq!(r.headers["if-match"], "\"v8\"");
                if self.reject_update {
                    return ResponseTemplate::new(412);
                }
                bytes.clone_from(&r.body);
                if self.lose_lock_response {
                    return ResponseTemplate::new(503);
                }
            } else {
                assert_eq!(r.headers["if-match"], "\"v8\"");
                file["appProperties"] = r.body_json::<Value>().unwrap()["appProperties"].clone();
                file["version"] = json!("9");
            }
            return ok().set_body_json(json!({"id":id}));
        }
        if q("alt") == "media" {
            return ok().set_body_bytes(bytes.clone());
        }
        let response = if self.changed.as_deref() == Some(id) {
            let mut changed = file.clone();
            changed["appProperties"]["ostOwner"] = json!(owner("B").digest());
            changed
        } else {
            file.clone()
        };
        ok().insert_header("etag", "\"v8\"").set_body_json(response)
    }
}

async fn setup(initial: Cloud) -> (MockServer, Arc<Mutex<Cloud>>) {
    let server = MockServer::start().await;
    let state = Arc::new(Mutex::new(initial));
    let handle = state.clone();
    Mock::given(any())
        .respond_with(move |r: &Request| handle.lock().unwrap().handle(r))
        .mount(&server)
        .await;
    (server, state)
}

#[tokio::test]
async fn shared_drive_retention_paginates_and_rechecks_before_deletion() {
    let mut cloud = Cloud::default();
    for subject in ["A", "B"] {
        for (kind, n) in [("daily", 16), ("weekly", 9), ("manual", 2)] {
            for day in 1..=n {
                cloud.insert(snap(subject, kind, day), vec![]);
            }
        }
    }
    let mut dev = snap("A", "daily", 30);
    dev["appProperties"]["ostEnv"] = json!("another");
    cloud.insert(dev, vec![]);
    cloud.insert(
        meta("legacy", "ozon_snapshot_daily_20251001_125501.db.zst"),
        vec![],
    );
    cloud.changed = Some("A-daily-01".into());
    let (server, state) = setup(cloud).await;
    let a = drive(&server, "A");
    let b = drive(&server, "B");
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("data");
    assert!(a
        .download_snapshot("token", "B-daily-01", &target)
        .await
        .is_err());
    assert!(a
        .download_snapshot("token", "../../files/B-daily-01", &target)
        .await
        .is_err());
    assert!(a
        .download_snapshot("token", "legacy", &target)
        .await
        .is_err());
    assert!(!target.exists());
    let listed = a.list_snapshots("token").await.unwrap();
    assert_eq!(listed.len(), 27);
    assert_eq!(listed[0].file_id, "A-daily-16");
    std::fs::write(&target, "fixture").unwrap();
    a.upload_snapshot("token", &target, "manual").await.unwrap();
    assert_eq!(b.list_snapshots("token").await.unwrap().len(), 27);
    for client in [&a, &b] {
        client
            .upload_report_archive("token", "ozon:123", 2, "md", "{}")
            .await
            .unwrap();
    }
    let requests = server.received_requests().await.unwrap();
    assert!(requests
        .iter()
        .all(|r| !r.url.query().unwrap_or_default().contains("alt=media")));
    assert!(requests
        .iter()
        .filter(|r| r.url.path() == "/files" && r.method.as_str() == "GET")
        .all(|r| r.url.query_pairs().any(|(k, v)| k == "q"
            && v.contains("ostOwner")
            && v.contains("ostEnv")
            && v.contains("snapshot"))));
    let guard = state.lock().unwrap();
    let files = &guard.files;
    assert!(!files.contains_key("A-daily-02"));
    assert!(!files.contains_key("A-weekly-01"));
    for key in [
        "A-daily-01",
        "B-daily-01",
        "B-weekly-01",
        "legacy",
        "A-manual-01",
        "A-daily-30",
    ] {
        assert!(files.contains_key(key));
    }
    let reports: Vec<_> = files
        .values()
        .map(|(file, _)| file)
        .filter(|f| f["appProperties"]["ostType"] == "report")
        .collect();
    assert_eq!(reports.len(), 4);
    for user in ["A", "B"] {
        assert_eq!(
            reports
                .iter()
                .filter(|f| f["appProperties"]["ostOwner"] == owner(user).digest())
                .count(),
            2
        );
    }
    for (file, _) in files
        .values()
        .filter(|(file, _)| file["id"].as_str().unwrap().starts_with("new-"))
    {
        let name = file["name"].as_str().unwrap();
        assert!(!name.contains("ozon_snapshot_") && !name.contains("ozon:123"));
        assert_eq!(file["appProperties"]["ostEnv"], ENV);
    }
}

#[tokio::test]
async fn locks_refresh_and_transfer_only_within_one_workspace() {
    let (server, state) = setup(Cloud::default()).await;
    let a = drive(&server, "A");
    let b = drive(&server, "B");
    for (client, id) in [(&a, "a1"), (&b, "b1"), (&a, "a1")] {
        assert!(client
            .acquire_device_lock("token", id, id, None)
            .await
            .unwrap()
            .is_none());
    }
    assert_eq!(
        a.acquire_device_lock("token", "a2", "a2", None)
            .await
            .unwrap()
            .unwrap()
            .device_id,
        "a1"
    );
    // An old takeover action cannot evict a different device.
    let still_owned = a
        .acquire_device_lock("token", "a2", "a2", Some("stale-device"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(still_owned.device_id, "a1");
    a.acquire_device_lock("token", "a2", "a2", Some("a1"))
        .await
        .unwrap();
    assert_eq!(
        a.acquire_device_lock("token", "a1", "a1", None)
            .await
            .unwrap()
            .unwrap()
            .device_id,
        "a2"
    );
    assert_eq!(
        b.acquire_device_lock("token", "b2", "b2", None)
            .await
            .unwrap()
            .unwrap()
            .device_id,
        "b1"
    );
    assert_eq!(state.lock().unwrap().files.len(), 2);
    let old = json!({"device_id":"old-device","hostname":"private","heartbeat_at":Utc::now().to_rfc3339()});
    state.lock().unwrap().insert(
        meta("old", "device_lock.json"),
        serde_json::to_vec(&old).unwrap(),
    );
    for client in [a, b] {
        let err = client
            .acquire_device_lock("token", "new", "new", Some("a1"))
            .await
            .unwrap_err();
        assert!(!err.to_string().contains("private"));
        assert_eq!(err.code(), "DRIVE_LEGACY_LOCK");
    }
    assert_eq!(
        state.lock().unwrap().files["old"].1,
        serde_json::to_vec(&old).unwrap()
    );
}

#[tokio::test]
async fn uncertain_writes_are_confirmed_by_readback_and_conflicts_never_overwrite() {
    let (server, state) = setup(Cloud {
        lose_lock_response: true,
        ..Cloud::default()
    })
    .await;
    let client = drive(&server, "A");
    for _ in 0..2 {
        assert!(client
            .acquire_device_lock("fixture", "a1", "one", None)
            .await
            .unwrap()
            .is_none());
    }
    state.lock().unwrap().reject_update = true;
    let err = client
        .acquire_device_lock("fixture", "a2", "two", Some("a1"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), "DRIVE_LOCK_INVALID");
    let current = client
        .acquire_device_lock("fixture", "a2", "two", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(current.device_id, "a1");
    let requests = server.received_requests().await.unwrap();
    for (method, expected) in [("POST", 1), ("PATCH", 2)] {
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.method.as_str() == method)
                .count(),
            expected
        );
    }
    assert_eq!(state.lock().unwrap().files.len(), 1);
}

#[tokio::test]
async fn malformed_and_duplicate_locks_fail_closed_even_with_takeover() {
    let (server, state) = setup(Cloud::default()).await;
    let client = drive(&server, "A");
    client
        .acquire_device_lock("fixture", "a1", "one", None)
        .await
        .unwrap();
    let (mut file, bytes) = state.lock().unwrap().files["new-1"].clone();
    state
        .lock()
        .unwrap()
        .insert(file.clone(), b"malformed".to_vec());
    let check = || client.acquire_device_lock("fixture", "a2", "two", Some("a1"));
    assert_eq!(check().await.unwrap_err().code(), "DRIVE_LOCK_INVALID");
    state.lock().unwrap().insert(file.clone(), bytes.clone());
    file["id"] = json!("duplicate");
    state.lock().unwrap().insert(file, bytes);
    assert_eq!(check().await.unwrap_err().code(), "DRIVE_LOCK_INVALID");
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|req| req.method.as_str() != "PATCH"));
}

async fn snapshot_bytes(user: Option<&str>) -> Vec<u8> {
    use ozon_sel_core::{credentials::MemorySecretStore, db::Database, workspace::Binding};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");
    let db = if let Some(user) = user {
        owner(user)
            .open(
                &path,
                Arc::new(MemorySecretStore::new()),
                Some(Binding::New),
            )
            .await
            .unwrap()
    } else {
        let db = Database::open(path).await.unwrap();
        for table in ["session_locks", "research_tasks"] {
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
        db
    };
    let path = dir.path().join("snap.zst");
    db.create_compressed_snapshot(&path).await.unwrap();
    db.close().await;
    std::fs::read(path).unwrap()
}

#[tokio::test]
async fn manual_search_checks_contents_and_conditional_claim_excludes_another_owner() {
    use ozon_sel_core::session::Session;
    let dir = tempfile::tempdir().unwrap();
    let session = Session::until(chrono::DateTime::<Utc>::MAX_UTC);
    let mut cloud = Cloud::default();
    for (id, subject) in [
        ("first", Some("A")),
        ("second", Some("B")),
        ("unbound", None),
    ] {
        cloud.insert(
            meta(id, "ozon_snapshot_daily_20251001_125501.db.zst"),
            snapshot_bytes(subject).await,
        );
    }
    let (server, state) = setup(cloud).await;
    let a = drive(&server, "A");
    let b = drive(&server, "B");
    assert!(a.list_snapshots("token").await.unwrap().is_empty());
    let old = a
        .list_legacy_snapshots(&session, dir.path(), "token")
        .await
        .unwrap();
    assert_eq!(old.len(), 2);
    assert!(old.iter().any(|f| f.file_id == "first" && !f.unbound));
    let no_owner = old.iter().find(|f| f.unbound).unwrap();
    assert_eq!(no_owner.file_id, "unbound");
    let b_list = b
        .list_legacy_snapshots(&session, dir.path(), "token")
        .await
        .unwrap();
    let stale = b_list.iter().find(|f| f.unbound).unwrap();
    assert!(a
        .prepare_legacy_restore(&session, dir.path(), "token", no_owner, false)
        .await
        .is_err());
    state.lock().unwrap().ignore_conditions = true;
    assert!(a
        .prepare_legacy_restore(&session, dir.path(), "token", no_owner, true)
        .await
        .is_err());
    assert!(state.lock().unwrap().files["unbound"]
        .0
        .get("appProperties")
        .is_none());
    state.lock().unwrap().ignore_conditions = false;
    let result = a
        .prepare_legacy_restore(&session, dir.path(), "token", no_owner, true)
        .await
        .unwrap();
    assert!(result.path().join("restore.db").exists());
    assert!(b
        .prepare_legacy_restore(&session, dir.path(), "token", stale, true)
        .await
        .is_err());
    let old = b
        .list_legacy_snapshots(&session, dir.path(), "token")
        .await
        .unwrap();
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].file_id, "second");
    assert!(a.list_snapshots("token").await.unwrap().is_empty());
    assert_eq!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.method.as_str() == "PATCH")
            .count(),
        1
    );
}
