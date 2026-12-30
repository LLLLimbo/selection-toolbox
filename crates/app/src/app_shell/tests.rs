use super::{AppShell, AppStore, GlobalImageRegistry, NavTab};
use crate::components::product_image::ImageFetchRegistry;
use crate::login::Screen;
use crate::onboarding::{Choice, Step};
use crate::runtime::auth::LoginState;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{point, px, size, AnyWindowHandle, App, AppContext, Entity, ScrollDelta, TestAppContext, Window};
use ozon_sel_core::models::TodayQueueResponse;
use serde_json::json;

mod candidate_pool;
mod guidance;
mod pagination;
mod scoring;
mod selection;

impl AppStore {
    fn queue_mut(&mut self) -> &mut TodayQueueResponse {
        std::sync::Arc::make_mut(self.queue.as_mut().unwrap())
    }
}

fn sample() -> AppStore {
    let mut store = AppStore::for_workspace(true, false);
    store.queue = Some(std::sync::Arc::new(TodayQueueResponse {
        run_date: None,
        outcome: None,
        status: "ok".into(),
        requested: 0,
        total_in_queue: 0,
        decided_today: 0,
        image_display_rate_pct: 0.,
        items: vec![],
        all_items: vec![],
        funnel: None,
        rejected_hot: vec![],
        notes: vec![],
        insight: None,
    }));
    store.credentials.push(serde_json::from_value(json!({
        "system": "seerfar", "configured": false, "password_rotation_due": false, "token_expiring_soon": false
    })).unwrap());
    store
}

fn init(cx: &mut App) {
    gpui_kit::init(cx);
    crate::views::explore::bind_explore_keys(cx);
    cx.set_global(Screen(LoginState::SignedOut(None)));
    let images = cx.new(|_| ImageFetchRegistry::default());
    cx.set_global(GlobalImageRegistry(images));
}

struct Fixture {
    handle: AnyWindowHandle,
    shell: Entity<AppShell>,
    store: Entity<AppStore>,
}

impl Fixture {
    fn mount(cx: &mut TestAppContext, state: AppStore) -> Self {
        Self::mount_at(cx, state, 960., 620.)
    }

    fn mount_at(cx: &mut TestAppContext, state: AppStore, width: f32, height: f32) -> Self {
        cx.update(init);
        let store = cx.new(|_| state);
        let mut shell = None;
        let handle = cx.open_window(size(px(width), px(height)), |window, cx| {
            let view = cx.new(|cx| AppShell::new(store.clone(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        Self {
            handle: handle.into(),
            shell: shell.unwrap(),
            store,
        }
    }

    fn window<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        cx.update_window(self.handle, |_, window, cx| {
            window.render_frame(cx);
            f(window, cx)
        })
        .unwrap()
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        self.window(cx, |w, cx| {
            let bounds = w.find(id).bounds();
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= w.viewport_size().width,
                "{id}: {bounds:?}"
            );
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= w.viewport_size().height,
                "{id}: {bounds:?}"
            );
            w.click(id, cx);
        });
    }

    fn press(&self, cx: &mut TestAppContext, key: &str) {
        self.window(cx, |w, cx| w.press(key, cx));
    }

    fn scroll_to_setting(&self, cx: &mut TestAppContext, id: &'static str) {
        self.window(cx, |w, cx| {
            let viewport = w.find("settings-scroll").bounds();
            let offset = viewport.center().y - w.find(id).bounds().center().y;
            w.scroll("settings-scroll", ScrollDelta::Pixels(point(px(0.), offset)), cx);
            assert!(viewport.contains(&w.find(id).bounds().center()), "{id}");
        });
    }

    fn step(&self, cx: &mut TestAppContext) -> Option<Step> {
        cx.update(|cx| self.shell.read(cx).tutorial.as_ref().map(|tour| tour.step))
    }
}

#[gpui_kit::test]
fn all_paths_reach_their_example_without_business_writes(cx: &mut TestAppContext) {
    let app = Fixture::mount(cx, sample());
    app.click(cx, "tutorial-start");
    assert_eq!(app.step(cx), Some(Step::Metrics));
    app.click(cx, "tour-try");
    for (id, choice) in [
        ("tour-candidate", Choice::Candidate),
        ("tour-watch", Choice::Watch),
        ("tour-research", Choice::Research),
        ("tour-pass", Choice::Passed("物流不划算")),
    ] {
        assert_eq!(app.step(cx), Some(Step::Choose));
        app.click(cx, id);
        if let Choice::Passed(reason) = choice {
            assert_eq!(app.step(cx), Some(Step::Reason));
            app.click(cx, reason);
        }
        assert_eq!(app.step(cx), Some(Step::Find(choice)));
        app.click(cx, "tour-destination");
        assert_eq!(app.step(cx), Some(Step::Complete(choice)));
        if id != "tour-pass" {
            app.click(cx, "tour-again");
        }
    }
    app.click(cx, "tour-finish");
    assert_eq!(app.step(cx), None);
    cx.update(|cx| {
        let s = app.store.read(cx);
        assert!(!s.invite_pending && !s.has_batch() && s.tasks.is_empty());
        assert!(s.pools_total_count() == 0 && s.passed_pool.is_empty());
        assert_eq!(s.active_tab, NavTab::Explore);
        assert!(s.toast.is_none());
    });
    app.click(cx, "tutorial-replay");
    assert_eq!(app.step(cx), Some(Step::Metrics));
}

#[gpui_kit::test]
fn keyboard_reasons_and_collapsed_navigation(cx: &mut TestAppContext) {
    let app = Fixture::mount(cx, sample());
    cx.update(|cx| app.shell.read(cx).sidebar.clone())
        .update(cx, |view, cx| {
            view.collapsed = true;
            cx.notify();
        });
    app.click(cx, "tutorial-skip");
    app.click(cx, "tutorial-replay");
    app.press(cx, "enter");
    assert_eq!(app.step(cx), Some(Step::Choose));
    for key in ["x", "c", "r", "w", "left", "right", "ctrl-z", "1"] {
        app.press(cx, key);
        assert_eq!(app.step(cx), Some(Step::Choose));
    }
    app.click(cx, "tour-pass");
    app.press(cx, "escape");
    assert_eq!(app.step(cx), Some(Step::Choose));
    app.press(cx, "shift-tab");
    app.press(cx, "enter");
    assert_eq!(app.step(cx), Some(Step::Find(Choice::Research)));
    app.click(cx, "tour-open");
    assert_eq!(app.step(cx), Some(Step::Complete(Choice::Research)));
    app.press(cx, "escape");
    assert_eq!(app.step(cx), None);
    app.window(cx, |w, _| {
        assert_eq!(w.find("tutorial-replay").focused(), Some(true))
    });
}

#[gpui_kit::test]
fn replay_preserves_drafts_and_real_updates_change_only_the_next_destination(
    cx: &mut TestAppContext,
) {
    let mut state = sample();
    state.set_tab(NavTab::Settings);
    state.setup_banner_dismissed = true;
    let app = Fixture::mount(cx, state);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    app.window(cx, |w, cx| {
        settings.update(cx, |v, cx| {
            v.draft.custom_preferences = "未保存的偏好".into();
            v.rec_count_in
                .update(cx, |field, cx| field.set_value("38", w, cx));
        });
    });
    app.click(cx, "tutorial-replay");
    app.click(cx, "tour-try");
    app.click(cx, "tour-back");
    app.press(cx, "escape");
    cx.update(|cx| {
        let v = settings.read(cx);
        assert_eq!(v.draft.custom_preferences, "未保存的偏好");
        assert_eq!(v.rec_count_in.read(cx).value().as_str(), "38");
        assert_eq!(app.store.read(cx).active_tab, NavTab::Settings);
        assert!(app.store.read(cx).setup_banner_dismissed);
    });
    app.click(cx, "tutorial-replay");
    app.click(cx, "tour-try");
    app.click(cx, "tour-watch");
    app.click(cx, "tour-back");
    app.click(cx, "tour-candidate");
    app.store.update(cx, |s, cx| {
        let queue = s.queue_mut();
        queue.all_items.push(guidance::product());
        queue.decided_today = 1;
        cx.notify();
    });
    assert_eq!(app.step(cx), Some(Step::Find(Choice::Candidate)));
    app.click(cx, "tour-destination");
    app.window(cx, |w, _| {
        assert_eq!(w.find("tour-next").label(), Some("查看选品候选池"))
    });
    app.click(cx, "tour-next");
    assert_eq!(app.step(cx), None);
    app.press(cx, "x");
    cx.update(|cx| assert!(app.shell.read(cx).explore_view.read(cx).pass_open));
    app.press(cx, "escape");
    cx.update(|cx| {
        assert_eq!(app.store.read(cx).active_tab, NavTab::Explore);
        assert_eq!(app.store.read(cx).all_today_products().len(), 1);
        assert_eq!(
            settings.read(cx).rec_count_in.read(cx).value().as_str(),
            "38"
        );
    });
}

#[gpui_kit::test]
fn legacy_and_seerfar_links_open_settings_without_accepting_or_saving(cx: &mut TestAppContext) {
    use crate::state::navigation::SettingsSection;
    use gpui_kit::Focusable;
    let mut state = sample();
    state.can_import = true;
    let app = Fixture::mount(cx, state);
    app.window(cx, |w, _| {
        assert_eq!(w.find("tutorial-direct").label(), Some("查看旧版数据选项"))
    });
    app.click(cx, "tutorial-start");
    app.click(cx, "tour-try");
    app.click(cx, "tour-candidate");
    app.click(cx, "tour-destination");
    app.click(cx, "tour-next");
    app.store.update(cx, |s, cx| {
        assert_eq!(s.active_tab, NavTab::Settings);
        assert_eq!(s.settings_section, SettingsSection::Credentials);
        assert!(s.can_import && !s.credentials[0].configured);
        s.can_import = false;
        s.set_tab(NavTab::Explore);
        cx.notify();
    });
    app.click(cx, "tutorial-next");
    app.window(cx, |w, cx| {
        let settings = app.shell.read(cx).settings_view.read(cx);
        assert!(settings.sf_user_in.read(cx).focus_handle(cx).is_focused(w));
        assert!(!app.store.read(cx).credentials[0].configured);
    });
}

#[gpui_kit::test]
fn read_only_mode_hides_setup_and_drive_confirmation_preempts_the_tutorial(
    cx: &mut TestAppContext,
) {
    use crate::runtime::oauth::DriveConfirmation;
    use ozon_sel_core::service::DriveLock;
    let mut state = sample();
    state.drive.status.lock = DriveLock::Checking;
    let app = Fixture::mount(cx, state);
    app.click(cx, "tutorial-replay");
    app.click(cx, "tour-try");
    app.click(cx, "tour-research");
    app.click(cx, "tour-destination");
    app.window(cx, |w, _| assert!(w.try_find("tour-next").is_none()));
    let (answer, mut result) = tokio::sync::mpsc::channel(1);
    app.store.update(cx, |s, cx| {
        s.drive.confirmation = Some(DriveConfirmation {
            account: "example".into(),
            answer,
        });
        cx.notify();
    });
    assert_eq!(app.step(cx), None);
    assert!(matches!(
        result.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Empty)
    ));
}

#[gpui_kit::test]
fn closing_the_invitation_consumes_it_before_tray_reopen(cx: &mut TestAppContext) {
    let app = Fixture::mount(cx, sample());
    app.window(cx, |w, _| {
        assert!(w.try_find("tutorial-start").is_some());
        w.remove_window();
    });
    let store = app.store.clone();
    drop(app);
    cx.run_until_parked();
    cx.update(|cx| assert!(!store.read(cx).show_invitation()));
    let handle = cx.open_window(size(px(1220.), px(780.)), |window, cx| {
        let view = cx.new(|cx| AppShell::new(store.clone(), window, cx));
        Root::new(view, window, cx)
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("tutorial-start").is_none());
        assert!(window.try_find("tutorial-replay").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn disabled_choices_do_not_advance_and_tab_can_exit(cx: &mut TestAppContext) {
    let app = Fixture::mount(cx, sample());
    app.click(cx, "tutorial-start");
    app.click(cx, "tour-candidate");
    assert_eq!(app.step(cx), Some(Step::Metrics));
    app.press(cx, "tab");
    app.press(cx, "enter");
    assert_eq!(app.step(cx), None);
    app.click(cx, "tutorial-replay");
    app.press(cx, "enter");
    app.press(cx, "enter");
    assert_eq!(app.step(cx), Some(Step::Find(Choice::Candidate)));
    app.press(cx, "enter");
    assert_eq!(app.step(cx), Some(Step::Complete(Choice::Candidate)));
}

#[gpui_kit::test]
fn empty_batches_route_to_their_funnel_or_daily_report(cx: &mut TestAppContext) {
    let mut state = sample();
    let queue = state.queue_mut();
    queue.run_date = Some("2026-12-19".into());
    queue.funnel = Some(serde_json::from_value(json!({"reviewed":20, "selected":0})).unwrap());
    let app = Fixture::mount(cx, state);
    app.click(cx, "tutorial-next");
    cx.update(|cx| assert!(app.shell.read(cx).explore_view.read(cx).funnel_open));
    app.press(cx, "escape");
    cx.update(|cx| assert!(!app.shell.read(cx).explore_view.read(cx).funnel_open));
    app.store.update(cx, |s, cx| {
        s.queue_mut().funnel = None;
        cx.notify();
    });
    app.click(cx, "tutorial-next");
    cx.update(|cx| assert_eq!(app.store.read(cx).active_tab, NavTab::History));
}

#[gpui_kit::test]
fn task_status_opens_the_active_profile_without_switching_assistants(cx: &mut TestAppContext) {
    use crate::state::navigation::SettingsSection;
    use ozon_sel_core::integrations::Assistant;
    let mut state = sample();
    state.invite_pending = false;
    state.credentials[0].configured = true;
    state.assistants = Some(guidance::assistant(Assistant::WorkBuddyIntl));
    state.health = Some(guidance::health());
    let app = Fixture::mount(cx, state);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    settings.update(cx, |s, cx| s.select_assistant(Assistant::Antigravity, cx));
    app.window(cx, |w, _| {
        assert_eq!(w.find("tutorial-next").label(), Some("查看任务状态"))
    });
    app.click(cx, "tutorial-next");
    app.window(cx, |_, cx| {
        let store = app.store.read(cx);
        assert_eq!(store.settings_section, SettingsSection::Wizard);
        assert_eq!(
            store.assistants.as_ref().unwrap().active,
            Assistant::WorkBuddyIntl
        );
        assert_eq!(
            settings.read(cx).wizard_selection,
            Some(Assistant::WorkBuddyIntl)
        );
        assert!(settings.read(cx).wizard_message.is_none());
    });
}
