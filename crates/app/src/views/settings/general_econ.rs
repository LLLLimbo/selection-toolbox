use crate::state::theme::Palette;
use crate::views::settings::selection_prefs::render_selection_preferences_panel;
use crate::views::settings::SettingsView;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const INSIGHT_CYCLE_PRESETS: [(i64, &str); 5] = [
    (1, "每天"),
    (3, "每 3 天"),
    (7, "每周（默认）"),
    (14, "每两周"),
    (30, "每月"),
];

pub fn render_general_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let draft = &view.draft;

    v_flex()
        .w_full()
        .max_w(px(640.))
        .mx_auto()
        .gap_5()
        .child(h_flex().items_center().justify_between()
            .child(div().text_size(px(18.)).font_semibold().child("常规与推荐参数"))
            .child(crate::onboarding::replay(&view.store, &view.tutorial_entry, pal)))
        .child(
            pal.card()
                .p_5()
                .gap_4()
                .child(
                    h_flex().gap_4()
                        .child(num_field("每日推荐条数 N（5–100）", &view.rec_count_in, pal))
                        .child(num_field("观察池超时提醒（天）", &view.watch_remind_in, pal)),
                )
                .child(
                    h_flex().gap_4()
                        .child(num_field("历史推荐去重天数（1–365）", &view.recommendation_days_in, pal))
                        .child(num_field("提前复推月销增幅（%，1–500）", &view.recommendation_growth_in, pal)),
                )
                .child(div().text_xs().text_color(pal.text_secondary)
                    .child("未处理商品在去重期内，月销比上次入选时增长达到设定比例才可再次参选。设置从下次运行生效。"))
                .child(
                    h_flex().gap_4().items_end()
                        .child(num_field("侵权关键词屏蔽天数（1–365）", &view.pass_cooldown_in, pal))
                        .child(div().flex_1().text_xs().text_color(pal.text_secondary)
                            .child("标记「不感兴趣」后永久排除，可在「已淘汰」中手动恢复。")),
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex().justify_between().items_center().flex_wrap().gap_2()
                                .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child("市场大盘分析报告周期（天，1–90）"))
                                .child(h_flex().gap_1p5().flex_wrap().children(INSIGHT_CYCLE_PRESETS.into_iter().map(|(days, lbl)| {
                                    let active = draft.insight_interval_days == days;
                                    div()
                                        .id(SharedString::from(format!("ins-preset-{days}")))
                                        .px_2p5().py_0p5().rounded_full().text_size(px(11.5)).cursor_pointer()
                                        .bg(if active { pal.accent_blue } else { pal.pill_bg })
                                        .text_color(if active { rgb(0xffffff).into() } else { pal.text_secondary })
                                        .border_1().border_color(if active { gpui_kit::transparent_black() } else { pal.border_subtle })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.set_insight_interval_preset(days, window, cx);
                                        }))
                                        .child(lbl)
                                }))),
                        )
                        .child(Input::new(&view.insight_interval_in))
                        .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(
                            "距离上次生成达到设定天数后，下次自动选品将附带生成最新市场大盘分析报告。",
                        )),
                )
                .child(
                    h_flex()
                        .id("toggle-cred-confirm")
                        .pt_3().border_t_1().border_color(pal.border_subtle)
                        .justify_between().items_center().text_size(px(13.)).cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.draft.confirm_credential_dispatch = !this.draft.confirm_credential_dispatch;
                            cx.notify();
                        }))
                        .child("自动选品登录 Seerfar 前弹窗确认（无人值守请保持关闭）")
                        .child(
                            div().w(px(16.)).h(px(16.)).rounded_sm().border_1()
                                .border_color(if draft.confirm_credential_dispatch { pal.accent_blue } else { pal.border_subtle })
                                .bg(if draft.confirm_credential_dispatch { pal.accent_blue } else { gpui_kit::transparent_black() })
                                .flex().items_center().justify_center()
                                .when(draft.confirm_credential_dispatch, |el| el.child(Icon::new(IconName::Check).size(px(11.)).text_color(rgb(0xffffff)))),
                        ),
                )
                .child(
                    h_flex().child(
                        div()
                            .id("save-general-btn")
                            .px_5().py_2().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                            .text_size(px(13.)).font_semibold().cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .on_click(cx.listener(|this, _, _, cx| this.save_draft_settings(cx)))
                            .child("保存设置"),
                    ),
                ),
        )
        .child(view.scoring_panel(pal, cx))
        .child(render_selection_preferences_panel(view, pal, cx))
}

pub fn render_economics_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let econ = &view.draft.economics;

    v_flex()
        .w_full()
        .max_w(px(640.))
        .mx_auto()
        .gap_5()
        .child(div().text_size(px(18.)).font_semibold().child("汇率、佣金与物流测算参数"))
        .child(
            pal.card()
                .p_5()
                .gap_4()
                .child(
                    h_flex().gap_4()
                        .child(num_field("汇率（₽ / ¥）", &view.fx_in, pal))
                        .child(num_field("默认广告推广占比（%）", &view.ads_pct_in, pal)),
                )
                .child(
                    h_flex().gap_4()
                        .child(num_field("目标净利率（%）", &view.target_margin_in, pal))
                        .child(num_field("收款换汇费率（%）", &view.payout_fx_in, pal)),
                )
                .child(
                    v_flex()
                        .pt_3().border_t_1().border_color(pal.border_subtle).gap_2()
                        .child(
                            h_flex().justify_between().items_center()
                                .child(div().text_xs().font_semibold().child("跨境物流 4 档费率（500 g 与 1,500 ₽ 为核心临界线）"))
                                .child(
                                    div()
                                        .id("restore-default-logistics")
                                        .text_size(px(11.5)).font_medium().text_color(pal.accent_blue).cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| this.restore_default_logistics(cx)))
                                        .child("恢复官方 4 档默认（含 Budget 档）"),
                                ),
                        )
                        .children(econ.logistics_groups.iter().map(|g| {
                            h_flex()
                                .justify_between().items_center().px_3().py_2p5().rounded_xl().bg(pal.pill_bg).text_xs()
                                .child(div().w(px(110.)).font_semibold().child(g.name.clone()))
                                .child(div().w(px(90.)).child(format!("≤{:.0} g", g.max_weight_g)))
                                .child(div().w(px(110.)).child(format!("基础 ¥{:.2}", g.base_cny)))
                                .child(div().flex_1().text_color(pal.text_secondary).child(format!("¥{:.4} / g", g.per_g_cny)))
                        })),
                )
                .child(
                    h_flex().child(
                        div()
                            .id("save-econ-btn")
                            .px_5().py_2().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                            .text_size(px(13.)).font_semibold().cursor_pointer()
                            .hover(|s| s.opacity(0.88))
                            .on_click(cx.listener(|this, _, _, cx| this.save_draft_settings(cx)))
                            .child("保存测算参数"),
                    ),
                ),
        )
}

fn num_field(label: &'static str, input: &Entity<InputState>, pal: &Palette) -> Div {
    v_flex()
        .flex_1()
        .gap_1p5()
        .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(label))
        .child(Input::new(input))
}
