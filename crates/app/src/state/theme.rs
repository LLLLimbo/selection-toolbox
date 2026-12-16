use gpui_kit::component::{h_flex, StyledExt as _};
use gpui_kit::*;
use std::time::Duration;

/// Exact semantic design tokens faithfully ported from original `src/styles/theme.css`
/// for authentic L0/L1/L2 frosted-glass layering over OS Blurred (Acrylic / Vibrancy).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub shell_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub card_bg: Hsla,
    pub sheet_bg: Hsla,
    pub media_bg: Hsla,
    pub solid_bg: Hsla,
    pub pill_bg: Hsla,
    pub pill_hover: Hsla,
    pub pill_active: Hsla,
    pub bar_track: Hsla,
    pub border_subtle: Hsla,
    pub border_glass: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent_blue: Hsla,
    pub accent_emerald: Hsla,
    pub accent_amber: Hsla,
    pub accent_red: Hsla,
}

impl Palette {
    pub fn for_mode(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                shell_bg: rgba(0x141a2566).into(),     // rgba(20, 26, 37, 0.40) lets Acrylic glass shine
                sidebar_bg: rgba(0x141a2573).into(),   // rgba(20, 26, 37, 0.45)
                card_bg: rgba(0x1c2330bf).into(),      // rgba(28, 35, 48, 0.75)
                sheet_bg: rgba(0x1c2330eb).into(),     // rgba(28, 35, 48, 0.92)
                media_bg: rgb(0x1c2432).into(),
                solid_bg: rgb(0x1c2432).into(),
                pill_bg: rgba(0xffffff12).into(),      // rgba(255, 255, 255, 0.07)
                pill_hover: rgba(0xffffff1e).into(),   // rgba(255, 255, 255, 0.12)
                pill_active: rgba(0xffffff24).into(),  // rgba(255, 255, 255, 0.14)
                bar_track: rgba(0xffffff1a).into(),    // rgba(255, 255, 255, 0.10)
                border_subtle: rgba(0xffffff14).into(),// rgba(255, 255, 255, 0.08)
                border_glass: rgba(0xffffff1f).into(), // rgba(255, 255, 255, 0.12)
                text_primary: rgb(0xf1f5f9).into(),
                text_secondary: rgb(0xb4c0d0).into(),
                text_muted: rgb(0x8a97ab).into(),
                accent_blue: rgb(0x3b82f6).into(),
                accent_emerald: rgb(0x10b981).into(),
                accent_amber: rgb(0xf59e0b).into(),
                accent_red: rgb(0xef4444).into(),
            }
        } else {
            Self {
                is_dark: false,
                shell_bg: rgba(0xffffff59).into(),     // rgba(255, 255, 255, 0.35) lets Acrylic glass shine
                sidebar_bg: rgba(0xffffff66).into(),   // rgba(255, 255, 255, 0.40)
                card_bg: rgba(0xffffffbd).into(),      // rgba(255, 255, 255, 0.74)
                sheet_bg: rgba(0xffffffe0).into(),     // rgba(255, 255, 255, 0.88)
                media_bg: rgb(0xf6f8fb).into(),
                solid_bg: rgb(0xffffff).into(),
                pill_bg: rgba(0x0f172a0d).into(),      // rgba(15, 23, 42, 0.05)
                pill_hover: rgba(0x0f172a17).into(),   // rgba(15, 23, 42, 0.09)
                pill_active: rgba(0xfffffff0).into(),  // rgba(255, 255, 255, 0.94)
                bar_track: rgba(0x0f172a14).into(),    // rgba(15, 23, 42, 0.08)
                border_subtle: rgba(0x0f172a14).into(),// rgba(15, 23, 42, 0.08)
                border_glass: rgba(0xffffffc7).into(), // rgba(255, 255, 255, 0.78)
                text_primary: rgb(0x111827).into(),
                text_secondary: rgb(0x4b5563).into(),
                text_muted: rgb(0x6b7280).into(),
                accent_blue: rgb(0x3b82f6).into(),
                accent_emerald: rgb(0x10b981).into(),
                accent_amber: rgb(0xf59e0b).into(),
                accent_red: rgb(0xef4444).into(),
            }
        }
    }

    pub fn glass_shadows(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![
                BoxShadow {
                    color: rgba(0x0000008c).into(),
                    offset: point(px(0.), px(18.)),
                    blur_radius: px(42.),
                    spread_radius: px(-12.),
                    inset: false,
                },
                BoxShadow {
                    color: rgba(0xffffff1a).into(),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(0.),
                    spread_radius: px(0.),
                    inset: true,
                },
            ]
        } else {
            vec![
                BoxShadow {
                    color: rgba(0x0f172a1f).into(),
                    offset: point(px(0.), px(16.)),
                    blur_radius: px(40.),
                    spread_radius: px(-14.),
                    inset: false,
                },
                BoxShadow {
                    color: rgba(0x0f172a0d).into(),
                    offset: point(px(0.), px(2.)),
                    blur_radius: px(8.),
                    spread_radius: px(-2.),
                    inset: false,
                },
                BoxShadow {
                    color: rgba(0xffffffcc).into(),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(0.),
                    spread_radius: px(0.),
                    inset: true,
                },
            ]
        }
    }

    pub fn pill_shadow(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: if self.is_dark {
                rgba(0x00000040).into()
            } else {
                rgba(0x0f172a12).into()
            },
            offset: point(px(0.), px(2.)),
            blur_radius: px(8.),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    /// Standard `.glass-l2` elevated frosted card surface.
    pub fn card(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .rounded_2xl()
            .bg(self.card_bg)
            .border_1()
            .border_color(self.border_glass)
            .shadow(self.glass_shadows())
    }

    /// Hero `.glass-l2` focal card (3xl corners matching Explore card).
    pub fn focal_card(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .rounded_3xl()
            .bg(self.card_bg)
            .border_1()
            .border_color(self.border_glass)
            .shadow(self.glass_shadows())
    }

    /// Floating `.glass-sheet` drawer / modal / popover surface.
    pub fn sheet(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .rounded_2xl()
            .bg(self.sheet_bg)
            .border_1()
            .border_color(self.border_glass)
            .shadow(self.glass_shadows())
    }

    /// Soft dual-tone ambient glow backdrop behind translucent shell (matches `--bg-canvas`).
    pub fn ambient_backdrop(&self) -> Div {
        let (top_left, bottom_right, diag_a, diag_b) = if self.is_dark {
            (
                rgba(0x3872b438),
                rgba(0x1078602c),
                rgba(0x0d121b2e),
                rgba(0x11182424),
            )
        } else {
            (
                rgba(0xa7d2ff4d),
                rgba(0xbae6d645),
                rgba(0xedf2f833),
                rgba(0xe9eef526),
            )
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(linear_gradient(
                135.0,
                linear_color_stop(diag_a, 0.0),
                linear_color_stop(diag_b, 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(-140.))
                    .left(px(-80.))
                    .w(px(560.))
                    .h(px(560.))
                    .rounded_full()
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(top_left, 0.0),
                        linear_color_stop(rgba(0x00000000), 1.0),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-160.))
                    .right(px(-100.))
                    .w(px(580.))
                    .h(px(580.))
                    .rounded_full()
                    .bg(linear_gradient(
                        315.0,
                        linear_color_stop(bottom_right, 0.0),
                        linear_color_stop(rgba(0x00000000), 1.0),
                    )),
            )
    }

    /// Soft tinted semantic badge pill.
    pub fn badge(&self, color: Hsla, text: impl Into<SharedString>) -> Div {
        h_flex()
            .items_center()
            .gap_1()
            .px_2p5()
            .py_0p5()
            .rounded_full()
            .bg(self.soft_tint(color, 0.14))
            .text_color(color)
            .text_size(px(11.5))
            .font_semibold()
            .child(text.into())
    }

    /// Tactile keyboard shortcut keycap matching original `.kbd` styling.
    pub fn kbd_cap(&self, label: &'static str) -> Div {
        div()
            .px_1p5()
            .py_0p5()
            .rounded(px(5.))
            .bg(self.card_bg)
            .border_1()
            .border_color(self.border_subtle)
            .text_color(self.text_muted)
            .text_size(px(10.5))
            .font_medium()
            .child(label)
    }

    pub fn soft_tint(&self, color: Hsla, alpha: f32) -> Hsla {
        let mut c = color;
        c.a = alpha;
        c
    }
}

/// Damped deceleration easing closely matching `cubic-bezier(0.22, 1, 0.36, 1)`.
pub fn damped_ease(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv * inv
}

/// Smooth `cardIn` entrance animation (220ms fade + subtle 6px rise).
pub fn animate_card_in(el: Div, id: impl Into<ElementId>) -> AnimationElement<Div> {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(220)).with_easing(damped_ease),
        |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 6.0)),
    )
}

/// Smooth right-edge drawer slide-in animation (220ms fade + slide from right).
pub fn animate_drawer_in(el: Div, id: impl Into<ElementId>) -> AnimationElement<Div> {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(220)).with_easing(damped_ease),
        |el, delta| el.opacity(delta).mr(px(-(1.0 - delta) * 24.0)),
    )
}

/// Smooth modal / popover fade + subtle lift animation (180ms).
pub fn animate_modal_in(el: Div, id: impl Into<ElementId>) -> AnimationElement<Div> {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(180)).with_easing(damped_ease),
        |el, delta| el.opacity(delta).mt(px((1.0 - delta) * 8.0)),
    )
}

/// Smooth bottom toast slide-up animation (200ms).
pub fn animate_toast_in(el: Div, id: impl Into<ElementId>) -> AnimationElement<Div> {
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(200)).with_easing(damped_ease),
        |el, delta| el.opacity(delta).mb(px(-(1.0 - delta) * 10.0)),
    )
}

pub fn format_rub(v: Option<f64>) -> String {
    match v {
        Some(n) if n.is_finite() => format!("{} ₽", format_comma(n.round() as i64)),
        _ => "—".into(),
    }
}

pub fn format_cny(v: Option<f64>) -> String {
    match v {
        Some(n) if n.is_finite() => format!("¥{:.1}", n),
        _ => "—".into(),
    }
}

pub fn format_pct(v: Option<f64>) -> String {
    match v {
        Some(n) if n.is_finite() => format!("{:.1}%", n),
        _ => "—".into(),
    }
}

pub fn format_int(v: Option<i64>) -> String {
    match v {
        Some(n) => format_comma(n),
        None => "—".into(),
    }
}

pub fn format_comma(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        out.push('-');
    }
    out.chars().rev().collect()
}

pub fn format_insight_cycle_label(days: i64) -> String {
    match days {
        1 => "每天".into(),
        3 => "每 3 天".into(),
        7 => "每周".into(),
        14 => "每两周".into(),
        30 => "每月".into(),
        n if n > 1 => format!("每 {n} 天"),
        _ => "每周".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{format_comma, format_insight_cycle_label, format_rub};

    #[::core::prelude::v1::test]
    fn formats_numbers_cleanly() {
        assert_eq!(format_comma(1234567), "1,234,567");
        assert_eq!(format_comma(-4500), "-4,500");
        assert_eq!(format_rub(Some(1590.4)), "1,590 ₽");
        assert_eq!(format_insight_cycle_label(7), "每周");
        assert_eq!(format_insight_cycle_label(10), "每 10 天");
    }
}
