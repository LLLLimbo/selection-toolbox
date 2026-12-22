use super::*;
use crate::runtime::auth::{Account, Login};
use chrono::TimeDelta;
use ozon_sel_core::credentials::{MemorySecretStore, KEY_LOGTO_REFRESH, KEY_WORKSPACE_OWNER};
use ozon_sel_core::workspace::Owner;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Notify;
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, Request, ResponseTemplate,
};

#[cfg(debug_assertions)]
#[path = "development_login.rs"]
mod development_login;

#[path = "multi_account_tests.rs"]
mod multi_account;

struct Fixture {
    _directory: tempfile::TempDir,
    server: MockServer,
    issuer: String,
    vault: Vault,
}

impl Fixture {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(MemorySecretStore::new());
        let vault = Vault {
            dir: directory.path().to_owned(),
            store,
        };
        let server = MockServer::start().await;
        let issuer = format!("{}/oidc", server.uri());
        let discovery = json!({
            "issuer":issuer,"authorization_endpoint":format!("{issuer}/auth"),
            "token_endpoint":format!("{issuer}/token"),"jwks_uri":format!("{issuer}/jwks"),
            "revocation_endpoint":format!("{issuer}/revoke"),"userinfo_endpoint":format!("{issuer}/me"),
            "id_token_signing_alg_values_supported":["ES384"],"code_challenge_methods_supported":["S256"],
        });
        for (endpoint, body) in [
            (".well-known/openid-configuration", discovery),
            ("jwks", json!({"keys":[]})),
            ("me", json!({"sub":"user","email":"test@example.invalid"})),
        ] {
            Mock::given(method("GET"))
                .and(path(format!("/oidc/{endpoint}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(body))
                .mount(&server)
                .await;
        }
        Mock::given(method("POST"))
            .and(path("/oidc/revoke"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        Self {
            _directory: directory,
            vault,
            server,
            issuer,
        }
    }

    fn user(&self) -> Verified {
        let owner = Owner::from_subject(&self.issuer, "user").unwrap();
        let refresh = Refresh {
            issuer: self.issuer.clone(),
            client: "fixture".into(),
            owner: owner.digest().to_owned(),
            nonce: "test".into(),
            token: "first".into(),
        };
        Verified {
            owner,
            account: Account {
                label: "test@example.invalid".into(),
                password_page: None,
                identifiable: true,
            },
            expires: Utc::now() + TimeDelta::minutes(5),
            refresh: Some(refresh),
        }
    }

    fn controller(&self) -> (Controller, Login) {
        let (tx, rx) = mpsc::unbounded_channel();
        let (changes, state) = watch::channel(LoginState::Checking);
        let provider = Provider::new(&self.issuer, "fixture");
        (
            Controller {
                vault: self.vault.clone(),
                provider,
                rx,
                changes,
                access: McpAccess::default(),
            },
            Login { tx, state },
        )
    }

    async fn existing(&self) {
        let user = self.user();
        user.owner
            .open(
                &self.vault.dir.join("ozon_selection.db"),
                self.vault.store.clone(),
                Some(Binding::New),
            )
            .await
            .unwrap()
            .pool()
            .close()
            .await;
        self.vault.save(user.refresh.as_ref(), true).await.unwrap();
    }

    fn success() -> ResponseTemplate {
        ResponseTemplate::new(200)
            .set_body_json(json!({"token_type":"Bearer","access_token":"example",
            "expires_in":300,"refresh_token":"second"}))
    }
}

async fn until(login: &mut Login, predicate: impl Fn(&LoginState) -> bool) -> LoginState {
    timeout(Duration::from_secs(6), login.state.wait_for(predicate))
        .await
        .unwrap()
        .unwrap()
        .clone()
}

async fn ready(login: &mut Login) -> Arc<AppRuntime> {
    match until(login, |s| matches!(s, LoginState::Ready { .. })).await {
        LoginState::Ready { runtime, .. } => runtime,
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn a_cold_start_without_recovery_never_opens_the_database() {
    let fixture = Fixture::new().await;
    let (mut controller, mut login) = fixture.controller();
    let task = tokio::spawn(async move { controller.run().await });
    until(&mut login, |s| matches!(s, LoginState::SignedOut(None))).await;
    assert!(!fixture.vault.dir.join("ozon_selection.db").exists());
    assert!(fixture.server.received_requests().await.unwrap().is_empty());
    login.send(Command::Quit);
    task.await.unwrap();
}

#[tokio::test]
async fn binding_requires_confirmation_and_cancel_does_not_claim_the_workspace() {
    let fixture = Fixture::new().await;
    fixture.unowned().await;
    for cancel in [true, false] {
        let (mut controller, mut login) = fixture.controller();
        let provider = controller.provider.clone().unwrap();
        let user = fixture.user();
        let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
        until(&mut login, |s| {
            matches!(s, LoginState::Confirm { can_skip: true, .. })
        })
        .await;
        assert!(fixture.vault.dir.join("ozon_selection.db").exists());
        assert!(fixture
            .vault
            .store
            .get_secret(KEY_WORKSPACE_OWNER)
            .unwrap()
            .is_none());
        if cancel {
            login.send(Command::Cancel);
            assert!(matches!(task.await.unwrap(), Next::Idle(None)));
            assert!(fixture
                .vault
                .store
                .get_secret(KEY_LOGTO_REFRESH)
                .unwrap()
                .is_none());
        } else {
            login.send(Command::Confirm);
            let rt = ready(&mut login).await;
            assert!(rt.service.ping("mcp").await.is_ok());
            login.send(Command::SignOut);
            assert!(!rt.service.session().active());
            assert!(matches!(task.await.unwrap(), Next::Idle(None)));
            assert!(rt.service.db().pool().is_closed());
            assert!(fixture
                .vault
                .store
                .get_secret(KEY_WORKSPACE_OWNER)
                .unwrap()
                .is_some());
            assert!(fixture.vault.load().await.unwrap().0.is_none());
        }
    }
}

#[tokio::test]
async fn an_unidentified_profile_cannot_claim_a_workspace_but_can_resume_its_own() {
    let fixture = Fixture::new().await;
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let unidentified = || {
        let mut user = fixture.user();
        user.account.identifiable = false;
        user.account.label = "工作区账号".into();
        user
    };
    let result = controller.operate(&provider, unidentified(), true).await;
    assert!(matches!(
        result,
        Next::Idle(Some(AuthError::MissingIdentifier))
    ));
    assert!(!fixture.vault.dir.join("ozon_selection.db").exists());
    assert!(fixture.vault.load().await.unwrap().0.is_none());
    assert!(fixture
        .server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|request| request.url.path() == "/oidc/revoke"));

    fixture.existing().await;
    let user = unidentified();
    let task = tokio::spawn(async move { controller.operate(&provider, user, false).await });
    let rt = ready(&mut login).await;
    assert!(rt.service.ping("mcp").await.is_ok());
    login.send(Command::SignOut);
    assert!(matches!(task.await.unwrap(), Next::Idle(None)));
}

#[tokio::test]
async fn adding_a_login_name_updates_the_password_action_without_reopening_the_database() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(Fixture::success())
        .expect(1)
        .mount(&fixture.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sub":"user","email":"test@example.invalid","username":"linmei"
        })))
        .with_priority(1)
        .expect(1)
        .mount(&fixture.server)
        .await;
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let mut user = fixture.user();
    user.expires = Utc::now() + TimeDelta::seconds(3);
    let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
    let original = ready(&mut login).await;
    let state = until(&mut login, |state| {
        matches!(state, LoginState::Ready { account, .. } if account.password_page.is_some())
    }).await;
    let LoginState::Ready { runtime, account, .. } = state else {
        unreachable!()
    };
    assert!(Arc::ptr_eq(&original, &runtime));
    assert_eq!(account.label, "test@example.invalid");
    login.send(Command::SignOut);
    assert!(matches!(task.await.unwrap(), Next::Idle(None)));
}

#[tokio::test]
async fn a_new_phone_preserves_the_original_snapshot_but_cannot_transfer_it() {
    use ozon_sel_core::db::Database;

    let fixture = Fixture::new().await;
    let vault = &fixture.vault;
    let original = fixture.user();
    let db_path = vault.dir.join("ozon_selection.db");
    let backup = vault.dir.join("before.zst");
    let staged = vault.dir.join("restore.db");
    let db = original
        .owner
        .open(&db_path, vault.store.clone(), Some(Binding::New))
        .await
        .unwrap();
    db.create_compressed_snapshot(&backup).await.unwrap();
    db.close().await;
    vault.save(original.refresh.as_ref(), true).await.unwrap();
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(Fixture::success())
        .expect(1)
        .mount(&fixture.server)
        .await;
    let phone = "8613800001234";
    Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sub":"user","phone_number":phone
        })))
        .with_priority(1)
        .expect(1)
        .mount(&fixture.server)
        .await;

    let (mut controller, mut login) = fixture.controller();
    let task = tokio::spawn(async move { controller.run().await });
    let runtime = ready(&mut login).await;
    assert!(
        matches!(&*login.state.borrow(), LoginState::Ready { account, .. }
        if account.label == "+86 138****1234" && account.password_page.is_some())
    );
    assert!(runtime.owner == original.owner);
    let db_path = runtime.service.db().path().unwrap().to_owned();
    Database::restore_compressed_snapshot(&backup, &staged).unwrap();
    runtime
        .owner
        .prepare_snapshot(&staged, false)
        .await
        .unwrap();
    login.send(Command::SignOut);
    until(&mut login, |s| matches!(s, LoginState::SignedOut(None))).await;
    login.send(Command::Quit);
    task.await.unwrap();
    let mut replacement = fixture.user();
    replacement.owner = Owner::from_subject(&fixture.issuer, "recreated").unwrap();
    replacement.refresh = None;
    replacement.account.label = "+86 138****1234".into();
    assert!(matches!(
        replacement.owner.prepare_snapshot(&staged, true).await,
        Err(CoreError::OwnerMismatch)
    ));
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let next = tokio::spawn(async move { controller.operate(&provider, replacement, true).await });
    let other = ready(&mut login).await;
    assert_ne!(other.service.db().path().unwrap(), db_path);
    login.send(Command::SignOut);
    assert!(matches!(next.await.unwrap(), Next::Idle(None)));
    Database::checkpoint_for_restore(&db_path).await.unwrap();
    let bytes = std::fs::read(&db_path).unwrap();
    assert!(!bytes.windows(phone.len()).any(|v| v == phone.as_bytes()));
}

#[tokio::test]
async fn restore_rotates_once_quit_keeps_recovery_and_sign_out_drops_it() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(Fixture::success())
        .expect(2)
        .mount(&fixture.server)
        .await;
    for quit in [true, false] {
        let (mut controller, mut login) = fixture.controller();
        let task = tokio::spawn(async move { controller.run().await });
        let rt = ready(&mut login).await;
        assert!(matches!(
            &*login.state.borrow(),
            LoginState::Ready { new_workspace: false, .. }
        ));
        assert_eq!(
            fixture.vault.load().await.unwrap().0.unwrap().token,
            "second"
        );
        if !quit {
            login.send(Command::SignOut);
            assert!(rt.service.get_settings().await.is_err());
            until(&mut login, |s| matches!(s, LoginState::SignedOut(None))).await;
        }
        login.send(Command::Quit);
        task.await.unwrap();
        assert!(rt.service.db().pool().is_closed());
        assert_eq!(fixture.vault.load().await.unwrap().0.is_some(), quit);
    }
}

#[tokio::test]
async fn logout_during_refresh_does_not_reactivate_or_store_the_response() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    let requested = Arc::new(Notify::new());
    let signal = requested.clone();
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(move |_: &Request| {
            signal.notify_one();
            Fixture::success().set_delay(Duration::from_secs(4))
        })
        .expect(1)
        .mount(&fixture.server)
        .await;
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let mut user = fixture.user();
    user.expires = Utc::now() + TimeDelta::seconds(2);
    let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
    let rt = ready(&mut login).await;
    timeout(Duration::from_secs(4), requested.notified())
        .await
        .unwrap();
    login.send(Command::SignOut);
    assert!(!rt.service.session().active());
    let result = timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Next::Idle(None)));
    assert!(fixture.vault.load().await.unwrap().0.is_none());
    assert!(fixture
        .vault
        .store
        .get_secret(KEY_LOGTO_REFRESH)
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn network_failure_preserves_the_key_but_invalid_grant_clears_it() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    for (response, error, retained) in [
        (ResponseTemplate::new(503), AuthError::Network, true),
        (
            ResponseTemplate::new(400).set_body_json(json!({"error":"invalid_grant"})),
            AuthError::Expired,
            false,
        ),
    ] {
        let _guard = Mock::given(method("POST"))
            .and(path("/oidc/token"))
            .respond_with(response)
            .expect(1)
            .mount_as_scoped(&fixture.server)
            .await;
        let (mut controller, mut login) = fixture.controller();
        let task = tokio::spawn(async move { controller.run().await });
        until(
            &mut login,
            |s| matches!(s,LoginState::SignedOut(Some(e)) if *e==error),
        )
        .await;
        assert_eq!(fixture.vault.load().await.unwrap().0.is_some(), retained);
        login.send(Command::Quit);
        task.await.unwrap();
    }
}

#[tokio::test]
async fn identical_email_does_not_authorize_a_recreated_identity() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let mut foreign = fixture.user();
    foreign.owner = Owner::from_subject(&fixture.issuer, "another-user").unwrap();
    let foreign_refresh = foreign.refresh.as_mut().unwrap();
    foreign_refresh.owner = foreign.owner.digest().to_owned();
    foreign_refresh.token = "other".into();
    let path = fixture.vault.dir.join("ozon_selection.db");
    ozon_sel_core::db::Database::checkpoint_for_restore(&path)
        .await
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    let task = tokio::spawn(async move { controller.operate(&provider, foreign, true).await });
    let runtime = ready(&mut login).await;
    assert_ne!(runtime.service.db().path().unwrap(), path);
    assert_eq!(
        fixture.vault.load().await.unwrap().0.unwrap().token,
        "other"
    );
    login.send(Command::SignOut);
    assert!(matches!(task.await.unwrap(), Next::Idle(None)));
    assert_eq!(
        fixture
            .user()
            .owner
            .probe(&path, fixture.vault.store.clone())
            .await
            .unwrap(),
        Binding::Matched
    );
    assert!(fixture.vault.load().await.unwrap().0.is_none());
    assert!(std::fs::read(path).unwrap() == before);
}

#[tokio::test]
async fn a_session_without_a_refresh_grant_expires_and_closes_every_handle() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let mut user = fixture.user();
    user.refresh = None;
    user.expires = Utc::now() + TimeDelta::seconds(2);
    let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
    let runtime = ready(&mut login).await;
    assert!(runtime.service.ping("mcp").await.is_ok());
    assert!(fixture.vault.load().await.unwrap().0.is_none());
    let result = timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Next::Idle(Some(AuthError::Expired))));
    assert!(runtime.service.db().pool().is_closed());
    assert!(matches!(
        runtime.service.ping("mcp").await,
        Err(CoreError::AuthRequired)
    ));
    assert!(matches!(
        runtime.service.load_dianxiaomi_credential().await,
        Err(CoreError::AuthRequired)
    ));
    assert!(matches!(
        runtime.service.load_google_drive_credential().await,
        Err(CoreError::AuthRequired)
    ));
    assert!(fixture.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_rotated_grant_survives_userinfo_outage_but_does_not_unlock_the_workspace() {
    let fixture = Fixture::new().await;
    fixture.existing().await;
    Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .up_to_n_times(1)
        .expect(1)
        .mount(&fixture.server)
        .await;
    for token in ["first", "second"] {
        Mock::given(method("POST"))
            .and(path("/oidc/token"))
            .and(move |req: &Request| {
                url::form_urlencoded::parse(&req.body)
                    .any(|(name, value)| name == "refresh_token" && value == token)
            })
            .respond_with(Fixture::success())
            .expect(1)
            .mount(&fixture.server)
            .await;
    }
    let (mut controller, mut login) = fixture.controller();
    let task = tokio::spawn(async move { controller.run().await });
    until(&mut login, |s| {
        matches!(s, LoginState::SignedOut(Some(AuthError::Network)))
    })
    .await;
    let saved = fixture.vault.load().await.unwrap().0.unwrap();
    assert_eq!(saved.token, "second");
    assert_eq!(saved.owner, fixture.user().owner.digest());
    assert!(!fixture.vault.dir.join("device_id").exists());
    login.send(Command::Retry);
    let rt = ready(&mut login).await;
    assert!(rt.service.ping("mcp").await.is_ok());
    login.send(Command::Quit);
    task.await.unwrap();
}
