use crate::state::theme::Palette;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::*;
use ozon_sel_core::models::{ExploreCardItem, RecRunSummary, RunOutcome};

// A successful scoped run may legitimately finish below its target. Conversely,
// a failed watchlist refresh can make a run partial even when all slots are filled.
pub fn run_outcome(run: &RecRunSummary, pal: &Palette) -> Option<AnyElement> {
    recorded_outcome(
        &run.status,
        run.actual_count,
        run.requested,
        run.outcome.as_ref(),
        pal,
    )
}

pub fn recorded_outcome(
    status: &str,
    actual: i64,
    requested: i64,
    outcome: Option<&RunOutcome>,
    pal: &Palette,
) -> Option<AnyElement> {
    let (prefix, color) = match status {
        "partial" => ("部分完成 · ", pal.accent_amber),
        "failed" => ("选品失败 · ", pal.accent_red),
        _ if outcome.is_some() || actual < requested => ("", pal.text_secondary),
        _ => return None,
    };
    let label = if let Some(o) = outcome {
        let mut text = format!("{prefix}{}", o.summary(actual, requested));
        if status != "ok" {
            if let Some(message) = &o.message {
                text.push_str(&format!(" · {message}"));
            }
        }
        text
    } else {
        format!("{prefix}推荐 {actual} 款 · 目标 {requested} 款")
    };
    Some(
        div()
            .id("run-outcome")
            .test_support()
            .aria_label(label.clone())
            .text_color(color)
            .font_medium()
            .text_size(px(11.5))
            .child(label)
            .into_any_element(),
    )
}

pub fn reentry(item: &ExploreCardItem, pal: &Palette) -> Option<AnyElement> {
    let text = item.resurfaced_reason.as_deref()?.trim();
    if text.is_empty() {
        return None;
    }
    Some(
        div()
            .id(SharedString::from(format!("reentry-{}", item.sku)))
            .test_support()
            .aria_label(text.to_owned())
            .text_size(px(11.5))
            .font_medium()
            .text_color(pal.accent_emerald)
            .child(text.to_owned())
            .into_any_element(),
    )
}

pub fn restore_hint(pal: &Palette) -> Div {
    div()
        .text_xs()
        .text_color(pal.text_secondary)
        .child("如需改选，请先在「已淘汰」中恢复选品")
}
