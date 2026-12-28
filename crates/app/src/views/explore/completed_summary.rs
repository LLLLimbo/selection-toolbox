use crate::state::navigation::NavTab;
use crate::state::theme::{animate_card_in, format_cny, format_rub, Palette};
use crate::views::explore::{ExploreQueueView, ViewMode};
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;

const SUMMARY_LIMIT: usize = 12;

pub fn render_completed_summary(
    all_items: &[&ExploreCardItem],
    run_date: Option<&str>,
    pal: &Palette,
    cx: &mut Context<ExploreQueueView>,
) -> Div {
    let cand_res: Vec<_> = all_items
        .iter()
        .filter(|x| matches!(x.current_decision.as_deref(), Some("candidate" | "research")))
        .copied()
        .collect();
    let watched: Vec<_> = all_items
        .iter()
        .filter(|x| x.current_decision.as_deref() == Some("watch"))
        .copied()
        .collect();
    let passed: Vec<_> = all_items
        .iter()
        .filter(|x| x.current_decision.as_deref() == Some("pass"))
        .copied()
        .collect();

    let total = all_items.len();
    let rd = run_date.map(str::to_string);

    let cols: [(&str, Vec<&ExploreCardItem>, Hsla); 3] = [
        ("候选 / 深度调研", cand_res, pal.accent_emerald),
        ("观察池", watched, pal.accent_amber),
        ("已淘汰 / 跳过", passed, pal.text_muted),
    ];

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .id("explore-done-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .py_4()
                .child(animate_card_in(
            v_flex()
                .w_full()
                .max_w(px(960.))
                .mx_auto()
                .gap_4()
                .pb_6()
                .child(
                    pal.card()
                        .p_6()
                        .gap_3()
                        .child(div().text_size(px(20.)).font_bold().child(format!(
                            "所选日期的 {total} 件候选品已全部处理"
                        )))
                        .child(div().text_size(px(13.)).text_color(pal.text_secondary).child(
                            "可回看所有商品，或复制候选、深度调研和观察中的商品清单。",
                        ))
                        .child(
                            h_flex()
                                .gap_2p5()
                                .flex_wrap()
                                .pt_1()
                                .child(
                                    h_flex()
                                        .id("done-copy-cand")
                                        .gap_1p5().items_center().px_4().py_2().rounded_xl()
                                        .bg(pal.accent_emerald).text_color(rgb(0xffffff)).text_size(px(13.)).font_semibold().cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| this.copy_candidate_list(cx)))
                                        .child(Icon::new(IconName::Copy).size(px(14.)))
                                        .child("一键复制候选清单（发采购微信/飞书）"),
                                )
                                .when_some(rd, |el, d| {
                                    el.child(
                                        h_flex()
                                            .id("done-export-html")
                                            .gap_1p5().items_center().px_4().py_2().rounded_xl()
                                            .bg(pal.accent_blue).text_color(rgb(0xffffff)).text_size(px(13.)).font_semibold().cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| this.export_html(d.clone(), cx)))
                                            .child(Icon::new(IconName::Download).size(px(14.)))
                                            .child("导出离线网页版日报"),
                                    )
                                })
                                .child(
                                    h_flex()
                                        .id("done-review-all")
                                        .gap_1p5().items_center().px_3p5().py_2().rounded_xl()
                                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_size(px(12.5)).cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_all_in_card_mode = true;
                                            this.card_idx = 0;
                                            cx.notify();
                                        }))
                                        .child(Icon::new(IconName::RotateCcw).size(px(13.)))
                                        .child(format!("回看全部 {total} 张卡片")),
                                )
                                .child(
                                    h_flex()
                                        .id("done-go-pools")
                                        .gap_1p5().items_center().px_3p5().py_2().rounded_xl()
                                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_size(px(12.5)).cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.store.update(cx, |s, cx| { s.set_tab(NavTab::Pools); cx.notify(); });
                                        }))
                                        .child(Icon::new(IconName::Sparkles).size(px(13.)))
                                        .child("前往选品池"),
                                )
                                .child(
                                    h_flex()
                                        .id("done-go-history")
                                        .gap_1p5().items_center().px_3p5().py_2().rounded_xl()
                                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_size(px(12.5)).cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.store.update(cx, |s, cx| { s.set_tab(NavTab::History); cx.notify(); });
                                        }))
                                        .child(Icon::new(IconName::Archive).size(px(13.)))
                                        .child("查看历史报告"),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap_3p5()
                        .items_start()
                        .children(cols.into_iter().enumerate().map(|(ci, (title, list, color))| {
                            let has_more = list.len() > SUMMARY_LIMIT;
                            pal.card()
                                .flex_1()
                                .min_w_0()
                                .p_4()
                                .gap_2p5()
                                .child(div().text_size(px(13.5)).font_bold().text_color(color).child(format!(
                                    "{title}（{}）",
                                    list.len()
                                )))
                                .child(if list.is_empty() {
                                    div().text_xs().text_color(pal.text_muted).child("暂无商品").into_any_element()
                                } else {
                                    v_flex()
                                        .gap_1p5()
                                        .children(list.into_iter().take(SUMMARY_LIMIT).enumerate().map(|(pi, p)| {
                                            let name = p.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&p.title_ru).to_string();
                                            let sub = format!("{} · 上限 {}", format_rub(p.price_rub), format_cny(p.purchase_ceiling_cny));
                                            let p_draw = p.clone();
                                            v_flex()
                                                .id(SharedString::from(format!("done-it-{ci}-{pi}")))
                                                .px_3().py_2().rounded_xl().bg(pal.pill_bg).cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.drawer_item = Some(p_draw.clone());
                                                    cx.notify();
                                                }))
                                                .child(div().text_xs().font_medium().truncate().child(name))
                                                .child(div().text_size(px(11.)).text_color(pal.text_muted).child(sub))
                                        }))
                                        .when(has_more, |el| el.child(
                                            div()
                                                .id(SharedString::from(format!("done-all-{ci}")))
                                                .text_xs().text_color(pal.accent_blue).cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.view_mode = ViewMode::List;
                                                    this.tier_filter = "all".into();
                                                    this.list_page = 0;
                                                    cx.notify();
                                                }))
                                                .child("在全览清单查看所有商品")
                                        ))
                                        .into_any_element()
                                })
                        })),
                ),
            "explore-completed-anim",
        )),
        )
}
