use crate::components::product_drawer::{decision_label, tier_label};
use crate::components::product_image::{render_product_thumb, resolve_product_image};
use crate::runtime::platform::open_external_url;
use crate::state::theme::{animate_card_in, animate_modal_in, format_cny, format_int, format_pct, format_rub, Palette};
use crate::views::explore::completed_summary::render_completed_summary;
use crate::views::explore::pass_modal::render_pass_reason_popover;
use crate::views::explore::ExploreQueueView;
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;

#[allow(clippy::too_many_arguments)]
pub fn render_card_mode(
    deck: &[&ExploreCardItem],
    all_items: &[&ExploreCardItem],
    run_date: Option<&str>,
    safe_idx: usize,
    img_idx: usize,
    pass_open: bool,
    show_other: bool,
    other_input: &Entity<InputState>,
    pal: &Palette,
    cx: &mut Context<ExploreQueueView>,
) -> Div {
    if let Some(next) = deck.get(safe_idx + 1) {
        let _ = resolve_product_image(
            next.cached_images.first().map(String::as_str),
            next.image_urls.first().map(String::as_str),
            cx,
        );
    }

    let Some(&item) = deck.get(safe_idx) else {
        return render_completed_summary(all_items, run_date, pal, cx);
    };

    let media_count = item.cached_images.len().max(item.image_urls.len()).max(1);
    let safe_img_idx = img_idx.min(media_count.saturating_sub(1));
    let main_img_path = resolve_product_image(
        item.cached_images.get(safe_img_idx).map(String::as_str),
        item.image_urls.get(safe_img_idx).map(String::as_str),
        cx,
    );

    let title = item
        .title_zh
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&item.title_ru)
        .to_string();
    let ozon_url = item
        .ozon_url
        .clone()
        .unwrap_or_else(|| format!("https://www.ozon.ru/product/{}/", item.sku));
    let item_for_drawer = item.clone();
    let passed = item.current_decision.as_deref() == Some("pass");
    let pk_jump_report = item.product_key.clone();
    let tier_bg = match item.tier.as_str() {
        "main" => pal.accent_emerald,
        "early" => pal.accent_blue,
        "secondary" => pal.accent_amber,
        _ => rgb(0x64748b).into(),
    };

    let card = pal
        .focal_card()
        .flex_1()
        .w_full()
        .max_w(px(1060.))
        .min_h(px(280.))
        .max_h(px(540.))
        .overflow_hidden()
        .child(
            h_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_hidden()
                // Left 5/12: Product Image Carousel
                .child(
                    div()
                        .relative()
                        .w(relative(5.0 / 12.0))
                        .self_stretch()
                        .min_h_0()
                        .bg(pal.pill_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .child(if let Some(p) = main_img_path {
                            div()
                                .size_full()
                                .p_4()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(img(p).size_full().object_fit(ObjectFit::Contain))
                                .into_any_element()
                        } else {
                            v_flex()
                                .items_center()
                                .gap_2()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(Icon::new(IconName::ImageOff).size(px(28.)))
                                .child("商品主图暂未加载，可点右上角直达 Ozon 查看")
                                .into_any_element()
                        })
                        // Top-left floating badges
                        .child(
                            h_flex()
                                .absolute()
                                .top_3()
                                .left_3()
                                .right_3()
                                .gap_1p5()
                                .flex_wrap()
                                .child(
                                    div()
                                        .px_2p5()
                                        .py_1()
                                        .rounded_full()
                                        .bg(tier_bg)
                                        .text_color(rgb(0xffffff))
                                        .text_size(px(11.5))
                                        .font_bold()
                                        .child(format!("{} · {:.2} 分", tier_label(&item.tier), item.total_score)),
                                )
                                .when(item.is_watchlisted, |el| {
                                    el.child(
                                        div()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_full()
                                            .bg(pal.soft_tint(pal.accent_amber, 0.92))
                                            .text_color(rgb(0xffffff))
                                            .text_size(px(11.))
                                            .font_semibold()
                                            .child(format!("已持续观察 {} 天", item.watch_days.unwrap_or(0))),
                                    )
                                })
                                .when(item.has_research_report, |el| {
                                    let lbl = item.latest_verdict_label.clone().unwrap_or_else(|| "查看报告".into());
                                    el.child(
                                        div()
                                            .id("card-jump-report")
                                            .px_2p5()
                                            .py_1()
                                            .rounded_full()
                                            .bg(pal.soft_tint(pal.accent_emerald, 0.92))
                                            .text_color(rgb(0xffffff))
                                            .text_size(px(11.))
                                            .font_semibold()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.store.update(cx, |s, cx| {
                                                    s.jump_to_research(Some(pk_jump_report.clone()));
                                                    cx.notify();
                                                });
                                            }))
                                            .child(format!("深调：{lbl} ↗")),
                                    )
                                }),
                        )
                        // Prev / Next image arrows
                        .when(media_count > 1, |el| {
                            el.child(
                                div()
                                    .id("img-prev")
                                    .absolute()
                                    .left_2p5()
                                    .top(relative(0.5))
                                    .mt(px(-14.))
                                    .p_1p5()
                                    .rounded_full()
                                    .bg(rgba(0x00000073))
                                    .text_color(rgb(0xffffff))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.img_idx = if this.img_idx > 0 { this.img_idx - 1 } else { media_count - 1 };
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::ChevronLeft).size(px(16.))),
                            )
                            .child(
                                div()
                                    .id("img-next")
                                    .absolute()
                                    .right_2p5()
                                    .top(relative(0.5))
                                    .mt(px(-14.))
                                    .p_1p5()
                                    .rounded_full()
                                    .bg(rgba(0x00000073))
                                    .text_color(rgb(0xffffff))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.img_idx = (this.img_idx + 1) % media_count;
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::ChevronRight).size(px(16.))),
                            )
                        }),
                )
                // Right 7/12: Full Decision Info + In-Card Action Dock
                .child(
                    v_flex()
                        .w(relative(7.0 / 12.0))
                        .self_stretch()
                        .min_h_0()
                        .p_6()
                        .justify_between()
                        .overflow_hidden()
                        .child(
                            div()
                                .flex_1()
                                .w_full()
                                .min_h_0()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("explore-card-right-scroll")
                                        .size_full()
                                        .overflow_y_scrollbar()
                                        .child(
                                    v_flex()
                                        .w_full()
                                        .gap_3()
                                        .pr_1()
                                        // Title & Ozon Link
                                        .child(
                                            v_flex()
                                                .w_full()
                                                .gap_1()
                                                .child(
                                                    h_flex()
                                                        .w_full()
                                                        .justify_between()
                                                        .items_start()
                                                        .gap_2()
                                                        .child(div().flex_1().min_w_0().text_size(px(19.)).font_bold().line_height(px(25.)).child(title))
                                                        .child(
                                                            h_flex()
                                                                .id("card-open-ozon")
                                                                .gap_1().items_center().px_2p5().py_1().rounded_lg()
                                                                .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                                                .text_size(px(11.5)).text_color(pal.accent_blue).flex_shrink_0().cursor_pointer()
                                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                                .on_click(move |_, _, _| { let _ = open_external_url(&ozon_url); })
                                                                .child("Ozon 原页")
                                                                .child(Icon::new(IconName::ExternalLink).size(px(11.))),
                                                        ),
                                                )
                                                .child(h_flex().gap_2().items_center().text_xs().text_color(pal.text_muted)
                                                    .when_some(item.run_date, |el, date| {
                                                        let label = format!("选品日期 {date}");
                                                        el.child(h_flex().id("card-date").test_support().aria_label(label.clone())
                                                            .gap_1().items_center().flex_shrink_0()
                                                            .child(Icon::new(IconName::Calendar).size(px(13.))).child(label))
                                                    })
                                                    .child(div().flex_shrink_0().text_color(pal.text_secondary)
                                                        .child(item.current_decision.as_deref().map(decision_label).unwrap_or("未处理").to_string())))
                                                .child(div().text_xs().text_color(pal.text_muted).truncate().child(item.title_ru.clone()))
                                                .children(crate::components::run_outcome::reentry(item, pal)),
                                        )
                                        // Selling & Warning Tag Pills
                                        .when(!item.tags.is_empty() || !item.warn_tags.is_empty(), |el| {
                                            el.child(
                                                h_flex()
                                                    .gap_1p5()
                                                    .flex_wrap()
                                                    .children(item.tags.iter().map(|t| {
                                                        div().px_2().py_0p5().rounded_md().bg(pal.soft_tint(pal.accent_blue, 0.12))
                                                            .text_color(pal.accent_blue).text_size(px(11.)).font_medium().child(t.clone())
                                                    }))
                                                    .children(item.warn_tags.iter().map(|t| {
                                                        div().px_2().py_0p5().rounded_md().bg(pal.soft_tint(pal.accent_amber, 0.14))
                                                            .text_color(pal.accent_amber).text_size(px(11.)).font_medium().child(t.clone())
                                                    })),
                                            )
                                        })
                                        // 3 Big Core KPIs
                                        .child(
                                            h_flex()
                                                .gap_2p5()
                                                .child(kpi_box(
                                                    "售价",
                                                    format_rub(item.price_rub),
                                                    item.price_cny.map(|c| format!("约 ¥{c:.0}")).unwrap_or_else(|| "—".into()),
                                                    pal.text_primary,
                                                    pal.text_muted,
                                                    pal,
                                                ))
                                                .child(kpi_box(
                                                    "近 30 天销量",
                                                    format_int(item.sales_30d),
                                                    format!(
                                                        "{}· ★ {} ({})",
                                                        item.sales_growth_pct.map(|g| format!("+{g:.0}% ")).unwrap_or_default(),
                                                        item.rating.map(|r| format!("{r:.1}")).unwrap_or_else(|| "—".into()),
                                                        item.reviews.unwrap_or(0)
                                                    ),
                                                    pal.text_primary,
                                                    pal.accent_emerald,
                                                    pal,
                                                ))
                                                .child(kpi_box(
                                                    "初算采购上限",
                                                    format_cny(item.purchase_ceiling_cny),
                                                    item.weight_g.map(|w| {
                                                        let grp = item.est.as_ref().map(|e| e.logistics_group.as_str()).unwrap_or("");
                                                        format!("{w:.0} g · {grp}")
                                                    }).unwrap_or_else(|| "—".into()),
                                                    if item.purchase_ceiling_cny.unwrap_or(0.0) > 0.0 { pal.accent_emerald } else { pal.accent_red },
                                                    pal.text_muted,
                                                    pal,
                                                )),
                                        )
                                        // Top 3 Numbered Reasons + Space Drawer Link
                                        .child(
                                            v_flex()
                                                .gap_1p5()
                                                .child(
                                                    h_flex()
                                                        .justify_between()
                                                        .items_center()
                                                        .child(div().text_size(px(11.5)).font_semibold().text_color(pal.text_muted).child("推荐理由"))
                                                        .child(
                                                            h_flex()
                                                                .id("open-drawer-link")
                                                                .gap_1().items_center().text_size(px(11.5)).font_medium()
                                                                .text_color(pal.accent_blue).cursor_pointer()
                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                    this.drawer_item = Some(item_for_drawer.clone());
                                                                    cx.notify();
                                                                }))
                                                                .child(Icon::new(IconName::Info).size(px(12.)))
                                                                .child("查看先例、长尾词与完整详情 (Space)"),
                                                        ),
                                                )
                                                .child(v_flex().w_full().gap_1().children(item.reasons.iter().take(3).enumerate().map(|(i, r)| {
                                                    h_flex()
                                                        .w_full()
                                                        .gap_1p5()
                                                        .items_start()
                                                        .text_size(px(12.5))
                                                        .line_height(px(18.))
                                                        .child(div().flex_shrink_0().text_size(px(11.)).font_bold().text_color(pal.accent_emerald).child(format!("{}.", i + 1)))
                                                        .child(div().flex_1().min_w_0().child(r.clone()))
                                                }))),
                                        )
                                        // Core Keyword Mini-Strip
                                        .when_some(item.core_keyword.as_ref(), |el, kw| {
                                            el.child(
                                                h_flex()
                                                    .px_3().py_2().rounded_xl().bg(pal.pill_bg)
                                                    .justify_between().items_center().gap_2().flex_wrap()
                                                    .text_size(px(11.5))
                                                    .child(div().font_semibold().child(format!(
                                                        "核心词：{}{}",
                                                        kw.ru,
                                                        kw.zh.as_deref().map(|z| format!("（{z}）")).unwrap_or_default()
                                                    )))
                                                    .child(div().text_color(pal.text_secondary).child(format!(
                                                        "月搜 {} · {} · 退货 {}",
                                                        format_int(kw.monthly_searches),
                                                        kw.search_growth_pct.map(|v| format!("{v:+.1}%")).unwrap_or_else(|| "—".into()),
                                                        format_pct(kw.return_rate_pct),
                                                    ))),
                                            )
                                        }),
                                ),
                                ),
                        )
                        // In-Card Bottom Action Dock
                        .child(
                            h_flex()
                                .pt_3()
                                .mt_3()
                                .border_t_1()
                                .border_color(pal.border_subtle)
                                .gap_2()
                                .items_center()
                                .flex_wrap()
                                .when(passed, |el| el.child(crate::components::run_outcome::restore_hint(pal)))
                                .when(!passed, |el| {
                                    el.child(
                                        h_flex()
                                            .id("dock-pass")
                                            .gap_1p5().items_center().px_3p5().py_2().rounded_xl()
                                            .bg(pal.soft_tint(pal.accent_red, 0.12)).text_color(pal.accent_red)
                                            .text_size(px(12.5)).font_medium().cursor_pointer()
                                            .hover(|s| s.opacity(0.85))
                                            .on_click(cx.listener(|this, _, _, cx| this.toggle_pass_popover(cx)))
                                            .child("不感兴趣")
                                            .child(pal.kbd_cap("1")),
                                    )
                                    .child(
                                        h_flex()
                                            .id("dock-watch")
                                            .gap_1().items_center().px_3p5().py_2().rounded_xl()
                                            .bg(pal.pill_bg).text_color(pal.text_primary)
                                            .text_size(px(12.5)).font_medium().cursor_pointer()
                                            .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                            .on_click(cx.listener(|this, _, _, cx| this.decide_current("watch", None, None, "已加入观察池", cx)))
                                            .child(Icon::new(IconName::Eye).size(px(13.)))
                                            .child("观察")
                                            .child(pal.kbd_cap("2")),
                                    )
                                    .child(
                                        h_flex()
                                            .id("dock-research")
                                            .gap_1().items_center().px_3p5().py_2().rounded_xl()
                                            .bg(pal.accent_blue).text_color(rgb(0xffffff))
                                            .text_size(px(12.5)).font_semibold().cursor_pointer()
                                            .hover(|s| s.opacity(0.88))
                                            .on_click(cx.listener(|this, _, _, cx| this.decide_current("research", None, None, "已加入深度调研队列", cx)))
                                            .child(Icon::new(IconName::Microscope).size(px(13.)))
                                            .child("深度调研")
                                            .child(pal.kbd_cap("3")),
                                    )
                                    .child(
                                        h_flex()
                                            .id("dock-candidate")
                                            .gap_1().items_center().px_3p5().py_2().rounded_xl()
                                            .bg(pal.accent_emerald).text_color(rgb(0xffffff))
                                            .text_size(px(12.5)).font_semibold().cursor_pointer()
                                            .hover(|s| s.opacity(0.88))
                                            .on_click(cx.listener(|this, _, _, cx| this.decide_current("candidate", None, None, "已加入候选池", cx)))
                                            .child(Icon::new(IconName::Sparkles).size(px(13.)))
                                            .child("加入候选")
                                            .child(pal.kbd_cap("4")),
                                    )
                                })
                                .child(
                                    h_flex()
                                        .ml_auto()
                                        .gap_1()
                                        .child(
                                            div()
                                                .id("dock-prev")
                                                .p_2().rounded_lg().bg(pal.pill_bg).text_color(pal.text_primary)
                                                .opacity(if safe_idx == 0 { 0.35 } else { 1.0 })
                                                .cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(|this, _, _, cx| this.prev_card(cx)))
                                                .child(Icon::new(IconName::ChevronLeft).size(px(15.))),
                                        )
                                        .child(
                                            div()
                                                .id("dock-next")
                                                .p_2().rounded_lg().bg(pal.pill_bg).text_color(pal.text_primary)
                                                .opacity(if safe_idx + 1 >= deck.len() { 0.35 } else { 1.0 })
                                                .cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(|this, _, _, cx| this.next_card(cx)))
                                                .child(Icon::new(IconName::ChevronRight).size(px(15.))),
                                        ),
                                ),
                        ),
                ),
        );

    v_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        // Centered Focal Card with Card-In Transition Animation
        .child(
            v_flex()
                .flex_1()
                .w_full()
                .min_h_0()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(animate_card_in(
                    card,
                    SharedString::from(format!("explore-card-{}", item.product_key)),
                )),
        )
        // Bottom Clickable Thumbnail Quick-Jump Strip (fixed 62px height so Scrollable never steals card height)
        .child(
            div()
                .w_full()
                .h(px(62.))
                .mt_3()
                .flex_shrink_0()
                .overflow_hidden()
                .child(
                    div()
                        .id("explore-thumb-strip")
                        .size_full()
                        .overflow_x_scrollbar()
                        .child(
                            h_flex()
                                .gap_2()
                                .pb_1p5()
                                .children(deck.iter().enumerate().skip(safe_idx.saturating_sub(2)).take(12).map(|(i, it)| {
                            let active = i == safe_idx;
                            let thumb = resolve_product_image(
                                it.cached_images.first().map(String::as_str),
                                it.image_urls.first().map(String::as_str),
                                cx,
                            );
                            let name = it.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&it.title_ru).to_string();
                            let price_str = it.price_rub.map(|p| format!("{}₽", p.round() as i64)).unwrap_or_else(|| "—".into());
                            h_flex()
                                .id(SharedString::from(format!("deck-strip-{i}")))
                                .flex_shrink_0()
                                .w(px(156.))
                                .gap_2()
                                .px_2()
                                .py_1p5()
                                .rounded_xl()
                                .items_center()
                                .cursor_pointer()
                                .bg(if active { pal.card_bg } else { pal.pill_bg })
                                .border_1()
                                .border_color(if active { pal.accent_blue } else { gpui_kit::transparent_black() })
                                .opacity(if active { 1.0 } else { 0.78 })
                                .hover(|s| s.opacity(1.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.card_idx = i;
                                    this.img_idx = 0;
                                    this.close_pass_popover(cx);
                                }))
                                .child(render_product_thumb(thumb, px(32.), px(32.), ObjectFit::Cover, pal))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().text_size(px(11.)).font_semibold().truncate().child(format!("{}. {name}", i + 1)))
                                        .child(div().text_size(px(10.)).text_color(pal.text_muted).truncate().child(format!(
                                            "{price_str} · {}",
                                            tier_label(&it.tier)
                                        ))),
                                )
                        })),
                        ),
                ),
        )
        .when(pass_open, |el| {
            el.child(deferred(
                div()
                    .absolute()
                    .bottom(px(118.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(animate_modal_in(
                        render_pass_reason_popover(show_other, other_input, pal, cx),
                        "pass-popover-anim",
                    )),
            ))
        })
}

pub(crate) fn kpi_box(
    label: &str,
    value: String,
    sub: String,
    val_color: Hsla,
    sub_color: Hsla,
    pal: &Palette,
) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(110.))
        .px_3p5()
        .py_2p5()
        .rounded_xl()
        .bg(pal.pill_bg)
        .gap_0p5()
        .child(div().text_size(px(11.)).text_color(pal.text_muted).child(label.to_string()))
        .child(div().text_size(px(19.)).font_bold().text_color(val_color).child(value))
        .when(!sub.is_empty(), |el| el.child(div().text_size(px(11.)).text_color(sub_color).truncate().child(sub)))
}
