use super::{guidance, sample, AppStore, Fixture};
use chrono::{Datelike, Days, Months, NaiveDate, Utc};
use gpui_kit::{px, test::TestWindowExt, SharedString, TestAppContext};
use ozon_sel_core::service::{selection_date, SelectionArchive, SelectionBatch};

fn pool() -> (AppStore, NaiveDate) {
    let mut store = sample();
    let today = selection_date(Utc::now(), &store.settings.timezone).unwrap();
    let mut history = SelectionArchive::default();
    let queue = store.queue_mut();
    queue.run_date = Some(today.to_string());
    queue.requested = 2;
    let products = [
        ("标签打印机", 0, None),
        ("车载保温杯", 0, Some("watch")),
        ("蓝牙耳机", 1, None),
        ("标签打印机", 2, None),
        ("阅读灯", 6, Some("candidate")),
        ("户外背包", 7, None),
        ("折叠收纳箱", 9, None),
        ("电脑支架", 10, None),
        ("旅行水壶", 15, None),
    ];
    for (name, age, decision) in products {
        let mut card = guidance::product();
        let day = today - Days::new(age);
        card.run_date = Some(day);
        card.product_key = name.into();
        card.title_zh = Some(name.into());
        card.current_decision = decision.map(str::to_owned);
        card.is_watchlisted = decision == Some("watch");
        card.tier = "main".to_owned();
        if age == 0 {
            queue.items.push(card.clone());
            queue.all_items.push(card);
        } else {
            history.cards.push(card);
            history.batches.insert(
                day,
                SelectionBatch {
                    status: "ok".into(),
                    outcome: None,
                    requested: 1,
                    count: 1,
                    notes: vec![],
                    rejected_hot: vec![],
                    funnel: Some(serde_json::from_value(serde_json::json!({"selected":1})).unwrap()),
                },
            );
        }
    }
    history.index_cards(&queue.all_items);
    store.archive = history.into();
    (store, today)
}

fn check_counts(app: &Fixture, cx: &mut TestAppContext, total: usize, pending: usize) {
    app.window(cx, |w, _| {
        assert_eq!(w.find("nav-Explore").label(), Some("选品候选池 (6)"));
        assert_eq!(
            w.find("selection-pending").label(),
            Some(format!("{pending} 件待处理").as_str())
        );
        assert_eq!(
            w.find("mode-list").label(),
            Some(format!("全览清单 ({total})").as_str())
        );
        assert!(w.find("selection-pending").bounds().left() > w.find("date-picker").bounds().right());
    });
}

#[gpui_kit::test]
fn default_list_paging_presets_cards_and_single_report_follow_the_chosen_range(cx: &mut TestAppContext) {
    let (store, today) = pool();
    let yesterday = today.pred_opt().unwrap();
    let app = Fixture::mount(cx, store);
    check_counts(&app, cx, 8, 6);
    app.window(cx, |w, _| {
        assert_eq!(w.find("selection-title").label(), Some("选品候选池"));
        assert_eq!(w.find("list-count").label(), Some("第 1–8 件，共 8 件"));
        assert_eq!(
            w.find("explore-row-0").label(),
            Some(format!("标签打印机 · {today} · 未处理").as_str())
        );
    });
    app.click(cx, "list-next");
    app.window(cx, |w, _| {
        assert_eq!(w.find("list-count").label(), Some("第 1–8 件，共 8 件"))
    });
    app.click(cx, "date-week");
    check_counts(&app, cx, 4, 2);
    app.window(cx, |w, _| {
        assert_eq!(w.find("list-count").label(), Some("第 1–4 件，共 4 件"))
    });
    app.click(cx, "date-today");
    check_counts(&app, cx, 2, 1);
    app.click(cx, "mode-card");
    app.window(cx, |w, _| {
        assert_eq!(
            w.find("card-date").label(),
            Some(format!("选品日期 {today}").as_str())
        );
        assert_eq!(w.find("card-position").label(), Some("第 1 / 1 张"));
    });
    app.click(cx, "toggle-show-all-cards");
    app.press(cx, "right");
    app.window(cx, |w, _| {
        assert_eq!(w.find("card-position").label(), Some("第 2 / 2 张"))
    });
    app.click(cx, "date-yesterday");
    check_counts(&app, cx, 1, 1);
    app.window(cx, |w, _| {
        assert_eq!(w.find("card-position").label(), Some("第 1 / 1 张"));
        assert_eq!(
            w.find("card-date").label(),
            Some(format!("选品日期 {yesterday}").as_str())
        );
        assert_eq!(
            w.find("explore-export-html").label(),
            Some(format!("{yesterday} 期导出网页版").as_str())
        );
    });
    app.click(cx, "explore-open-funnel");
    cx.update(|cx| assert!(app.shell.read(cx).explore_view.read(cx).funnel_open));
    app.press(cx, "escape");
    app.click(cx, "mode-list");
    check_counts(&app, cx, 1, 1);
    app.window(cx, |w, _| {
        assert_eq!(
            w.find("explore-row-0").label(),
            Some(format!("蓝牙耳机 · {yesterday} · 未处理").as_str())
        )
    });
    app.click(cx, "date-all");
    check_counts(&app, cx, 8, 6);
}

#[gpui_kit::test]
fn calendar_allows_an_older_recommendation_and_no_result_without_setup(cx: &mut TestAppContext) {
    let (store, today) = pool();
    let app = Fixture::mount(cx, store);
    let older = today - Days::new(2);
    app.click(cx, "date-picker");
    app.window(cx, |w, _| {
        let popup = w.find("selection-calendar").bounds();
        assert!(popup.left() >= px(0.) && popup.right() <= w.viewport_size().width);
        assert!(popup.bottom() <= w.viewport_size().height);
        let current = SharedString::from(format!("day-{today}"));
        assert_eq!(
            w.find(current).label(),
            Some(format!("{today}，有候选品").as_str())
        );
    });
    app.click(cx, "month-next");
    app.window(cx, |w, _| {
        assert!(w.try_find(SharedString::from(format!("day-{today}"))).is_some())
    });
    let tomorrow = today.succ_opt().unwrap();
    if tomorrow.month() == today.month() {
        app.window(cx, |w, cx| {
            w.click(SharedString::from(format!("day-{tomorrow}")), cx)
        });
        app.window(cx, |w, _| assert!(w.try_find("selection-calendar").is_some()));
        check_counts(&app, cx, 8, 6);
    }
    if older.month() != today.month() {
        app.click(cx, "month-prev");
    }
    app.window(cx, |w, cx| {
        w.click(SharedString::from(format!("day-{older}")), cx)
    });
    check_counts(&app, cx, 1, 1);
    app.window(cx, |w, _| {
        assert_eq!(w.find("date-picker").label(), Some(older.to_string().as_str()));
        assert_eq!(
            w.find("explore-row-0").label(),
            Some(format!("标签打印机 · {older} · 未处理").as_str())
        );
    });
    app.click(cx, "date-picker");
    app.click(cx, "month-prev");
    let empty = older.with_day(1).unwrap() - Months::new(1);
    app.window(cx, |w, cx| {
        w.click(SharedString::from(format!("day-{empty}")), cx)
    });
    check_counts(&app, cx, 0, 0);
    app.window(cx, |w, _| {
        assert!(w.find("date-empty").visible());
        for id in [
            "tutorial-next",
            "explore-export-html",
            "explore-row-0",
            "card-date",
        ] {
            assert!(w.try_find(id).is_none(), "{id}");
        }
    });
    app.click(cx, "date-reset");
    check_counts(&app, cx, 8, 6);
    app.click(cx, "date-picker");
    app.press(cx, "escape");
    app.window(cx, |w, _| assert!(w.try_find("selection-calendar").is_none()));
    app.click(cx, "date-picker");
    app.click(cx, "date-picker");
    app.window(cx, |w, _| assert!(w.try_find("selection-calendar").is_none()));
    app.click(cx, "date-picker");
    app.click(cx, "selection-title");
    app.window(cx, |w, _| assert!(w.try_find("selection-calendar").is_none()));
    app.click(cx, "date-picker");
    app.click(cx, "date-today");
    app.window(cx, |w, _| assert!(w.try_find("selection-calendar").is_none()));
    check_counts(&app, cx, 2, 1);
}

#[gpui_kit::test]
fn copying_respects_dates_and_an_empty_copy_leaves_the_clipboard_intact(cx: &mut TestAppContext) {
    let (store, today) = pool();
    let app = Fixture::mount(cx, store);
    let clipboard = |cx: &TestAppContext| cx.read_from_clipboard().unwrap().text().unwrap();
    app.click(cx, "list-copy-cand");
    let all = clipboard(cx);
    assert!(all.contains("全部日期"));
    assert!(all.contains(&format!("车载保温杯｜选品日期 {today}")));
    assert!(all.contains(&format!("阅读灯｜选品日期 {}", today - Days::new(6))));
    assert!(!all.contains("蓝牙耳机"));
    app.click(cx, "date-today");
    app.click(cx, "list-copy-cand");
    let selected = clipboard(cx);
    assert!(selected.contains("车载保温杯"));
    assert!(!selected.contains("阅读灯"));
    app.click(cx, "date-yesterday");
    app.click(cx, "list-copy-cand");
    assert_eq!(clipboard(cx), selected);
}

#[gpui_kit::test]
fn clearing_an_empty_tier_keeps_the_chosen_day(cx: &mut TestAppContext) {
    let (store, _) = pool();
    let app = Fixture::mount_at(cx, store, 960., 620.);
    app.click(cx, "date-yesterday");
    app.click(cx, "list-options");
    app.click(cx, "tier-filter-early");
    app.click(cx, "list-options");
    app.window(cx, |w, _| {
        assert!(w.try_find("date-empty").is_none());
        assert_eq!(w.find("list-count").label(), Some("共 0 件"));
    });
    app.click(cx, "tier-reset");
    check_counts(&app, cx, 1, 1);
    app.window(cx, |w, _| {
        assert_eq!(w.find("list-count").label(), Some("第 1–1 件，共 1 件"));
        assert!(w.find("explore-row-0").label().unwrap().contains("蓝牙耳机"));
    });
}

#[gpui_kit::test]
fn deep_link_clears_an_incompatible_filter_and_does_not_lose_processed_products(cx: &mut TestAppContext) {
    let (store, today) = pool();
    let app = Fixture::mount_at(cx, store, 1220., 780.);
    app.click(cx, "date-today");
    app.store.update(cx, |s, cx| {
        s.jump_to_product("标签打印机".into());
        cx.notify();
    });
    check_counts(&app, cx, 2, 1);
    app.store.update(cx, |s, cx| {
        s.jump_to_product("阅读灯".into());
        cx.notify();
    });
    check_counts(&app, cx, 8, 6);
    app.window(cx, |w, _| {
        assert_eq!(
            w.find("card-date").label(),
            Some(format!("选品日期 {}", today - Days::new(6)).as_str())
        );
        assert_eq!(w.find("card-position").label(), Some("第 4 / 8 张"));
    });
}
