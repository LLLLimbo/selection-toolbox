use crate::state::theme::Palette;
use crate::views::settings::target_category::{render_target_category_body, MIN_QUOTA};
use crate::views::settings::SettingsView;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputState, Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::category_scope::MAX_CUSTOM_PREFERENCES_CHARS;
use ozon_sel_core::models::TargetCategoryRule;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct SelectionPrefPreset {
    pub icon: IconName,
    pub label: &'static str,
    pub text: &'static str,
}

pub const SELECTION_PREF_PRESETS: [SelectionPrefPreset; 6] = [
    SelectionPrefPreset {
        icon: IconName::Package,
        label: "优先轻小件（≤ 500 g，走 Extra Small 低运费档）",
        text: "优先轻小件（单件打包重量 ≤ 500 g，尽量落入 Extra Small 物流档以降低头程运费）。",
    },
    SelectionPrefPreset {
        icon: IconName::TrendingUp,
        label: "聚焦中高客单价蓝海（1,500–4,000 ₽）",
        text: "聚焦中高客单价（1,500–4,000 ₽），避开 700 ₽ 以下低价内卷红海。",
    },
    SelectionPrefPreset {
        icon: IconName::TriangleAlert,
        label: "严控售后与敏感品（排除服装鞋靴、易碎、带电/液体）",
        text: "严格规避服装鞋靴、易碎玻璃陶瓷以及纯电/液体/磁铁等高退货或物流敏感品，优先退货率 ≤ 15% 的标品。",
    },
    SelectionPrefPreset {
        icon: IconName::Sparkles,
        label: "侧重全年常青刚需（规避短周期节日与强季节品）",
        text: "优先选择全年可售的常青刚需与高频复购品，规避窗口期短的节日品和强季节品。",
    },
    SelectionPrefPreset {
        icon: IconName::Compass,
        label: "优先低竞争细分蓝海（头部集中度低、新链接易起量）",
        text: "优先寻找低竞争细分蓝海（头部集中度 ≤ 35%、新链接少评论即可起量、非大牌垄断）。",
    },
    SelectionPrefPreset {
        icon: IconName::Layers,
        label: "优先多件装或组合套装（提升客单与毛利空间）",
        text: "优先可做多件装、耗材套装或配件组合的商品，以摊薄跨境物流成本并提升毛利率。",
    },
];

pub fn has_preference_preset(current: &str, preset: &str) -> bool {
    let target = preset.trim();
    if target.is_empty() {
        return false;
    }
    current.lines().any(|line| line.trim() == target)
}

pub fn toggle_preference_preset(current: &str, preset: &str) -> String {
    let target = preset.trim();
    if target.is_empty() {
        return current.to_string();
    }
    let normalized = current.replace("\r\n", "\n").replace('\r', "\n");
    if has_preference_preset(&normalized, target) {
        normalized
            .lines()
            .filter(|line| line.trim() != target)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string()
    } else {
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            target.to_string()
        } else {
            format!("{trimmed}\n{target}")
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_selection_preferences_panel(
    enabled: bool,
    categories: &[TargetCategoryRule],
    default_rec_count: i64,
    expanded: bool,
    expanded_roots: &HashMap<String, bool>,
    search_input: &Entity<InputState>,
    limit_hint: Option<&str>,
    custom_prefs_input: &Entity<TextareaState>,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let total_quota: i64 = categories.iter().map(|c| c.quota.max(MIN_QUOTA)).sum();
    let active_scope = enabled && !categories.is_empty();
    let custom_text = custom_prefs_input.read(cx).value().to_string();
    let custom_trimmed = custom_text.trim();
    let has_custom = !custom_trimmed.is_empty();
    let char_count = custom_trimmed.chars().count();
    let any_active = active_scope || has_custom;

    let badge_label = match (active_scope, has_custom) {
        (true, true) => format!("已限定 {} 个类目（共 {} 款）· 已设其他偏好", categories.len(), total_quota),
        (true, false) => format!("已限定 {} 个类目 · 目标共 {} 款", categories.len(), total_quota),
        (false, true) => format!("全类目（默认每日 {default_rec_count} 款）· 已设其他偏好"),
        (false, false) => format!("默认全类目（每日 {default_rec_count} 款）· 未设额外偏好"),
    };

    pal.card()
        .overflow_hidden()
        .child(
            h_flex()
                .id("cat-panel-expand")
                .px_5()
                .py_3p5()
                .justify_between()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .hover({
                    let h = pal.pill_hover;
                    move |s| s.bg(h)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cat_expanded = !this.cat_expanded;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Icon::new(IconName::Funnel).size(px(15.)).text_color(pal.accent_blue))
                        .child(div().text_size(px(13.5)).font_semibold().child("选品偏好")),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .px_2p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(if any_active {
                                    pal.soft_tint(pal.accent_emerald, 0.14)
                                } else {
                                    pal.pill_bg
                                })
                                .text_color(if any_active {
                                    pal.accent_emerald
                                } else {
                                    pal.text_secondary
                                })
                                .text_size(px(11.5))
                                .font_medium()
                                .child(badge_label),
                        )
                        .child(
                            Icon::new(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(15.))
                            .text_color(pal.text_secondary),
                        ),
                ),
        )
        .when(expanded, |el| {
            el.child(
                v_flex()
                    .px_5()
                    .pb_5()
                    .pt_4()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .gap_5()
                    // Sub-section 1: Whitelisted Ozon Categories
                    .child(render_target_category_body(
                        enabled,
                        categories,
                        expanded_roots,
                        search_input,
                        limit_hint,
                        pal,
                        cx,
                    ))
                    // Sub-section 2: Custom Selection Preferences (Prompt box + vertical preset list)
                    .child(
                        v_flex()
                            .pt_4()
                            .border_t_1()
                            .border_color(pal.border_subtle)
                            .gap_2p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        v_flex()
                                            .gap_0p5()
                                            .child(div().text_size(px(13.)).font_semibold().child("其他选品偏好"))
                                            .child(div().text_xs().text_color(pal.text_secondary).child(
                                                "自由描述价格带、重量、季节、规避品类等偏好，或直接点击下方预置项快速代入。",
                                            )),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .flex_shrink_0()
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(if char_count > MAX_CUSTOM_PREFERENCES_CHARS {
                                                        pal.accent_amber
                                                    } else {
                                                        pal.text_muted
                                                    })
                                                    .child(format!("{char_count} / {MAX_CUSTOM_PREFERENCES_CHARS}")),
                                            )
                                            .when(has_custom, |el| {
                                                el.child(
                                                    div()
                                                        .id("pref-clear-btn")
                                                        .px_2()
                                                        .py_0p5()
                                                        .rounded_md()
                                                        .bg(pal.pill_bg)
                                                        .text_size(px(11.))
                                                        .text_color(pal.text_secondary)
                                                        .cursor_pointer()
                                                        .hover({
                                                            let h = pal.pill_hover;
                                                            move |s| s.bg(h)
                                                        })
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.clear_custom_preferences(window, cx);
                                                        }))
                                                        .child("清空"),
                                                )
                                            }),
                                    ),
                            )
                            // Rounded prompt-style textarea box
                            .child(
                                div()
                                    .w_full()
                                    .rounded_2xl()
                                    .bg(pal.solid_bg)
                                    .border_1()
                                    .border_color(pal.border_glass)
                                    .px_3p5()
                                    .py_2p5()
                                    .child(
                                        Textarea::new(custom_prefs_input)
                                            .appearance(false)
                                            .bordered(false),
                                    ),
                            )
                            // Clean vertical preset suggestion rows below the input box
                            .child(
                                v_flex().gap_0p5().pt_0p5().children(
                                    SELECTION_PREF_PRESETS.into_iter().enumerate().map(|(i, preset)| {
                                        let selected = has_preference_preset(&custom_text, preset.text);
                                        let preset_text = preset.text;
                                        h_flex()
                                            .id(SharedString::from(format!("pref-preset-{i}")))
                                            .w_full()
                                            .items_center()
                                            .justify_between()
                                            .gap_2p5()
                                            .px_3()
                                            .py_2()
                                            .rounded_xl()
                                            .cursor_pointer()
                                            .bg(if selected {
                                                pal.soft_tint(pal.accent_blue, 0.12)
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .hover({
                                                let h = pal.pill_hover;
                                                move |s| s.bg(h)
                                            })
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.toggle_preference_preset(preset_text, window, cx);
                                            }))
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap_2p5()
                                                    .child(
                                                        Icon::new(preset.icon)
                                                            .size(px(15.))
                                                            .text_color(if selected {
                                                                pal.accent_blue
                                                            } else {
                                                                pal.text_muted
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_size(px(12.5))
                                                            .text_color(if selected {
                                                                pal.text_primary
                                                            } else {
                                                                pal.text_secondary
                                                            })
                                                            .child(preset.label),
                                                    ),
                                            )
                                            .when(selected, |el| {
                                                el.child(
                                                    Icon::new(IconName::Check)
                                                        .size(px(13.))
                                                        .text_color(pal.accent_blue),
                                                )
                                            })
                                    }),
                                ),
                            ),
                    )
                    // Unified Save Footer
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .gap_3()
                            .flex_wrap()
                            .child(
                                div()
                                    .id("cat-save-btn")
                                    .px_4()
                                    .py_2()
                                    .rounded_xl()
                                    .bg(pal.accent_blue)
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.88))
                                    .on_click(cx.listener(|this, _, _, cx| this.save_draft_settings(cx)))
                                    .child("保存选品偏好"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(pal.text_muted)
                                    .child("保存后下次自动选品立即生效，无需重启 Antigravity。"),
                            ),
                    ),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{has_preference_preset, toggle_preference_preset, SELECTION_PREF_PRESETS};

    #[::core::prelude::v1::test]
    fn toggling_presets_appends_and_removes_cleanly() {
        let p0 = SELECTION_PREF_PRESETS[0].text;
        let p1 = SELECTION_PREF_PRESETS[1].text;

        let s1 = toggle_preference_preset("", p0);
        assert_eq!(s1, p0);
        assert!(has_preference_preset(&s1, p0));

        let s2 = toggle_preference_preset(&s1, p1);
        assert_eq!(s2, format!("{p0}\n{p1}"));
        assert!(has_preference_preset(&s2, p0));
        assert!(has_preference_preset(&s2, p1));

        // Clicking an already included preset removes only that line
        let s3 = toggle_preference_preset(&s2, p0);
        assert_eq!(s3, p1);
        assert!(!has_preference_preset(&s3, p0));
        assert!(has_preference_preset(&s3, p1));

        // Preserves custom user text alongside presets
        let custom = format!("不要带插头的产品\n{p1}");
        let s4 = toggle_preference_preset(&custom, p1);
        assert_eq!(s4, "不要带插头的产品");
    }
}
