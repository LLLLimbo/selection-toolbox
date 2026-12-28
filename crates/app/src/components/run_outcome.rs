use crate::state::theme::Palette;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::*;
use ozon_sel_core::models::RecRunSummary;

// A successful scoped run may legitimately finish below its target. Conversely,
// a failed watchlist refresh can make a run partial even when all slots are filled.
pub fn run_outcome(run: &RecRunSummary, pal: &Palette) -> Option<AnyElement> {
    recorded_outcome(&run.status, run.actual_count, run.requested, pal)
}

pub fn recorded_outcome(status: &str, actual: i64, requested: i64, pal: &Palette) -> Option<AnyElement> {
    let (prefix, color) = match status {
        "partial" => ("部分完成 · ", pal.accent_amber),
        "failed" => ("选品失败 · ", pal.accent_red),
        _ if actual < requested => ("", pal.text_secondary),
        _ => return None,
    };
    let label = format!("{prefix}推荐 {actual} 款 · 目标 {requested} 款");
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
