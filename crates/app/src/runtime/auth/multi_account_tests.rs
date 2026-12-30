use super::*;
use ozon_sel_core::{
    credentials::{SeerfarCredential, KEY_SEERFAR},
    db::Database,
};

struct SwitchOnRotation {
    store: MemorySecretStore,
    login: std::sync::Mutex<Option<Login>>,
}

impl ozon_sel_core::credentials::SecretStore for SwitchOnRotation {
    fn get_secret(&self, key: &str) -> ozon_sel_core::error::CoreResult<Option<String>> {
        self.store.get_secret(key)
    }
    fn set_secret(&self, key: &str, value: &str) -> ozon_sel_core::error::CoreResult<()> {
        self.store.set_secret(key, value)?;
        if key == KEY_LOGTO_REFRESH && serde_json::from_str::<Refresh>(value)?.token == "second" {
            if let Some(login) = self.login.lock().unwrap().take() {
                login.send(Command::Switch);
            }
        }
        Ok(())
    }
    fn delete_secret(&self, key: &str) -> ozon_sel_core::error::CoreResult<()> {
        self.store.delete_secret(key)
    }
}

#[tokio::test]
async fn switching_during_a_blocking_rotation_disables_resume_and_starts_new_login() {
    let mut fixture = Fixture::new().await;
    let vault = Arc::new(SwitchOnRotation {
        store: MemorySecretStore::new(),
        login: Default::default(),
    });
    fixture.vault.store = vault.clone();
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(Fixture::success())
        .expect(1)
        .mount(&fixture.server)
        .await;
    let (mut controller, mut login) = fixture.controller();
    *vault.login.lock().unwrap() = Some(login.clone());
    let provider = controller.provider.clone().unwrap();
    let mut user = fixture.user();
    user.expires = Utc::now() + TimeDelta::seconds(3);
    let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
    let rt = ready(&mut login).await;
    let result = timeout(Duration::from_secs(6), task)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Next::Interactive));
    assert!(!rt.service.session().active());
    assert!(rt.service.db().pool().is_closed());
    let (refresh, locked) = fixture.vault.load().await.unwrap();
    assert!(refresh.is_none() && locked);
    assert!(fixture
        .vault
        .store
        .get_secret(KEY_LOGTO_REFRESH)
        .unwrap()
        .is_none());
}

impl Fixture {
    pub(super) async fn unowned(&self) {
        let path = self.vault.dir.join("ozon_selection.db");
        let db = sqlx::SqlitePool::connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        let mut baseline = sqlx::migrate!("../core/migrations");
        baseline.migrations.to_mut().retain(|m| m.version < 4);
        baseline.run(&db).await.unwrap();
        sqlx::query("INSERT INTO settings VALUES('app_settings','{}','now')")
            .execute(&db)
            .await
            .unwrap();
        db.close().await;
        Database::checkpoint_for_restore(&path).await.unwrap();
    }

    fn other_user(&self) -> Verified {
        let mut user = self.user();
        user.owner = Owner::from_subject(&self.issuer, "another-user").unwrap();
        user.refresh.as_mut().unwrap().owner = user.owner.digest().to_string();
        user
    }
}

#[tokio::test]
async fn switch_closes_pool_invalidates_previous_handles_and_reopens_only_the_selected_account() {
    let fixture = Fixture::new().await;
    let mut previous: Option<Arc<AppRuntime>> = None;
    let mut original = None;
    for i in 0..3 {
        let (mut controller, mut login) = fixture.controller();
        let provider = controller.provider.clone().unwrap();
        let user = if i == 1 {
            fixture.other_user()
        } else {
            fixture.user()
        };
        let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
        let rt = ready(&mut login).await;
        assert!(matches!(&*login.state.borrow(), LoginState::Ready { new_workspace, .. }
            if *new_workspace == (i < 2)));
        if let Some(old) = previous {
            assert!(!old.service.session().same(rt.service.session()));
            assert!(old.service.db().pool().is_closed());
            assert!(old.service.get_settings().await.is_err());
            assert!(old.service.delete_credential("seerfar").await.is_err());
            assert_ne!(old.data_dir, rt.data_dir);
        }
        assert_eq!(
            rt.data_dir,
            fixture.vault.dir.join("workspaces").join(rt.owner.digest())
        );
        let mut prefs = rt.service.get_settings().await.unwrap();
        if i < 2 {
            assert!(rt
                .service
                .list_credential_statuses()
                .await
                .unwrap()
                .iter()
                .all(|s| !s.configured));
            assert!(prefs.custom_preferences.is_empty());
            if i == 0 {
                original = Some(rt.data_dir.clone());
            }
            prefs.custom_preferences = format!("user-{i}");
            rt.service.update_settings(prefs).await.unwrap();
            rt.service
                .save_seerfar_credential(SeerfarCredential {
                    username: format!("user-{i}"),
                    password: "fixture".to_string(),
                })
                .await
                .unwrap();
        } else {
            assert_eq!(original.as_ref(), Some(&rt.data_dir));
            assert_eq!(prefs.custom_preferences, "user-0");
            assert!(rt.service.list_credential_statuses().await.unwrap()[0].configured);
        }
        login.send(Command::Switch);
        assert!(!rt.service.session().active());
        assert!(matches!(task.await.unwrap(), Next::Interactive));
        assert!(fixture.vault.load().await.unwrap().0.is_none());
        previous = Some(rt);
    }
}

#[tokio::test]
async fn skipped_import_requires_the_same_user_and_new_confirmation() {
    let fixture = Fixture::new().await;
    fixture.unowned().await;
    fixture
        .vault
        .store
        .set_secret(KEY_SEERFAR, r#"{"username":"legacy","password":"test"}"#)
        .unwrap();
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let user = fixture.user();
    let task = tokio::spawn(async move { controller.operate(&provider, user, true).await });
    until(&mut login, |s| {
        matches!(s, LoginState::Confirm { can_skip: true, .. })
    })
    .await;
    login.send(Command::StartEmpty);
    let rt = ready(&mut login).await;
    assert!(rt.can_import);
    assert!(matches!(&*login.state.borrow(), LoginState::Ready { new_workspace: true, .. }));
    assert!(!rt.service.list_credential_statuses().await.unwrap()[0].configured);
    login.send(Command::ImportLegacy);
    let Next::Import(expected) = task.await.unwrap() else {
        panic!("expected reauthentication")
    };
    let (mut controller, mut login) = fixture.controller();
    let provider = controller.provider.clone().unwrap();
    let wrong = controller
        .enter(&provider, fixture.other_user(), true, Some(&expected))
        .await;
    assert!(matches!(wrong, Next::Idle(Some(AuthError::Mismatch))));
    let user = fixture.user();
    let task = tokio::spawn(async move {
        controller
            .enter(&provider, user, true, Some(&expected))
            .await
    });
    until(&mut login, |s| {
        matches!(
            s,
            LoginState::Confirm {
                can_skip: false,
                ..
            }
        )
    })
    .await;
    login.send(Command::Confirm);
    let rt = ready(&mut login).await;
    assert!(!rt.can_import);
    assert!(matches!(&*login.state.borrow(), LoginState::Ready { new_workspace: false, .. }));
    assert!(rt.service.list_credential_statuses().await.unwrap()[0].configured);
    login.send(Command::SignOut);
    assert!(matches!(task.await.unwrap(), Next::Idle(None)));
}
