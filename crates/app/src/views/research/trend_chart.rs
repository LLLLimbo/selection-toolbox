use crate::state::theme::Palette;
use gpui_kit::component::{h_flex, v_flex, StyledExt as _};
use gpui_kit::*;

/// Renders a GPU-accelerated 24-month search demand line + area curve
/// using GPUI `canvas` and `PathBuilder`, matching the original SVG chart.
pub fn render_trend_chart(points: &[(String, f64)], pal: &Palette) -> Div {
    if points.is_empty() {
        return div()
            .w_full()
            .p_4()
            .rounded_xl()
            .bg(pal.pill_bg)
            .text_xs()
            .text_color(pal.text_muted)
            .child("暂无 24 个月搜索曲线数据");
    }

    let max_v = points.iter().map(|(_, v)| *v).fold(1.0_f64, f64::max);
    let min_v = points.iter().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
    let peak = points
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .cloned()
        .unwrap_or_default();
    let trough = points
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .cloned()
        .unwrap_or_default();

    let first_month = points.first().map(|p| p.0.clone()).unwrap_or_default();
    let mid_month = points
        .get(points.len() / 2)
        .map(|p| p.0.clone())
        .unwrap_or_default();
    let last_month = points.last().map(|p| p.0.clone()).unwrap_or_default();

    let values: Vec<f64> = points.iter().map(|(_, v)| *v).collect();
    let stroke_color = pal.accent_blue;
    let fill_color = pal.soft_tint(pal.accent_blue, 0.14);
    let grid_color = pal.border_subtle;
    let dot_peak = pal.accent_emerald;

    let peak_idx = values
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(i, _)| i)
        .unwrap_or(0);

    let y_top = format!("{max_v:.0}k");
    let y_mid = format!("{:.0}k", max_v * 0.5);

    v_flex()
        .w_full()
        .p_3()
        .rounded_xl()
        .bg(pal.pill_bg)
        .gap_1p5()
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .text_size(px(11.5))
                .child(div().text_color(pal.text_muted).child("月搜索量曲线（单位：千次/月）"))
                .child(
                    div()
                        .font_semibold()
                        .text_color(pal.accent_blue)
                        .child(format!(
                            "峰值 {} ({:.1}k) · 谷值 {} ({:.1}k)",
                            peak.0,
                            peak.1,
                            trough.0,
                            if min_v.is_finite() { min_v } else { 0.0 }
                        )),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(132.))
                .gap_2()
                .items_stretch()
                .child(
                    v_flex()
                        .w(px(34.))
                        .h_full()
                        .flex_shrink_0()
                        .py(px(6.))
                        .justify_between()
                        .items_end()
                        .text_size(px(10.))
                        .text_color(pal.text_muted)
                        .child(y_top)
                        .child(y_mid)
                        .child("0k"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(
                            canvas(
                                move |_, _, _| {},
                                move |bounds: Bounds<Pixels>, (), window: &mut Window, _cx: &mut App| {
                                    let pad_x = px(6.);
                                    let pad_y = px(10.);
                                    let w = (bounds.size.width - pad_x * 2.0).max(px(10.));
                                    let h = (bounds.size.height - pad_y * 2.0).max(px(10.));
                                    let left = bounds.origin.x + pad_x;
                                    let top = bounds.origin.y + pad_y;
                                    let bottom = top + h;

                                    // Dashed horizontal gridlines at 0%, 50%, 100%
                                    let dash = px(4.);
                                    let gap = px(4.);
                                    for ratio in [0.0_f32, 0.5, 1.0] {
                                        let y = top + h * (1.0 - ratio);
                                        let mut x = left;
                                        let end_x = left + w;
                                        while x < end_x {
                                            let seg_end = (x + dash).min(end_x);
                                            let mut grid = PathBuilder::stroke(px(1.));
                                            grid.move_to(point(x, y));
                                            grid.line_to(point(seg_end, y));
                                            if let Ok(path) = grid.build() {
                                                window.paint_path(path, grid_color);
                                            }
                                            x = seg_end + gap;
                                        }
                                    }

                                    let n = values.len();
                                    let coords: Vec<Point<Pixels>> = values
                                        .iter()
                                        .enumerate()
                                        .map(|(i, v)| {
                                            let t = if n <= 1 {
                                                0.5
                                            } else {
                                                i as f32 / (n - 1) as f32
                                            };
                                            let x = left + w * t;
                                            let norm = (*v / max_v).clamp(0.0, 1.0) as f32;
                                            let y = top + h * (1.0 - norm);
                                            point(x, y)
                                        })
                                        .collect();

                                    if coords.len() >= 2 {
                                        // Soft area fill under curve
                                        let mut area = PathBuilder::fill();
                                        area.move_to(point(coords[0].x, bottom));
                                        for pt in &coords {
                                            area.line_to(*pt);
                                        }
                                        if let Some(last) = coords.last() {
                                            area.line_to(point(last.x, bottom));
                                        }
                                        area.close();
                                        if let Ok(path) = area.build() {
                                            window.paint_path(path, fill_color);
                                        }

                                        // Curve stroke
                                        let mut stroke = PathBuilder::stroke(px(2.2));
                                        stroke.move_to(coords[0]);
                                        for pt in coords.iter().skip(1) {
                                            stroke.line_to(*pt);
                                        }
                                        if let Ok(path) = stroke.build() {
                                            window.paint_path(path, stroke_color);
                                        }
                                    }

                                    // Highlight peak (emerald) and latest (blue) dots
                                    for (idx, col) in [
                                        (peak_idx, dot_peak),
                                        (coords.len().saturating_sub(1), stroke_color),
                                    ] {
                                        if let Some(pt) = coords.get(idx) {
                                            window.paint_quad(
                                                fill(
                                                    Bounds::new(
                                                        point(pt.x - px(4.), pt.y - px(4.)),
                                                        size(px(8.), px(8.)),
                                                    ),
                                                    col,
                                                )
                                                .corner_radii(px(4.)),
                                            );
                                        }
                                    }
                                },
                            )
                            .size_full(),
                        ),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .pl(px(42.))
                .pr(px(6.))
                .justify_between()
                .text_size(px(10.5))
                .text_color(pal.text_muted)
                .child(first_month)
                .child(mid_month)
                .child(last_month),
        )
}
