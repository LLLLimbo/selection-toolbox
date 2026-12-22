//! Small stateful Drive double. Only the loopback server and temporary workspace
//! are used, including when the application is built with real OAuth settings.
use super::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use wiremock::matchers::path_regex;

#[derive(Default)]
struct Cloud {
    files: BTreeMap<String, (Value, Vec<u8>)>,
}

impl Cloud {
    fn respond(&mut self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let method = req.method.as_str();
        let ok = || ResponseTemplate::new(200);
        let pair = |key: &str| {
            req.url
                .query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default()
        };
        if path == "/files" && method == "GET" {
            assert_eq!(pair("spaces"), "appDataFolder");
            let q = pair("q");
            let files: Vec<_> = self
                .files
                .values()
                .map(|(file, _)| file)
                .filter(|file| {
                    if q.contains("name = '") {
                        q.contains(&format!("name = '{}'", file["name"].as_str().unwrap()))
                    } else {
                        file["appProperties"]["ostType"] == "snapshot"
                    }
                })
                .collect();
            return ok().set_body_json(json!({"files":files}));
        }
        if path == "/files" && method == "POST" {
            assert_eq!(pair("uploadType"), "multipart");
            let boundary = req.headers["content-type"]
                .to_str()
                .unwrap()
                .split("boundary=")
                .nth(1)
                .unwrap();
            let content = |start: usize| {
                start
                    + req.body[start..]
                        .windows(4)
                        .position(|part| part == b"\r\n\r\n")
                        .unwrap()
                    + 4
            };
            let first = content(0);
            let end = first + req.body[first..].iter().position(|&b| b == b'\r').unwrap();
            let mut meta: Value = serde_json::from_slice(&req.body[first..end]).unwrap();
            assert_eq!(meta["parents"], json!(["appDataFolder"]));
            let bytes = req.body[content(end)..]
                .strip_suffix(format!("\r\n--{boundary}--\r\n").as_bytes())
                .unwrap();
            let id = format!("object-{}", self.files.len());
            meta["id"] = json!(id);
            meta["trashed"] = json!(false);
            meta["spaces"] = json!(["appDataFolder"]);
            meta["createdTime"] = json!(Utc::now().to_rfc3339());
            meta["size"] = json!(bytes.len().to_string());
            self.files.insert(id.clone(), (meta, bytes.to_vec()));
            return ok().set_body_json(json!({"id":id}));
        }
        let id = path.strip_prefix("/files/").unwrap();
        let Some((meta, body)) = self.files.get_mut(id) else {
            return ResponseTemplate::new(404);
        };
        if method == "PATCH" {
            assert_eq!(req.headers["if-match"], "\"v1\"");
            assert_eq!(meta["appProperties"]["ostType"], "lock");
            body.clone_from(&req.body);
            return ok().set_body_json(json!({"id":id}));
        }
        assert_eq!(method, "GET");
        if pair("alt") == "media" {
            ok().set_body_bytes(body.clone())
        } else {
            ok().insert_header("ETag", "\"v1\"").set_body_json(meta)
        }
    }
}

pub(super) async fn mount(fixture: &Drive) {
    let files = Mutex::new(Cloud::default());
    Mock::given(path_regex("^/files(/.*)?$"))
        .respond_with(move |req: &Request| files.lock().unwrap().respond(req))
        .with_priority(10)
        .mount(&fixture.remote)
        .await;
}

pub(super) async fn refresh(fixture: &Drive, response: ResponseTemplate, count: u64) {
    Mock::given(method("POST"))
        .and(path("/"))
        .respond_with(response)
        .expect(count)
        .mount(&fixture.remote)
        .await;
}

pub(super) fn renewal() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({"access_token":"renewed","expires_in":3600}))
}

pub(super) async fn stored(rt: &AppRuntime) -> GoogleDriveCredential {
    rt.service
        .load_google_drive_credential()
        .await
        .unwrap()
        .unwrap()
}

pub(super) async fn grant(rt: &AppRuntime, expired: bool) -> GoogleDriveCredential {
    let mut cred = stored(rt).await;
    cred.account_email = Some("owner@example.invalid".into());
    cred.account_id = Some("test-owner".into());
    cred.refresh_token = "original".into();
    if expired {
        cred.expires_at = Some((Utc::now() - TimeDelta::days(8)).to_rfc3339());
    }
    rt.service.store_drive_grant(&cred).await.unwrap();
    cred
}
