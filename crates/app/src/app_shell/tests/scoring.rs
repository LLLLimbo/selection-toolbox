use super::{sample, Fixture, NavTab};
use gpui_kit::{point, test::TestWindowExt, TestAppContext};
use ozon_sel_core::scoring::{ScoreWeights, ScoringConfig, ScoringMode};

fn replace_percentage(app: &Fixture, cx: &mut TestAppContext, value: &str) {
    app.click(cx, "weight-input-2");
    app.press(
        cx,
        if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        },
    );
    app.press(cx, "backspace");
    if !value.is_empty() {
        app.window(cx, |w, cx| w.input(value, cx));
    }
}

#[gpui_kit::test]
fn slider_drag_matches_direct_input_at_minimum_width(cx: &mut TestAppContext) {
    let mut state = sample();
    state.set_tab(NavTab::Settings);
    state.settings.scoring.mode = ScoringMode::Custom;
    let app = Fixture::mount(cx, state);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    app.scroll_to_setting(cx, "weight-slider-2");
    app.window(cx, |w, cx| {
        let bounds = w.find("weight-slider-2").bounds();
        let center = bounds.center();
        w.drag(
            point(center.x + bounds.size.width * 0.3, center.y),
            center,
            cx,
        );
    });
    let dragged = cx.update(|cx| settings.read(cx).draft.scoring.weights);
    assert_eq!(dragged, ScoreWeights::default().adjusted(2, 50).unwrap());
    app.click(cx, "scoring-reset");
    replace_percentage(&app, cx, "50");
    assert_eq!(
        cx.update(|cx| settings.read(cx).draft.scoring.weights),
        dragged
    );
}

#[gpui_kit::test]
fn editing_scoring_weights_keeps_the_draft_separate_and_validates_input(cx: &mut TestAppContext) {
    let mut state = sample();
    state.set_tab(NavTab::Settings);
    let app = Fixture::mount_at(cx, state, 960., 1350.);
    let settings = cx.update(|cx| app.shell.read(cx).settings_view.clone());
    let draft = |cx: &mut TestAppContext| cx.update(|cx| settings.read(cx).draft.scoring);
    app.click(cx, "weight-slider-2");
    assert_eq!(draft(cx), ScoringConfig::default());
    app.click(cx, "scoring-custom");
    app.click(cx, "weight-slider-2");
    assert_eq!(draft(cx).weights.comp, 50);
    assert!(draft(cx).weights.is_valid());
    app.click(cx, "scoring-reset");
    assert_eq!(draft(cx).weights, ScoreWeights::default());
    assert_eq!(draft(cx).mode, ScoringMode::Custom);
    replace_percentage(&app, cx, "3");
    app.window(cx, |w, cx| w.input("0", cx));
    let edited = draft(cx);
    assert_eq!(edited.weights.values(), [13, 13, 30, 18, 13, 9, 4]);
    app.window(cx, |w, _| {
        assert_eq!(w.find("scoring-total").label(), Some("合计 100%"))
    });
    app.click(cx, "scoring-default");
    assert_eq!(draft(cx).for_selection(), ScoringConfig::default());
    app.click(cx, "scoring-custom");
    assert_eq!(draft(cx), edited);
    for invalid in ["", "101", "1.5"] {
        replace_percentage(&app, cx, invalid);
        app.window(cx, |w, _| {
            assert_eq!(w.find("scoring-total").label(), Some("合计 —"))
        });
        settings.update(cx, |v, cx| v.save_draft_settings(cx));
        cx.update(|cx| assert!(app.store.read(cx).toast.is_some()));
        app.click(cx, "scoring-reset");
    }
    cx.update(|cx| {
        assert_eq!(
            app.store.read(cx).settings.scoring,
            ScoringConfig::default()
        )
    });
}
