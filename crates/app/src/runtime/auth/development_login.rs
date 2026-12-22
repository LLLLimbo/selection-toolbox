//! Opt-in browser tests. Use a dedicated test account without an email address.
//! All local state belongs to a temporary workspace and an in-memory vault.
use super::*;

impl Fixture {
    fn browser_controller(&self, provider: Provider) -> (Controller, Login) {
        // The fixture never connects to the operating-system keyring or IPC service.
        let (mut controller, login) = self.controller();
        controller.provider = Ok(provider);
        (controller, login)
    }
}

async fn wait_for(login: &mut Login, accept: impl Fn(&LoginState) -> bool) -> LoginState {
    let result = timeout(
        Duration::from_secs(360),
        login
            .state
            .wait_for(|state| accept(state) || matches!(state, LoginState::SignedOut(Some(_)))),
    )
    .await
    .expect("timed out waiting for browser login")
    .expect("login controller stopped")
    .clone();
    if let LoginState::SignedOut(Some(error)) = result {
        panic!("browser login failed: {error}");
    }
    result
}

#[tokio::test]
#[ignore = "opens the system browser for a development password account"]
async fn development_browser_password_lifecycle() {
    password_lifecycle(
        Provider::configured().unwrap(),
        "https://la3ni0.logto.app/account/security?ui_locales=zh-CN",
    )
    .await;
}

#[tokio::test]
#[ignore = "opens the production sign-in page for a dedicated test user in a temporary workspace"]
async fn production_browser_password_lifecycle() {
    let issuer = std::env::var("LOGTO_ISSUER").unwrap();
    let app = std::env::var("LOGTO_APP_ID").unwrap();
    assert_eq!(issuer, "https://qz9x9c.logto.app/oidc");
    assert_eq!(app, "uurshdpavwfb6lao6gap1");
    password_lifecycle(
        Provider::new(&issuer, &app).unwrap(),
        "https://qz9x9c.logto.app/account/security?ui_locales=zh-CN",
    )
    .await;
}

async fn password_lifecycle(provider: Provider, password_page: &str) {
    let fixture = Fixture::new().await;
    fixture.vault.clear().await.unwrap();
    let mut label = String::new();
    for interactive in [true, false] {
        let (mut controller, mut login) = fixture.browser_controller(provider.clone());
        let task = tokio::spawn(async move { controller.run().await });
        if interactive {
            wait_for(&mut login, |s| matches!(s, LoginState::SignedOut(None))).await;
            login.send(Command::SignIn);
        }
        let state = wait_for(&mut login, |s| matches!(s, LoginState::Ready { .. })).await;
        let LoginState::Ready { runtime, account, .. } = state else {
            unreachable!()
        };
        if interactive {
            let shown = &account.label;
            let masked = shown.contains("****") || shown.contains("*** ***");
            assert!(masked || (!shown.is_empty() && shown.bytes().all(|b| b.is_ascii_lowercase())));
            label = shown.clone();
            assert!(runtime
                .service
                .db()
                .path()
                .unwrap()
                .starts_with(fixture.vault.dir.join("workspaces")));
        }
        assert!(account.identifiable && account.label == label);
        assert!(account
            .password_page
            .is_some_and(|url| url.as_str() == password_page));
        assert!(runtime.service.ping("mcp").await.is_ok());
        assert!(fixture.vault.load().await.unwrap().0.is_some());
        if !interactive {
            login.send(Command::SignOut);
            assert!(runtime.service.ping("mcp").await.is_err());
            wait_for(&mut login, |s| matches!(s, LoginState::SignedOut(None))).await;
            assert!(fixture.vault.load().await.unwrap().0.is_none());
        }
        login.send(Command::Quit);
        task.await.unwrap();
        assert!(runtime.service.db().pool().is_closed());
    }
}

/// Sign in, check the new workspace and Settings, sign out and close the window.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "interactive GPUI check with a temporary Windows development workspace"]
fn development_password_window() {
    use crate::runtime::tokio_bridge::TokioBridge;
    use crate::{open_or_focus_main_window, watch_login, ActiveMainWindow, GlobalTray, Screen};

    let bridge = TokioBridge::new().unwrap();
    let handle = bridge.handle();
    let fixture = handle.block_on(Fixture::new());
    handle.block_on(fixture.vault.clear()).unwrap();
    let (mut controller, login) = fixture.browser_controller(Provider::configured().unwrap());
    let task = handle.spawn(async move { controller.run().await });
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            crate::views::explore::bind_explore_keys(cx);
            cx.set_global(bridge.clone());
            cx.set_global(login.clone());
            cx.set_global(Screen(LoginState::Checking));
            cx.set_global(ActiveMainWindow::default());
            cx.set_global(GlobalTray(None));
            watch_login(login.clone(), bridge, false, cx);
            cx.on_window_closed(move |cx, _| {
                if cx.windows().is_empty() {
                    login.send(Command::Quit);
                }
            })
            .detach();
            open_or_focus_main_window(cx);
        });
    handle.block_on(task).unwrap();
    assert_eq!(
        std::fs::read_dir(fixture.vault.dir.join("workspaces"))
            .unwrap()
            .count(),
        1
    );
    assert!(fixture
        .vault
        .store
        .get_secret(KEY_LOGTO_REFRESH)
        .unwrap()
        .is_none());
}
