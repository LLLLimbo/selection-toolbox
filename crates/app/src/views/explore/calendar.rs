use super::{filter::DateFilter, ExploreQueueView};
use crate::state::theme::Palette;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{h_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ExploreQueueView {
    pub(super) fn date_bar(
        &self,
        today: NaiveDate,
        pending: usize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let selected = self.date_filter;
        let open = self.calendar_month.is_some();
        let label = match selected {
            DateFilter::On(day) => day.to_string(),
            _ => "选择日期".into(),
        };
        let quick = [
            ("all", "全部", DateFilter::All),
            ("today", "今天", DateFilter::Today),
            ("yesterday", "昨天", DateFilter::Yesterday),
            ("week", "近 7 天", DateFilter::Week),
        ];
        let pending_label = format!("{pending} 件待处理");
        h_flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .py_2p5()
            .text_size(px(12.5))
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .mr_1()
                    .text_color(pal.text_secondary)
                    .child(
                        Icon::new(IconName::Calendar)
                            .size(px(15.))
                            .text_color(pal.text_muted),
                    )
                    .child("选品日期"),
            )
            .child(h_flex().gap_0p5().children(quick.map(|(key, title, value)| {
                let active = selected == value;
                div()
                    .id(SharedString::from(format!("date-{key}")))
                    .test_support()
                    .aria_label(title)
                    .cursor_pointer()
                    .px_2p5()
                    .py_1p5()
                    .rounded_lg()
                    .font_medium()
                    .when(active, |el| {
                        el.bg(pal.soft_tint(pal.accent_blue, 0.17))
                            .text_color(pal.accent_blue)
                            .font_semibold()
                    })
                    .when(!active, |el| {
                        el.text_color(pal.text_secondary).hover({
                            let hover = pal.pill_hover;
                            move |s| s.bg(hover)
                        })
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.select_date(value, window, cx);
                    }))
                    .child(title)
            })))
            .child(
                div()
                    .relative()
                    .child(
                        h_flex()
                            .id("date-picker")
                            .test_support()
                            .aria_label(label.clone())
                            .items_center()
                            .px_2p5()
                            .py_1p5()
                            .gap_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(if open { pal.accent_blue } else { pal.border_subtle })
                            .text_color(pal.text_secondary)
                            .bg(pal.pill_bg)
                            .when(matches!(selected, DateFilter::On(_)), |el| {
                                el.text_color(pal.accent_blue)
                                    .bg(pal.soft_tint(pal.accent_blue, 0.14))
                            })
                            .cursor_pointer()
                            .hover({
                                let h = pal.pill_hover;
                                move |s| s.bg(h)
                            })
                            // Use the same event as the outside dismiss handler, so
                            // clicking the open trigger cannot reopen it on mouse-up.
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |view, _, window, cx| {
                                    view.calendar_month = if open {
                                        None
                                    } else {
                                        selected.single_day(today).unwrap_or(today).with_day(1)
                                    };
                                    view.close_pass_popover(cx);
                                    window.focus(&view.focus_handle, cx);
                                }),
                            )
                            .child(label)
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                })
                                .size(px(13.)),
                            ),
                    )
                    .when_some(self.calendar_month, |el, month| {
                        el.child(deferred(self.calendar(month, today, pal, cx)))
                    }),
            )
            .child(
                div()
                    .id("selection-pending")
                    .test_support()
                    .aria_label(pending_label.clone())
                    .ml_auto()
                    .font_medium()
                    .text_color(pal.text_secondary)
                    .child(pending_label),
            )
    }

    fn calendar(
        &self,
        month: NaiveDate,
        today: NaiveDate,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let archive = self.store.read(cx).archive.clone();
        let start = month.weekday().num_days_from_monday() as usize;
        let previous = month.checked_sub_months(Months::new(1));
        let next = month.checked_add_months(Months::new(1)).filter(|v| *v <= today);
        let month_label = format!("{} 年 {} 月", month.year(), month.month());
        let nav = |id: &'static str, target: Option<NaiveDate>, ico| {
            div()
                .id(id)
                .test_support()
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_lg()
                .border_1()
                .border_color(pal.border_subtle)
                .when(target.is_none(), |el| el.opacity(0.3))
                .when_some(target, |el, day| {
                    el.cursor_pointer()
                        .hover({
                            let h = pal.pill_hover;
                            move |s| s.bg(h)
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.calendar_month = Some(day);
                            cx.notify();
                        }))
                })
                .child(Icon::new(ico).size(px(15.)))
        };
        let last = month
            .checked_add_months(Months::new(1))
            .and_then(|d| d.pred_opt())
            .map(|d| d.day() as usize)
            .unwrap_or(31);
        let rows = (last + start).div_ceil(7);
        let selection = self.date_filter;
        pal.sheet()
            .id("selection-calendar")
            .test_support()
            .aria_label(month_label.clone())
            .absolute()
            .right_0()
            .top(px(37.))
            .w(px(296.))
            .p_3()
            .gap_1()
            .bg(pal.solid_bg)
            .text_color(pal.text_primary)
            .occlude()
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                view.calendar_month = None;
                cx.notify();
            }))
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .mb_1()
                    .child(nav("month-prev", previous, IconName::ChevronLeft))
                    .child(div().text_sm().font_semibold().child(month_label))
                    .child(nav("month-next", next, IconName::ChevronRight)),
            )
            .child(h_flex().text_xs().text_color(pal.text_muted).children(
                ["一", "二", "三", "四", "五", "六", "日"].map(|s| {
                    div()
                        .flex_1()
                        .h(px(22.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(s)
                }),
            ))
            .children((0..rows).map(|week| {
                h_flex().children((0..7).map(|col| {
                    let i = week * 7 + col;
                    let cell = div()
                        .relative()
                        .flex_1()
                        .h(px(31.))
                        .rounded_lg()
                        .flex()
                        .items_center()
                        .justify_center();
                    if !(start..start + last).contains(&i) {
                        return cell.into_any_element();
                    }
                    let day = month + Days::new((i - start) as u64);
                    let has = archive.dates.contains(&day);
                    let selected = selection != DateFilter::All && selection.contains(Some(day), today);
                    let label = if has {
                        format!("{day}，有候选品")
                    } else {
                        day.to_string()
                    };
                    cell.id(SharedString::from(format!("day-{day}")))
                        .test_support()
                        .aria_label(label)
                        .when(selected, |el| {
                            el.bg(pal.accent_blue).text_color(rgb(0xffffff)).font_semibold()
                        })
                        .when(day == today && !selected, |el| {
                            el.border_1()
                                .border_color(pal.accent_blue)
                                .text_color(pal.accent_blue)
                                .font_semibold()
                        })
                        .when(day > today, |el| el.opacity(0.35))
                        .when(day <= today, |el| {
                            el.cursor_pointer()
                                .when(!selected, |el| {
                                    el.hover({
                                        let h = pal.pill_hover;
                                        move |s| s.bg(h)
                                    })
                                })
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.select_date(DateFilter::On(day), window, cx);
                                }))
                        })
                        .child(div().pb_0p5().child(day.day().to_string()))
                        .when(has, |el| {
                            el.child(div().absolute().bottom(px(2.)).size(px(4.)).rounded_full().bg(
                                if selected {
                                    rgb(0xffffff).into()
                                } else {
                                    pal.accent_blue
                                },
                            ))
                        })
                        .into_any_element()
                }))
            }))
            .child(
                h_flex()
                    .mt_1()
                    .pt_1p5()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(pal.text_muted)
                    .child(div().size(px(6.)).rounded_full().bg(pal.accent_blue))
                    .child("有候选品")
                    .child(
                        div()
                            .id("calendar-all")
                            .test_support()
                            .ml_auto()
                            .py_1()
                            .px_2()
                            .rounded_lg()
                            .text_color(pal.accent_blue)
                            .cursor_pointer()
                            .hover({
                                let h = pal.pill_hover;
                                move |s| s.bg(h)
                            })
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.select_date(DateFilter::All, window, cx)
                            }))
                            .child("全部日期"),
                    ),
            )
    }

    pub(super) fn empty_date(&self, today: NaiveDate, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let label = format!("{} 暂无候选品", self.date_filter.label(today));
        pal.card()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(IconName::Calendar)
                    .size(px(32.))
                    .text_color(pal.text_muted),
            )
            .child(
                div()
                    .id("date-empty")
                    .test_support()
                    .aria_label(label.clone())
                    .text_size(px(16.))
                    .font_semibold()
                    .child(label),
            )
            .child(
                div()
                    .id("date-reset")
                    .test_support()
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(pal.soft_tint(pal.accent_blue, 0.12))
                    .text_sm()
                    .text_color(pal.accent_blue)
                    .hover({
                        let h = pal.pill_hover;
                        move |s| s.bg(h)
                    })
                    .on_click(
                        cx.listener(|view, _, window, cx| view.select_date(DateFilter::All, window, cx)),
                    )
                    .child("查看全部日期"),
            )
    }
}
