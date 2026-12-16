use crate::state::theme::{animate_modal_in, Palette};
use crate::views::explore::ExploreQueueView;
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::TodayQueueResponse;

pub fn render_funnel_modal(
    queue: &TodayQueueResponse,
    pal: &Palette,
    cx: &mut Context<ExploreQueueView>,
) -> AnyElement {
    let Some(funnel) = queue.funnel.as_ref() else {
        return div().into_any_element();
    };
    let stats = [
        ("命中类目", funnel.categories),
        ("初筛跨境新品", funnel.products),
        ("逐条排查", funnel.reviewed),
        ("保留候选", funnel.candidates),
        ("核查核心词", funnel.keywords_checked),
        ("最终入选", funnel.selected),
    ];

    let sheet = pal
        .sheet()
        .w(px(580.))
        .max_h(px(640.))
        .p_6()
        .gap_4()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(div().text_size(px(15.5)).font_semibold().child("本轮筛选漏斗、时间判断与已否决热门品"))
                .child(
                    div()
                        .id("funnel-close")
                        .p_1()
                        .rounded_full()
                        .cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.funnel_open = false;
                            cx.notify();
                        }))
                        .child(Icon::new(IconName::X).size(px(16.))),
                ),
        )
        .child(
            div()
                .id("funnel-modal-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(
                    v_flex()
                        .gap_4()
                        .child(
                            h_flex().gap_2p5().flex_wrap().children(stats.into_iter().map(|(k, v)| {
                                v_flex()
                                    .w(px(164.))
                                    .flex_grow(1.0)
                                    .rounded_xl()
                                    .p_3()
                                    .bg(pal.pill_bg)
                                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child(k))
                                    .child(div().text_size(px(18.)).font_bold().mt_0p5().child(
                                        v.map(|n| n.to_string()).unwrap_or_else(|| "—".into()),
                                    ))
                            })),
                        )
                        .when(!queue.notes.is_empty(), |el| {
                            el.child(
                                v_flex()
                                    .gap_1p5()
                                    .child(div().text_xs().font_semibold().text_color(pal.text_muted).child("本轮筛选备注与时间窗口判断"))
                                    .child(v_flex().rounded_xl().p_3().bg(pal.pill_bg).gap_1p5().text_xs().children(
                                        queue.notes.iter().map(|n| div().child(format!("• {n}"))),
                                    )),
                            )
                        })
                        .when(!queue.rejected_hot.is_empty(), |el| {
                            el.child(
                                v_flex()
                                    .gap_2()
                                    .child(div().text_xs().font_semibold().text_color(pal.text_muted).child("已否决的高风险热门品（为什么没推）"))
                                    .children(queue.rejected_hot.iter().map(|r| {
                                        v_flex()
                                            .rounded_xl()
                                            .p_3()
                                            .bg(pal.pill_bg)
                                            .border_l_2()
                                            .border_color(pal.accent_red)
                                            .gap_0p5()
                                            .text_xs()
                                            .child(div().font_semibold().child(r.category.clone()))
                                            .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(r.evidence.clone()))
                                            .child(r.reason.clone())
                                    })),
                            )
                        })
                        .child(
                            div()
                                .rounded_xl()
                                .p_3()
                                .bg(pal.pill_bg)
                                .text_size(px(11.5))
                                .text_color(pal.text_secondary)
                                .child("评分规则：需求规模 15% + 增长趋势 15% + 竞争空间 20% + 先例验证 20% + 售后风险 15% + 时间窗口 10% + 物流合规 5%（满分 5 分）。"),
                        ),
                ),
        );

    deferred(
        div()
            .id("funnel-overlay")
            .absolute()
            .inset_0()
            .bg(rgba(0x00000033))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.funnel_open = false;
                cx.notify();
            }))
            .child(animate_modal_in(sheet, "funnel-modal-anim")),
    )
    .into_any_element()
}
