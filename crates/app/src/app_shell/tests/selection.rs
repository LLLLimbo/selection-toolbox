use super::{guidance, sample, Fixture, NavTab};
use crate::state::selection::scope_label;
use crate::views::explore::ViewMode;
use gpui_kit::{px, test::TestWindowExt, TestAppContext};
use ozon_sel_core::models::RecRunSummary;

#[gpui_kit::test]
fn picking_categories_and_toggling_a_saved_list_on_a_narrow_panel(cx: &mut TestAppContext) {
    let mut state = sample();
    state.set_tab(NavTab::Settings);
    let app = Fixture::mount_at(cx, state, 960., 1240.);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    let search = |cx: &mut TestAppContext, text: &'static str| {
        app.window(cx, |window, cx| {
            settings.update(cx, |view, cx| {
                view.cat_expanded = true;
                view.cat_search_in
                    .update(cx, |field, cx| field.set_value(text, window, cx));
                cx.notify();
            });
        });
    };
    search(cx, "家用照明");
    app.click(cx, "ch-0-0");
    search(cx, "宠物用品");
    app.click(cx, "root-pick-0");
    app.window(cx, |window, cx| {
        let view = settings.read(cx);
        assert_eq!(scope_label(&view.draft), "已限定 2 个类目 · 目标共 10 款");
        assert_eq!(view.draft.target_categories[1].id, "pet-products");
        let toggle = window.find("cat-scope-toggle");
        assert_eq!(toggle.label(), Some("关闭类目限制"));
        let mark = window.find("cat-scope-state").bounds();
        assert!(mark.size.width > px(40.));
        assert!(mark.right() <= toggle.bounds().right());
        assert!(mark.right() < window.viewport_size().width);
    });
    app.click(cx, "cat-scope-toggle");
    app.window(cx, |window, cx| {
        let view = settings.read(cx);
        assert_eq!(scope_label(&view.draft), "全类目 30 款 · 2 个类目未启用");
        assert_eq!(
            window.find("cat-scope-toggle").label(),
            Some("开启类目限制")
        );
    });
    app.click(cx, "cat-scope-toggle");
    cx.update(|cx| {
        assert_eq!(
            scope_label(&settings.read(cx).draft),
            "已限定 2 个类目 · 目标共 10 款"
        );
        assert!(app.store.read(cx).settings.target_categories.is_empty());
    });
}

#[gpui_kit::test]
fn a_zero_result_batch_keeps_watch_cards_out_of_the_recommendation_list(cx: &mut TestAppContext) {
    let mut state = sample();
    let queue = state.queue.as_mut().unwrap();
    queue.run_date = Some("2026-12-23".into());
    queue.requested = 10;
    let mut watched = guidance::product();
    watched.is_watchlisted = true;
    queue.items.push(watched);
    assert!(state.all_today_products().is_empty());
    let app = Fixture::mount(cx, state);
    let explore = cx.update(|cx| app.shell.read(cx).explore_view.clone());
    app.window(cx, |window, _| {
        assert!(window.try_find("tutorial-next").is_none())
    });
    explore.update(cx, |view, cx| {
        view.view_mode = ViewMode::List;
        cx.notify();
    });
    app.window(cx, |window, _| {
        assert_eq!(window.find("tutorial-next").label(), Some("查看历史报告"));
    });
}

#[gpui_kit::test]
fn today_and_history_show_the_recorded_outcome_even_after_preferences_change(
    cx: &mut TestAppContext,
) {
    let mut state = sample();
    state.settings.rec_count = 10;
    let queue = state.queue.as_mut().unwrap();
    let date = "2026-12-23".to_string();
    queue.run_date = Some(date.clone());
    queue.requested = 30;
    queue.all_items = vec![guidance::product(); 4];
    queue.items = vec![guidance::product(); 8];
    state.runs.push(RecRunSummary {
        run_id: "test-run".into(),
        run_date: date,
        requested: 30,
        actual_count: 4,
        skill_version: "test".into(),
        status: "partial".into(),
        has_insight: false,
        insight_headline: None,
        tier_counts: Default::default(),
        decided_count: 0,
        researched_count: 0,
        created_at: String::new(),
    });
    let app = Fixture::mount(cx, state);
    for tab in [NavTab::Explore, NavTab::History] {
        app.store.update(cx, |store, cx| {
            store.set_tab(tab);
            cx.notify();
        });
        app.window(cx, |window, _| {
            let notice = window.find("run-outcome");
            assert_eq!(notice.label(), Some("部分完成 · 推荐 4 款 · 目标 30 款"));
            assert!(notice.visible());
            assert!(notice.bounds().right() <= window.viewport_size().width);
        });
    }
    app.store.update(cx, |store, cx| {
        store.set_tab(NavTab::Explore);
        store.runs[0].status = "ok".into();
        cx.notify();
    });
    app.window(cx, |window, _| {
        assert_eq!(
            window.find("run-outcome").label(),
            Some("推荐 4 款 · 目标 30 款")
        );
    });
    app.store.update(cx, |store, cx| {
        store.runs[0].run_date = "2026-12-22".into();
        cx.notify();
    });
    app.window(cx, |window, _| {
        assert!(window.try_find("run-outcome").is_none())
    });
}
