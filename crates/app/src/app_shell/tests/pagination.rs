use super::{guidance, sample, AppStore, Fixture};
use chrono::Utc;
use gpui_kit::{point, px, test::TestWindowExt, ScrollDelta, TestAppContext};
use ozon_sel_core::service::selection_date;

fn products(n: usize) -> AppStore {
    let mut store = sample();
    let today = selection_date(Utc::now(), &store.settings.timezone).unwrap();
    let queue = store.queue_mut();
    queue.run_date = Some(today.to_string());
    queue.funnel = Some(serde_json::from_value(serde_json::json!({"selected":n})).unwrap());
    for i in 1..=n {
        let mut item = guidance::product();
        item.run_date = Some(today);
        item.product_key = format!("item-{i}");
        item.title_zh = Some(format!("商品 {i}"));
        item.current_decision = None;
        item.is_watchlisted = false;
        item.tier = if i % 2 == 1 { "main" } else { "watch" }.into();
        item.total_score = 2. + i as f64 / 10.;
        queue.items.push(item.clone());
        queue.all_items.push(item);
    }
    store
}

fn range(app: &Fixture, cx: &mut TestAppContext, start: usize, end: usize, total: usize) {
    app.window(cx, |w, _| {
        let expected = format!("第 {start}–{end} 件，共 {total} 件");
        assert_eq!(w.find("list-count").label(), Some(expected.as_str()));
        assert!(w.try_find("explore-row-10").is_none());
        let viewport = w.find("selection-scroll").bounds();
        assert_eq!(w.find("explore-row-0").bounds().top(), viewport.top());
        assert!(viewport.bottom() <= w.find("list-count").bounds().top());
    });
}

fn scroll_to_end(app: &Fixture, cx: &mut TestAppContext) {
    app.window(cx, |w, cx| {
        w.scroll(
            "selection-scroll",
            ScrollDelta::Pixels(point(px(0.), px(-1200.))),
            cx,
        );
        let viewport = w.find("selection-scroll").bounds();
        let row = w.find("explore-row-9").bounds();
        assert!(
            row.top() >= viewport.top() && row.bottom() <= viewport.bottom(),
            "{row:?} {viewport:?}"
        );
        let button = w.find("lw-9").bounds();
        assert!(
            button.right() <= viewport.right()
                && button.top() >= row.top()
                && button.bottom() <= row.bottom()
        );
        w.click("lw-9", cx);
    });
    cx.update(|cx| {
        assert!(app
            .shell
            .read(cx)
            .explore_view
            .read(cx)
            .drawer_item
            .is_none())
    });
}

#[gpui_kit::test]
fn ten_rows_per_page_and_keyboard_navigation_at_minimum_size(cx: &mut TestAppContext) {
    let app = Fixture::mount(cx, products(23));
    app.press(cx, "left");
    range(&app, cx, 1, 10, 23);
    scroll_to_end(&app, cx);
    app.press(cx, "right");
    range(&app, cx, 11, 20, 23);
    app.click(cx, "list-options");
    scroll_to_end(&app, cx);
    app.press(cx, "right");
    app.press(cx, "right");
    app.click(cx, "list-next");
    range(&app, cx, 21, 23, 23);
    app.window(cx, |w, _| {
        assert!(w
            .find("explore-row-2")
            .label()
            .unwrap()
            .starts_with("商品 23 ·"));
        assert!(w.try_find("explore-row-3").is_none());
    });
    app.press(cx, "left");
    range(&app, cx, 11, 20, 23);
    app.click(cx, "list-prev");
    range(&app, cx, 1, 10, 23);
    app.click(cx, "list-next");
    range(&app, cx, 11, 20, 23);
}

#[gpui_kit::test]
fn paging_after_filtering_sorting_and_refresh_at_default_size(cx: &mut TestAppContext) {
    let app = Fixture::mount_at(cx, products(23), 1220., 780.);
    scroll_to_end(&app, cx);
    app.click(cx, "list-next");
    range(&app, cx, 11, 20, 23);
    app.click(cx, "list-options");
    scroll_to_end(&app, cx);
    app.click(cx, "tier-filter-main");
    range(&app, cx, 1, 10, 12);
    app.press(cx, "right");
    app.press(cx, "right");
    range(&app, cx, 11, 12, 12);
    app.click(cx, "list-sort-Score");
    range(&app, cx, 1, 10, 12);
    app.window(cx, |w, _| {
        assert!(w
            .find("explore-row-0")
            .label()
            .unwrap()
            .starts_with("商品 23 ·"))
    });
    app.press(cx, "right");
    app.window(cx, |w, _| {
        assert!(w
            .find("explore-row-0")
            .label()
            .unwrap()
            .starts_with("商品 3 ·"))
    });
    app.click(cx, "tier-filter-all");
    range(&app, cx, 1, 10, 23);
    app.press(cx, "right");
    app.click(cx, "date-today");
    range(&app, cx, 1, 10, 23);
    app.press(cx, "right");
    app.press(cx, "right");
    for (total, start) in [(20, 11), (11, 11), (10, 1), (1, 1)] {
        app.store.update(cx, |s, cx| {
            s.queue = products(total).queue;
            cx.notify();
        });
        app.press(cx, "right");
        range(&app, cx, start, total, total);
    }
    app.click(cx, "date-yesterday");
    app.press(cx, "right");
    app.window(cx, |w, _| assert!(w.try_find("list-count").is_none()));
}

#[gpui_kit::test]
fn arrows_only_move_the_active_list_or_card(cx: &mut TestAppContext) {
    let app = Fixture::mount_at(cx, products(23), 1220., 780.);
    app.press(cx, "right");
    range(&app, cx, 11, 20, 23);
    for id in ["date-picker", "explore-row-0", "explore-open-funnel"] {
        app.click(cx, id);
        app.press(cx, "right");
        app.press(cx, "escape");
        range(&app, cx, 11, 20, 23);
        app.press(cx, "left");
        range(&app, cx, 1, 10, 23);
        app.press(cx, "right");
    }
    app.click(cx, "nav-History");
    app.press(cx, "right");
    app.click(cx, "nav-Explore");
    range(&app, cx, 11, 20, 23);
    app.press(cx, "right");
    range(&app, cx, 21, 23, 23);
    app.click(cx, "mode-card");
    app.press(cx, "right");
    app.window(cx, |w, _| {
        assert_eq!(w.find("card-position").label(), Some("第 2 / 23 张"))
    });
    app.press(cx, "x");
    app.click(cx, "pass-reason-other");
    app.window(cx, |w, cx| w.input("test", cx));
    app.press(cx, "left");
    cx.update(|cx| {
        let view = app.shell.read(cx).explore_view.read(cx);
        assert!(view.show_other_input);
        assert_eq!(view.other_input.read(cx).value().as_str(), "test");
    });
    app.window(cx, |w, _| {
        assert_eq!(w.find("card-position").label(), Some("第 2 / 23 张"))
    });
    app.click(cx, "pass-close");
    app.click(cx, "mode-list");
    app.press(cx, "left");
    range(&app, cx, 11, 20, 23);
}
