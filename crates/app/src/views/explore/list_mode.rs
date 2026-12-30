use crate::components::product_drawer::{decision_label, tier_label};
use crate::components::product_image::{render_product_thumb, resolve_product_image};
use crate::state::theme::{format_cny, format_int, format_pct, format_rub, Palette};
use crate::views::explore::{ExploreQueueView, ListSort};
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;

pub(super) const PAGE_SIZE: usize = 10;

fn page_count(count: usize) -> usize {
    count.div_ceil(PAGE_SIZE).max(1)
}

fn matches_tier(item: &ExploreCardItem, tier: &str) -> bool {
    tier == "all" || item.tier == tier
}

fn sort_and_filter_items<'a>(
    items: &[&'a ExploreCardItem],
    tier_filter: &str,
    sort: ListSort,
) -> Vec<&'a ExploreCardItem> {
    let mut out: Vec<_> = items
        .iter()
        .copied()
        .filter(|x| matches_tier(x, tier_filter))
        .collect();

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

impl ExploreQueueView {
    pub(super) fn set_list_page(&mut self, page: usize) {
        self.list_page = page;
        self.list_scroll.set_offset(Point::default());
    }

    pub(super) fn turn_list_page(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .selection(cx)
            .all
            .iter()
            .filter(|x| matches_tier(x, &self.tier_filter))
            .count();
        let last = page_count(count) - 1;
        let page = self.list_page.saturating_add_signed(delta).min(last);
        if page != self.list_page {
            self.set_list_page(page);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub(super) fn render_list_mode(
        &mut self,
        all_items: &[&ExploreCardItem],
        window: &Window,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let items = sort_and_filter_items(all_items, &self.tier_filter, self.list_sort);
        let wide = window.viewport_size().width >= px(1240.);
        let medium = window.viewport_size().width >= px(1100.);
        let roomy = window.viewport_size().height >= px(740.) && !self.list_options;
        let thumb_size = px(if roomy { 48. } else { 40. });
        let count = items.len();
        let pages = page_count(count);
        if self.list_page >= pages {
            self.set_list_page(pages - 1);
        }
        let start = self.list_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(count);
        let page = &items[start..end];
        let heading = h_flex()
            .items_center()
            .px_3()
            .py_2p5()
            .border_b_1()
            .border_color(pal.border_subtle)
            .text_xs()
            .font_medium()
            .text_color(pal.text_muted)
            .flex_shrink_0()
            .child(div().flex_1().min_w_0().child("商品"))
            .child(
                cell(94.)
                    .child("选品日期")
                    .when(self.list_sort == ListSort::Rank, |el| {
                        el.child(Icon::new(IconName::ArrowDown).size(px(12.)))
                    }),
            )
            .child(cell(70.).justify_end().child("售价"))
            .child(
                cell(if medium { 95. } else { 66. })
                    .justify_end()
                    .child("30 天销量"),
            )
            .when(wide, |el| el.child(cell(64.).justify_end().child("退货率")))
            .when(medium, |el| el.child(cell(72.).justify_end().child("采购上限")))
            .child(
                cell(if medium { 105. } else { 58. })
                    .justify_end()
                    .child(if medium { "档位 / 评分" } else { "综合分" }),
            )
            .child(
                cell(if wide { 124. } else { 83. })
                    .justify_center()
                    .child("决策状态"),
            )
            .child(cell(136.).justify_end().child("快速操作"));
        let rows = page.iter().copied().enumerate().map(|(idx, item)| {
            let thumb = resolve_product_image(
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
                .category
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| item.core_keyword.as_ref().map(|kw| kw.ru.as_str()))
                .unwrap_or(&item.sku);
            let sub = if medium {
                sub.to_owned()
            } else {
                format!("{} · {sub}", tier_label(&item.tier))
            };
            let date = item.run_date.map(|d| d.to_string()).unwrap_or_else(|| "—".into());
            let ret = item.core_keyword.as_ref().and_then(|k| k.return_rate_pct);
            let item_drawer = item.clone();
            let pk_res = item.product_key.clone();
            let pk_watch = pk_res.clone();
            let pk_cand = pk_res.clone();
            let pk_rep = pk_res.clone();
            let status = item.current_decision.as_deref();
            let label = status.map(decision_label).unwrap_or("未处理").to_owned();
            let color = match status {
                Some("watch") => pal.accent_amber,
                Some("research") => pal.accent_blue,
                Some("candidate") => pal.accent_emerald,
                _ => pal.text_muted,
            };
            let score = if medium {
                format!("{} · {:.1}", tier_label(&item.tier), item.total_score)
            } else {
                format!("{:.1}", item.total_score)
            };
            let amount = if medium { 95. } else { 66. };
            h_flex()
                .id(SharedString::from(format!("explore-row-{idx}")))
                .test_support()
                .aria_label(format!("{title} · {date} · {label}"))
                .flex_shrink_0()
                .px_3()
                .py(px(if roomy { 15. } else { 10. }))
                .items_center()
                .border_b_1()
                .border_color(pal.border_subtle)
                .text_size(px(12.5))
                .cursor_pointer()
                .hover({
                    let h = pal.pill_hover;
                    move |s| s.bg(h)
                })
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
                        .child(render_product_thumb(
                            thumb,
                            thumb_size,
                            thumb_size,
                            ObjectFit::Cover,
                            pal,
                        ))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(div().font_semibold().truncate().child(title))
                                .children(crate::components::run_outcome::reentry(item, pal))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(pal.text_muted)
                                        .truncate()
                                        .child(sub),
                                ),
                        ),
                )
                .child(cell(94.).text_color(pal.text_secondary).child(date))
                .child(
                    cell(70.)
                        .justify_end()
                        .font_medium()
                        .child(format_rub(item.price_rub)),
                )
                .child(
                    cell(amount)
                        .justify_end()
                        .gap_1()
                        .child(format_int(item.sales_30d))
                        .when_some(item.sales_growth_pct.filter(|_| medium), |el, g| {
                            el.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(pal.accent_emerald)
                                    .child(format!("{g:+.0}%")),
                            )
                        }),
                )
                .when(wide, |el| {
                    el.child(cell(64.).justify_end().child(format_pct(ret)))
                })
                .when(medium, |el| {
                    el.child(
                        cell(72.)
                            .justify_end()
                            .font_semibold()
                            .text_color(if item.purchase_ceiling_cny.unwrap_or_default() > 0. {
                                pal.accent_emerald
                            } else {
                                pal.accent_red
                            })
                            .child(format_cny(item.purchase_ceiling_cny)),
                    )
                })
                .child(
                    cell(if medium { 105. } else { 58. })
                        .justify_end()
                        .font_semibold()
                        .text_color(pal.accent_emerald)
                        .child(score),
                )
                .child(
                    cell(if wide { 124. } else { 83. })
                        .gap_1()
                        .justify_center()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .text_color(color)
                                .text_xs()
                                .child(div().size(px(5.)).rounded_full().bg(color))
                                .child(label),
                        )
                        .when(item.has_research_report, |el| {
                            let verdict = item
                                .latest_verdict_label
                                .clone()
                                .unwrap_or_else(|| "看报告".into());
                            el.child(
                                div()
                                    .id(SharedString::from(format!("lrep-{idx}")))
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(pal.soft_tint(pal.accent_emerald, 0.14))
                                    .text_color(pal.accent_emerald)
                                    .text_size(px(10.5))
                                    .font_semibold()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.store.update(cx, |s, cx| {
                                            s.jump_to_research(Some(pk_rep.clone()));
                                            cx.notify();
                                        });
                                    }))
                                    .child(verdict),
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
                        .when(status == Some("pass"), |el| {
                            el.child(div().text_xs().text_color(pal.text_muted).child("恢复后可改选"))
                        })
                        .when(status != Some("pass"), |el| {
                            el.child(quick_op(
                                format!("lr-{idx}"),
                                "深调",
                                pal.soft_tint(pal.accent_blue, 0.12),
                                pal.accent_blue,
                                cx.listener(move |this, _, _, cx| {
                                    this.decide_for_key(
                                        pk_res.clone(),
                                        "research",
                                        None,
                                        None,
                                        "已加入深度调研",
                                        cx,
                                    );
                                }),
                            ))
                            .child(quick_op(
                                format!("lc-{idx}"),
                                "候选",
                                pal.soft_tint(pal.accent_emerald, 0.12),
                                pal.accent_emerald,
                                cx.listener(move |this, _, _, cx| {
                                    this.decide_for_key(
                                        pk_cand.clone(),
                                        "candidate",
                                        None,
                                        None,
                                        "已加入候选池",
                                        cx,
                                    );
                                }),
                            ))
                            .child(quick_op(
                                format!("lw-{idx}"),
                                "观察",
                                pal.pill_bg,
                                pal.text_secondary,
                                cx.listener(move |this, _, _, cx| {
                                    this.decide_for_key(
                                        pk_watch.clone(),
                                        "watch",
                                        None,
                                        None,
                                        "已加入观察池",
                                        cx,
                                    );
                                }),
                            ))
                        }),
                )
        });
        let table = pal
            .card()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(heading)
            .child(
                div()
                    .id("selection-scroll")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.list_scroll)
                    .vertical_scrollbar(&self.list_scroll)
                    .child(v_flex().children(rows).when(count == 0, |el| {
                        el.child(
                            v_flex()
                                .my_6()
                                .mx_auto()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .text_color(pal.text_muted)
                                .child("所选日期内没有此档位的商品")
                                .child(
                                    div()
                                        .id("tier-reset")
                                        .test_support()
                                        .aria_label("查看全部档位")
                                        .cursor_pointer()
                                        .text_color(pal.accent_blue)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.tier_filter = "all".to_owned();
                                            this.set_list_page(0);
                                            cx.notify();
                                        }))
                                        .child("查看全部档位"),
                                ),
                        )
                    })),
            )
            .child(self.list_footer(count, pages, pal, cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap_2()
            .when(self.list_options, |el| {
                el.child(self.list_filters(all_items, pal, cx))
            })
            .child(table)
    }
}

fn cell(width: f32) -> Div {
    h_flex().w(px(width)).flex_shrink_0().items_center().pr_1()
}

fn quick_op(
    id: String,
    label: &'static str,
    bg: Hsla,
    fg: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .test_support()
        .aria_label(label)
        .px_2()
        .py_1()
        .rounded_lg()
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.))
        .font_medium()
        .cursor_pointer()
        .hover(|s| s.opacity(0.82))
        .on_click(move |ev, w, cx| {
            cx.stop_propagation();
            on_click(ev, w, cx);
        })
        .child(label)
}
