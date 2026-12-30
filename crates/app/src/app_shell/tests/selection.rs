use super::{guidance, sample, Fixture, NavTab};
use crate::state::selection::scope_label;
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
    app.scroll_to_setting(cx, "ch-0-0");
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
    let queue = state.queue_mut();
    queue.run_date = Some("2026-12-23".into());
    queue.requested = 10;
    let mut watched = guidance::product();
    watched.is_watchlisted = true;
    queue.items.push(watched);
    assert!(state.all_today_products().is_empty());
    let app = Fixture::mount(cx, state);
    app.click(cx, "mode-card");
    app.window(cx, |window, _| {
        assert!(window.try_find("tutorial-next").is_none())
    });
    app.click(cx, "mode-list");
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
    let queue = state.queue_mut();
    let date = "2026-12-23".to_string();
    queue.run_date = Some(date.clone());
    queue.requested = 30;
    queue.all_items = vec![guidance::product(); 4];
    queue.items = vec![guidance::product(); 8];
    state.runs.push(RecRunSummary {
        run_id: "test-run".into(),
        run_date: date,
        outcome: None,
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

#[gpui_kit::test]
fn daily_scope_and_reentry_remain_visible_when_changing_views(cx: &mut TestAppContext) {
    use ozon_sel_core::models::{CategoryOutcome, RunOutcome};
    let mut state = sample();
    let queue = state.queue_mut();
    let day = ozon_sel_core::service::selection_date(chrono::Utc::now(), "Asia/Shanghai").unwrap();
    queue.run_date = Some(day.to_string());
    queue.requested = 5;
    let outcome = RunOutcome {
        message: None,
        scope_selected: 5,
        added_count: 5,
        limited_by_daily_cap: 0,
        categories: vec![CategoryOutcome {
            id: "pet-products".into(),
            name_zh: "宠物用品".into(),
            selected: 5,
            requested: 5,
            blocked: false,
        }],
    };
    queue.outcome = Some(outcome.clone());
    let text = "复推 · 上次 2026-01-01 · 月销 1,000 → 1,500 件（+50%）";
    for i in 1..=13 {
        let mut item = guidance::product();
        item.current_decision = None;
        item.run_date = Some(day);
        item.sku = i.to_string();
        item.product_key = format!("ozon:{i}");
        item.tier = "main".into();
        if i == 1 {
            item.resurfaced_reason = Some(text.into());
        }
        queue.all_items.push(item.clone());
        queue.items.push(item);
    }
    state.runs.push(RecRunSummary {
        run_id: "this-run".into(),
        run_date: day.to_string(),
        outcome: Some(outcome),
        requested: 5,
        actual_count: 13,
        skill_version: "test".into(),
        status: "ok".into(),
        has_insight: false,
        insight_headline: None,
        tier_counts: Default::default(),
        decided_count: 0,
        researched_count: 0,
        created_at: String::new(),
    });
    let app = Fixture::mount_at(cx, state, 1080., 880.);
    let label = "今日累计 13 款 · 宠物用品 5/5 款 · 本轮新增 5 款";
    for id in ["mode-list", "mode-card", "mode-list"] {
        app.click(cx, id);
        app.window(cx, |w, _| {
            assert_eq!(w.find("run-outcome").label(), Some(label));
            assert_eq!(w.find("reentry-1").label(), Some(text));
            assert!(w.find("reentry-1").visible());
        });
    }
    app.store.update(cx, |store, cx| {
        store.settings.rec_count = 15;
        store.set_tab(NavTab::History);
        cx.notify();
    });
    app.window(cx, |w, _| {
        assert_eq!(w.find("run-outcome").label(), Some(label))
    });
}

#[gpui_kit::test]
fn dedup_settings_keep_the_ip_period_independent(cx: &mut TestAppContext) {
    let mut state = sample();
    state.settings.resurface_sales_growth_pct = 85.;
    state.set_tab(NavTab::Settings);
    let app = Fixture::mount_at(cx, state, 960., 1120.);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    app.window(cx, |w, cx| {
        settings.update(cx, |view, cx| {
            for (field, value) in [
                (&view.recommendation_days_in, "15"),
                (&view.recommendation_growth_in, "55"),
                (&view.pass_cooldown_in, "70"),
            ] {
                field.update(cx, |i, cx| i.set_value(value, w, cx));
            }
            view.save_draft_settings(cx);
            assert_eq!(view.draft.recommendation_cooldown_days, 15);
            assert_eq!(view.draft.recommendation_growth_pct, 55);
            assert_eq!(view.draft.pass_cooldown_days, 70);
            assert_eq!(view.draft.resurface_sales_growth_pct, 85.);
        });
    });
}

#[gpui_kit::test]
fn page_search_and_restore_a_product_beyond_the_first_200(cx: &mut TestAppContext) {
    use crate::runtime::{
        background::{self, GlobalRuntime},
        tokio_bridge::TokioBridge,
    };
    use crate::state::store::GlobalAppStore;
    use ozon_sel_core::{
        credentials::MemorySecretStore,
        db::Database,
        integrations::Connectors,
        service::{AppService, DriveStatus},
        workspace::Owner,
    };
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    // A real Tokio worker wakes the test dispatcher when each database query completes.
    cx.background_executor.allow_parking();
    let bridge = TokioBridge::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let owner = Owner::from_subject("https://test.invalid", "test-pool").unwrap();
    let connectors = Arc::new(Connectors::load(&owner, secrets.clone()).unwrap());
    let (svc, first) = bridge.handle().block_on(async {
        let db = Database::open_in_memory().await.unwrap();
        sqlx::raw_sql(
            "WITH RECURSIVE n(x) AS (SELECT 10001 UNION ALL SELECT x+1 FROM n WHERE x<10201)
             INSERT INTO products(product_key,sku,title_ru,first_seen_at,updated_at)
                 SELECT 'ozon:'||x,x,'title','now','now' FROM n;
             INSERT INTO decisions(decision_id,product_key,action,reason_code,decided_at)
                 SELECT sku,product_key,'pass','competition','2026-01-01' FROM products ORDER BY sku;
             INSERT INTO rec_runs(run_id,run_date,requested,actual_count,skill_version,created_at,updated_at)
                 VALUES ('a','2026-01-01',1,1,'2','now','now');
             INSERT INTO recommendations(run_id,run_date,product_key,rank,tier,total_score,scores_json,created_at)
                 VALUES ('a','2026-01-01','ozon:10001',1,'main',4,'{}','now');"
        ).execute(db.pool()).await.unwrap();
        let svc = AppService::new(db, secrets, None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));
        let first = svc.passed_page("", 0, 50).await.unwrap();
        (svc, first)
    });
    let mut state = sample();
    state.set_tab(NavTab::Pools);
    state.passed_total = first.total;
    state.passed_pool = first.items;
    let app = Fixture::mount_at(cx, state, 1150., 840.);
    let (restore, _rx) = tokio::sync::mpsc::channel(1);
    let rt = background::workspace(
        svc.clone(),
        temp.path().to_owned(),
        owner,
        connectors,
        false,
        restore,
    );
    svc.set_drive_status(DriveStatus::default());
    cx.update(|cx| {
        cx.set_global(GlobalRuntime(rt));
        cx.set_global(bridge.for_session(svc.session()));
        cx.set_global(GlobalAppStore(app.store.clone()));
    });
    let until =
        |step: &str, cx: &mut TestAppContext, condition: &dyn Fn(&mut TestAppContext) -> bool| {
            let start = Instant::now();
            loop {
                cx.run_until_parked();
                if condition(cx) {
                    return;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "timed out at {step} with state {:?}",
                    cx.update(|cx| {
                        let s = app.store.read(cx);
                        (
                            s.passed_total,
                            s.archive.pending,
                            s.snapshot_revision,
                            s.toast.as_ref().map(|t| t.message.clone()),
                        )
                    })
                );
                std::thread::yield_now();
            }
        };
    let found = |cx: &mut TestAppContext, sku: &str| {
        app.window(cx, |window, _| {
            window
                .try_find("restore-0")
                .is_some_and(|e| e.label() == Some(format!("恢复选品 · SKU {sku}").as_str()))
        })
    };
    assert!(found(cx, "10201"));
    app.click(cx, "passed-next");
    until("next page", cx, &|cx| found(cx, "10151"));
    app.click(cx, "passed-search");
    app.window(cx, |window, cx| window.input("10001", cx));
    until("search 10001", cx, &|cx| found(cx, "10001"));
    app.click(cx, "restore-0");
    until("restore", cx, &|cx| {
        cx.update(|cx| {
            let s = app.store.read(cx);
            s.passed_total == 200 && s.archive.pending == 1
        })
    });
    until("refresh", cx, &|cx| {
        app.window(cx, |w, _| {
            w.try_find("restore-0").is_none()
                && w.try_find("passed-page")
                    .is_some_and(|el| el.label() == Some("共 0 款 · 第 1 / 1 页"))
        })
    });
    assert_eq!(
        bridge
            .handle()
            .block_on(svc.list_rec_runs(10))
            .unwrap()
            .len(),
        1
    );
    bridge.handle().block_on(svc.db().close());
}
