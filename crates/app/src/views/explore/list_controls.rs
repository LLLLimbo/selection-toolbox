use super::list_mode::PAGE_SIZE;
use super::{ExploreQueueView, ListSort};
use crate::state::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{h_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::ExploreCardItem;

impl ExploreQueueView {
    pub(super) fn list_footer(
        &self,
        count: usize,
        pages: usize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let start = self.list_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(count);
        let range = if count == 0 {
            "共 0 件".into()
        } else {
            format!("第 {}–{end} 件，共 {count} 件", start + 1)
        };
        let btn = |id: &'static str, enabled: bool| {
            h_flex()
                .id(id)
                .test_support()
                .items_center()
                .justify_center()
                .text_color(pal.text_secondary)
                .gap_1()
                .rounded_lg()
                .when(enabled, |el| {
                    let hover = pal.pill_hover;
                    el.cursor_pointer().hover(move |s| s.bg(hover))
                })
        };
        let nav = |id, active: bool, icon, delta: isize| {
            btn(id, active)
                .aria_label(if delta < 0 { "上一页（←）" } else { "下一页（→）" })
                .size(px(28.))
                .border_1()
                .border_color(pal.border_subtle)
                .when(!active, |el| el.opacity(0.3))
                .when(active, |el| {
                    el.on_click(cx.listener(move |this, _, window, cx| this.navigate(delta, window, cx)))
                })
                .child(Icon::new(icon).size(px(14.)))
        };
        let active = self.list_options || self.tier_filter != "all" || self.list_sort != ListSort::Rank;
        h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(pal.border_subtle)
            .text_xs()
            .text_color(pal.text_muted)
            .child(
                div()
                    .id("list-count")
                    .test_support()
                    .aria_label(range.clone())
                    .child(range),
            )
            .child(
                btn("list-options", true)
                    .ml_auto()
                    .px_2()
                    .py_1p5()
                    .when(active, |el| {
                        el.bg(pal.soft_tint(pal.accent_blue, 0.12))
                            .text_color(pal.accent_blue)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.list_options = !this.list_options;
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::SlidersHorizontal).size(px(13.)))
                    .child("档位与排序"),
            )
            .child(
                btn("list-copy-cand", true)
                    .px_2()
                    .py_1p5()
                    .on_click(cx.listener(|this, _, _, cx| this.copy_candidate_list(cx)))
                    .child(Icon::new(IconName::Copy).size(px(13.)))
                    .child("复制候选清单"),
            )
            .child("← → 翻页")
            .child(nav(
                "list-prev",
                self.list_page > 0,
                IconName::ChevronLeft,
                -1,
            ))
            .child(format!("{} / {pages}", self.list_page + 1))
            .child(nav(
                "list-next",
                self.list_page + 1 < pages,
                IconName::ChevronRight,
                1,
            ))
    }

    pub(super) fn list_filters(
        &self,
        all_items: &[&ExploreCardItem],
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let tier_filter = self.tier_filter.as_str();
        let sort = self.list_sort;
        let tiers = [
            ("all", format!("全部 ({})", all_items.len())),
            (
                "main",
                format!("主推 ({})", all_items.iter().filter(|x| x.tier == "main").count()),
            ),
            (
                "early",
                format!(
                    "提前布局 ({})",
                    all_items.iter().filter(|x| x.tier == "early").count()
                ),
            ),
            (
                "secondary",
                format!(
                    "次推 ({})",
                    all_items.iter().filter(|x| x.tier == "secondary").count()
                ),
            ),
            (
                "watch",
                format!(
                    "观察 ({})",
                    all_items.iter().filter(|x| x.tier == "watch").count()
                ),
            ),
        ];
        let sorts = [
            (ListSort::Rank, "选品日期从新到旧"),
            (ListSort::Score, "综合评分高 → 低"),
            (ListSort::Ceiling, "采购上限高 → 低"),
            (ListSort::Sales, "30天销量高 → 低"),
            (ListSort::Price, "售价低 → 高"),
        ];

        h_flex()
            .justify_between()
            .items_center()
            .gap_3()
            .flex_wrap()
            .flex_shrink_0()
            .child(
                h_flex()
                    .gap_1p5()
                    .flex_wrap()
                    .children(tiers.into_iter().map(|(id, lbl)| {
                        let active = tier_filter == id;
                        let id_s = id.to_string();
                        div()
                            .id(SharedString::from(format!("tier-filter-{id}")))
                            .test_support()
                            .aria_label(lbl.clone())
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .text_xs()
                            .font_medium()
                            .cursor_pointer()
                            .bg(if active { pal.accent_blue } else { pal.pill_bg })
                            .text_color(if active {
                                rgb(0xffffff).into()
                            } else {
                                pal.text_secondary
                            })
                            .when(!active, |el| {
                                el.hover({
                                    let h = pal.pill_hover;
                                    move |s| s.bg(h)
                                })
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tier_filter = id_s.clone();
                                this.set_list_page(0);
                                cx.notify();
                            }))
                            .child(lbl)
                    })),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .flex_wrap()
                    .child(div().text_xs().text_color(pal.text_muted).child("排序"))
                    .children(sorts.into_iter().map(|(s, lbl)| {
                        let active = sort == s;
                        div()
                            .id(SharedString::from(format!("list-sort-{s:?}")))
                            .test_support()
                            .aria_label(lbl)
                            .px_2()
                            .py_1()
                            .rounded_lg()
                            .text_xs()
                            .cursor_pointer()
                            .bg(if active { pal.pill_active } else { pal.pill_bg })
                            .text_color(if active {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.list_sort = s;
                                this.set_list_page(0);
                                cx.notify();
                            }))
                            .child(lbl)
                    })),
            )
    }
}
