use super::{filter::Selection, ExploreQueueView, ViewMode};
use crate::components::run_outcome::{recorded_outcome, run_outcome};
use crate::state::{navigation::NavTab, theme::Palette};
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl ExploreQueueView {
    pub(super) fn toolbar(
        &self,
        selection: &Selection<'_>,
        deck_len: usize,
        has_insight: bool,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let total = selection.all.len();
        let pending = selection.pending.len();
        let decided = total.saturating_sub(pending);
        let batch = selection.batch.as_ref();
        let outcome = batch.and_then(|b| {
            if let Some((status, count, requested)) = b.outcome {
                return recorded_outcome(status, count as i64, requested, b.stats, pal);
            }
            let date = b.day.to_string();
            let run = self.store.read(cx).runs.iter().find(|r| r.run_date == date)?;
            run_outcome(run, pal)
        });
        let mode = self.view_mode;
        let modes = [
            (
                ViewMode::Card,
                "mode-card",
                IconName::LayoutGrid,
                "极速筛卡".to_owned(),
            ),
            (
                ViewMode::List,
                "mode-list",
                IconName::List,
                format!("全览清单 ({total})"),
            ),
        ];
        let switch = h_flex()
            .p_0p5()
            .rounded(px(10.))
            .bg(pal.pill_bg)
            .gap_0p5()
            .children(modes.map(|(view, id, icon, label)| {
                let active = mode == view;
                h_flex()
                    .id(id)
                    .test_support()
                    .aria_label(label.clone())
                    .gap_1p5()
                    .items_center()
                    .px_3()
                    .py_1p5()
                    .rounded(px(8.))
                    .text_xs()
                    .font_medium()
                    .cursor_pointer()
                    .text_color(if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    })
                    .when(active, |el| el.bg(pal.pill_active).shadow(pal.pill_shadow()))
                    .when(!active, |el| {
                        el.hover({
                            let h = pal.pill_hover;
                            move |s| s.bg(h)
                        })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view_mode = view;
                        this.calendar_month = None;
                        this.close_pass_popover(cx);
                        window.focus(&this.focus_handle, cx);
                    }))
                    .child(Icon::new(icon).size(px(13.)))
                    .child(label)
            }));
        let action = |id: &'static str, icon| {
            h_flex()
                .id(id)
                .test_support()
                .gap_1()
                .items_center()
                .px_2()
                .py_1p5()
                .rounded_lg()
                .text_xs()
                .text_color(pal.text_secondary)
                .cursor_pointer()
                .hover({
                    let h = pal.pill_hover;
                    move |s| s.bg(h)
                })
                .child(Icon::new(icon).size(px(13.)))
        };
        let heading = h_flex()
            .items_center()
            .gap_2()
            .justify_between()
            .flex_wrap()
            .pb_2p5()
            .border_b_1()
            .border_color(pal.border_subtle)
            .child(
                div()
                    .id("selection-title")
                    .test_support()
                    .aria_label(NavTab::Explore.label())
                    .text_size(px(19.))
                    .font_bold()
                    .child(NavTab::Explore.label()),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .flex_wrap()
                    .when(has_insight, |el| {
                        el.child(
                            action("explore-go-market", IconName::TrendingUp)
                                .text_color(pal.accent_blue)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.store.update(cx, |s, cx| {
                                        s.set_tab(NavTab::Market);
                                        cx.notify();
                                    });
                                }))
                                .child("市场大盘"),
                        )
                    })
                    .when_some(batch, |el, b| {
                        let day = b.day.to_string();
                        let export_label = format!("{day} 期导出网页版");
                        let funnel_label = format!("{day} 期筛选过程");
                        el.child(
                            div()
                                .id("selection-batch")
                                .test_support()
                                .aria_label(day.clone())
                                .ml_1()
                                .text_xs()
                                .text_color(pal.text_muted)
                                .child(format!("{day} 期")),
                        )
                        .when(b.funnel.is_some(), |el| {
                            el.child(
                                action("explore-open-funnel", IconName::Funnel)
                                    .aria_label(funnel_label)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.funnel_open = true;
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    }))
                                    .child("筛选过程"),
                            )
                        })
                        .child(
                            action("explore-export-html", IconName::Download)
                                .aria_label(export_label)
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.export_html(day.clone(), cx)),
                                )
                                .child(if self.exporting {
                                    "导出中…"
                                } else {
                                    "导出网页版"
                                }),
                        )
                    }),
            )
            .child(switch);
        let show_progress = mode == ViewMode::Card && total > 0;
        let mut bar = v_flex().flex_shrink_0().child(heading);
        if show_progress || outcome.is_some() {
            bar = bar.child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .pt_2()
                    .flex_wrap()
                    .children(outcome)
                    .when(show_progress, |el| {
                        let label = if self.show_all_in_card_mode {
                            format!("全部 {total} 品")
                        } else {
                            format!("仅未处理 ({pending})")
                        };
                        let position = if deck_len == 0 {
                            format!("已处理 {decided} / {total}")
                        } else {
                            format!("第 {} / {deck_len} 张", (self.card_idx + 1).min(deck_len))
                        };
                        el.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .text_xs()
                                .text_color(pal.text_secondary)
                                .child(
                                    div()
                                        .id("toggle-show-all-cards")
                                        .test_support()
                                        .aria_label(label.clone())
                                        .px_2p5()
                                        .py_1()
                                        .rounded_full()
                                        .bg(pal.pill_bg)
                                        .cursor_pointer()
                                        .hover({
                                            let h = pal.pill_hover;
                                            move |s| s.bg(h)
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.show_all_in_card_mode = !this.show_all_in_card_mode;
                                            this.card_idx = 0;
                                            this.img_idx = 0;
                                            this.close_pass_popover(cx);
                                            window.focus(&this.focus_handle, cx);
                                        }))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .id("card-position")
                                        .test_support()
                                        .aria_label(position.clone())
                                        .child(position),
                                )
                                .child(
                                    div().w(px(88.)).h(px(5.)).rounded_full().bg(pal.bar_track).child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .bg(pal.accent_blue)
                                            .w(relative(decided as f32 / total as f32)),
                                    ),
                                ),
                        )
                    }),
            );
        }
        bar
    }
}
