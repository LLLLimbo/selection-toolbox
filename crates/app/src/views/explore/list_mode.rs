use crate::components::product_drawer::{decision_label, tier_label};
use crate::components::product_image::{render_product_thumb, resolve_product_image};
use crate::state::theme::{format_cny, format_int, format_pct, format_rub, Palette};
use crate::views::explore::{ExploreQueueView, ListSort};
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;

pub fn sort_and_filter_items(
    items: &[ExploreCardItem],
    tier_filter: &str,
    sort: ListSort,
) -> Vec<ExploreCardItem> {
    let mut out: Vec<ExploreCardItem> = if tier_filter == "all" {
        items.to_vec()
    } else {
        items.iter().filter(|x| x.tier == tier_filter).cloned().collect()
    };

    match sort {
        ListSort::Rank => {}
        ListSort::Score => out.sort_by(|a, b| b.total_score.total_cmp(&a.total_score)),
        ListSort::Ceiling => out.sort_by(|a, b| {
            b.purchase_ceiling_cny
                .unwrap_or(-9999.0)
                .total_cmp(&a.purchase_ceiling_cny.unwrap_or(-9999.0))
        }),
        ListSort::Sales => out.sort_by_key(|x| std::cmp::Reverse(x.sales_30d.unwrap_or(0))),
        ListSort::Price => out.sort_by(|a, b| {
            a.price_rub
                .unwrap_or(999999.0)
                .total_cmp(&b.price_rub.unwrap_or(999999.0))
        }),
    }
    out
}

pub fn render_list_mode(
    all_items: &[ExploreCardItem],
    tier_filter: &str,
    sort: ListSort,
    pal: &Palette,
    cx: &mut Context<ExploreQueueView>,
) -> Div {
    let items = sort_and_filter_items(all_items, tier_filter, sort);

    let tiers = [
        ("all", format!("全部 ({})", all_items.len())),
        ("main", format!("主推 ({})", all_items.iter().filter(|x| x.tier == "main").count())),
        ("early", format!("提前布局 ({})", all_items.iter().filter(|x| x.tier == "early").count())),
        ("secondary", format!("次推 ({})", all_items.iter().filter(|x| x.tier == "secondary").count())),
        ("watch", format!("观察 ({})", all_items.iter().filter(|x| x.tier == "watch").count())),
    ];
    let sorts = [
        (ListSort::Rank, "默认推荐顺序"),
        (ListSort::Score, "综合评分高 → 低"),
        (ListSort::Ceiling, "采购上限高 → 低"),
        (ListSort::Sales, "30天销量高 → 低"),
        (ListSort::Price, "售价低 → 高"),
    ];

    v_flex()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .gap_3()
        // Filter & Sort Toolbar
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .gap_3()
                .flex_wrap()
                .flex_shrink_0()
                .child(h_flex().gap_1p5().flex_wrap().children(tiers.into_iter().map(|(id, lbl)| {
                    let active = tier_filter == id;
                    let id_s = id.to_string();
                    div()
                        .id(SharedString::from(format!("tier-filter-{id}")))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .text_xs()
                        .font_medium()
                        .cursor_pointer()
                        .bg(if active { pal.accent_blue } else { pal.pill_bg })
                        .text_color(if active { rgb(0xffffff).into() } else { pal.text_secondary })
                        .when(!active, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.tier_filter = id_s.clone();
                            cx.notify();
                        }))
                        .child(lbl)
                })))
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .flex_wrap()
                        .child(div().text_xs().text_color(pal.text_muted).child("排序："))
                        .children(sorts.into_iter().map(|(s, lbl)| {
                            let active = sort == s;
                            div()
                                .id(SharedString::from(format!("list-sort-{s:?}")))
                                .px_2()
                                .py_1()
                                .rounded_lg()
                                .text_xs()
                                .cursor_pointer()
                                .bg(if active { pal.pill_active } else { pal.pill_bg })
                                .text_color(if active { pal.text_primary } else { pal.text_secondary })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.list_sort = s;
                                    cx.notify();
                                }))
                                .child(lbl)
                        }))
                        .child(
                            h_flex()
                                .id("list-copy-cand")
                                .gap_1().items_center().px_3().py_1().rounded_lg()
                                .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                .text_xs().text_color(pal.text_primary).cursor_pointer()
                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                .on_click(cx.listener(|this, _, _, cx| this.copy_candidate_list(cx)))
                                .child(Icon::new(IconName::Copy).size(px(12.)))
                                .child("复制候选清单"),
                        ),
                ),
        )
        // Scrollable Glass Table
        .child(
            pal.card()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    h_flex()
                        .w_full()
                        .px_3()
                        .py_2p5()
                        .border_b_1()
                        .border_color(pal.border_subtle)
                        .text_size(px(12.))
                        .font_medium()
                        .text_color(pal.text_muted)
                        .flex_shrink_0()
                        .child(div().flex_1().min_w_0().pr_3().child("商品"))
                        .child(div().w(px(108.)).flex_shrink_0().pr_2().child("档位 / 评分"))
                        .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().child("售价"))
                        .child(h_flex().w(px(92.)).flex_shrink_0().justify_end().pr_3().child("30天销量"))
                        .child(h_flex().w(px(62.)).flex_shrink_0().justify_end().pr_3().child("退货率"))
                        .child(h_flex().w(px(76.)).flex_shrink_0().justify_end().pr_3().child("采购上限"))
                        .child(div().w(px(126.)).flex_shrink_0().pr_2().child("决策状态"))
                        .child(h_flex().w(px(136.)).flex_shrink_0().justify_end().child("快速操作")),
                )
                .child(
                    div()
                        .id("explore-list-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .child(v_flex().children(items.into_iter().enumerate().map(|(idx, item)| {
                            let thumb_path = resolve_product_image(
                                item.cached_images.first().map(String::as_str),
                                item.image_urls.first().map(String::as_str),
                                cx,
                            );
                            let title = item
                                .title_zh
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&item.title_ru)
                                .to_string();
                            let sub = item
                                .core_keyword
                                .as_ref()
                                .map(|k| k.ru.clone())
                                .unwrap_or_else(|| item.sku.clone());
                            let ret = item.core_keyword.as_ref().and_then(|k| k.return_rate_pct);
                            let item_drawer = item.clone();
                            let pk_res = item.product_key.clone();
                            let pk_cand = item.product_key.clone();
                            let pk_watch = item.product_key.clone();
                            let pk_rep = item.product_key.clone();
                            let (t_bg, t_fg) = match item.tier.as_str() {
                                "main" => (pal.soft_tint(pal.accent_emerald, 0.14), pal.accent_emerald),
                                "early" => (pal.soft_tint(pal.accent_blue, 0.14), pal.accent_blue),
                                _ => (pal.pill_bg, pal.text_secondary),
                            };

                            h_flex()
                                .id(SharedString::from(format!("explore-row-{idx}")))
                                .px_3()
                                .py_2p5()
                                .items_center()
                                .border_b_1()
                                .border_color(pal.border_subtle)
                                .text_size(px(12.5))
                                .cursor_pointer()
                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.drawer_item = Some(item_drawer.clone());
                                    cx.notify();
                                }))
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_2p5()
                                        .pr_3()
                                        .items_center()
                                        .child(render_product_thumb(thumb_path, px(40.), px(40.), ObjectFit::Cover, pal))
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .child(div().font_medium().truncate().child(title))
                                                .child(div().text_size(px(11.)).text_color(pal.text_muted).truncate().child(sub)),
                                        ),
                                )
                                .child(
                                    h_flex().w(px(108.)).flex_shrink_0().items_center().pr_2().child(
                                        div().px_2().py_0p5().rounded_full().bg(t_bg).text_color(t_fg)
                                            .text_size(px(11.)).font_semibold()
                                            .child(format!("{} · {:.1}", tier_label(&item.tier), item.total_score)),
                                    ),
                                )
                                .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().child(format_rub(item.price_rub)))
                                .child(
                                    h_flex().w(px(92.)).flex_shrink_0().justify_end().gap_1().items_center().pr_3()
                                        .child(div().font_medium().child(format_int(item.sales_30d)))
                                        .when_some(item.sales_growth_pct, |el, g| {
                                            el.child(div().text_size(px(10.5)).text_color(pal.accent_emerald).child(format!("+{g:.0}%")))
                                        }),
                                )
                                .child(h_flex().w(px(62.)).flex_shrink_0().justify_end().pr_3().child(format_pct(ret)))
                                .child(
                                    h_flex()
                                        .w(px(76.))
                                        .flex_shrink_0()
                                        .justify_end()
                                        .pr_3()
                                        .font_bold()
                                        .text_color(if item.purchase_ceiling_cny.unwrap_or(0.0) > 0.0 {
                                            pal.accent_emerald
                                        } else {
                                            pal.accent_red
                                        })
                                        .child(format_cny(item.purchase_ceiling_cny)),
                                )
                                .child(
                                    h_flex()
                                        .w(px(126.))
                                        .flex_shrink_0()
                                        .gap_1()
                                        .items_center()
                                        .flex_wrap()
                                        .pr_2()
                                        .child(if let Some(d) = item.current_decision.as_deref() {
                                            div().px_2().py_0p5().rounded_full().bg(pal.pill_bg).text_size(px(11.)).text_color(pal.text_secondary).child(decision_label(d).to_string())
                                        } else {
                                            div().text_size(px(11.)).text_color(pal.text_muted).child("待决策")
                                        })
                                        .when(item.has_research_report, |el| {
                                            let lbl = item.latest_verdict_label.clone().unwrap_or_else(|| "看报告".into());
                                            el.child(
                                                div()
                                                    .id(SharedString::from(format!("lrep-{idx}")))
                                                    .px_1p5().py_0p5().rounded_full()
                                                    .bg(pal.soft_tint(pal.accent_emerald, 0.14))
                                                    .text_color(pal.accent_emerald).text_size(px(10.5)).font_semibold().cursor_pointer()
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.store.update(cx, |s, cx| { s.jump_to_research(Some(pk_rep.clone())); cx.notify(); });
                                                    }))
                                                    .child(lbl),
                                            )
                                        }),
                                )
                                .child(
                                    h_flex()
                                        .w(px(136.))
                                        .flex_shrink_0()
                                        .justify_end()
                                        .gap_1()
                                        .items_center()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .child(quick_op(format!("lr-{idx}"), "深调", pal.soft_tint(pal.accent_blue, 0.12), pal.accent_blue, cx.listener(move |this, _, _, cx| {
                                            this.decide_for_key(pk_res.clone(), "research", None, None, "已加入深度调研", cx);
                                        })))
                                        .child(quick_op(format!("lc-{idx}"), "候选", pal.soft_tint(pal.accent_emerald, 0.12), pal.accent_emerald, cx.listener(move |this, _, _, cx| {
                                            this.decide_for_key(pk_cand.clone(), "candidate", None, None, "已加入候选池", cx);
                                        })))
                                        .child(quick_op(format!("lw-{idx}"), "观察", pal.pill_bg, pal.text_secondary, cx.listener(move |this, _, _, cx| {
                                            this.decide_for_key(pk_watch.clone(), "watch", None, None, "已加入观察池", cx);
                                        }))),
                                )
                        }))),
                ),
        )
}

fn quick_op(
    id: String,
    label: &'static str,
    bg: Hsla,
    fg: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .px_2()
        .py_1()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.))
        .font_medium()
        .cursor_pointer()
        .hover(|s| s.opacity(0.82))
        .on_click(on_click)
        .child(label)
}
