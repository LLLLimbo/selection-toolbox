use crate::components::product_drawer::tier_label;
use crate::state::store::dispatch_decision;
use crate::state::theme::{animate_drawer_in, animate_modal_in, Palette};
use crate::views::pools::{PoolInspector, SelectionPoolsView};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{pass_reason_label, DecisionInput, FeedbackSummary};

pub fn render_pool_inspector(
    insp: &PoolInspector,
    dxm_sku_input: &Entity<InputState>,
    ozon_id_input: &Entity<InputState>,
    pal: &Palette,
    cx: &mut Context<SelectionPoolsView>,
) -> AnyElement {
    let title = match insp {
        PoolInspector::Watch(w) => w.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&w.title_ru).to_string(),
        PoolInspector::Candidate(c) => c.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&c.title_ru).to_string(),
        PoolInspector::Developed(d) => d.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&d.title_ru).to_string(),
    };
    let anim_key = match insp {
        PoolInspector::Watch(w) => format!("insp-w-{}", w.product_key),
        PoolInspector::Candidate(c) => format!("insp-c-{}", c.product_key),
        PoolInspector::Developed(d) => format!("insp-d-{}", d.product_key),
    };

    let body: AnyElement = match insp {
        PoolInspector::Watch(w) => {
            let (pk1, pk2, pk3) = (w.product_key.clone(), w.product_key.clone(), w.product_key.clone());
            let delta_str = w
                .delta_sales_pct
                .map(|d| format!("{d:+.1}%"))
                .unwrap_or_else(|| "无昨日对比".into());
            v_flex()
                .gap_3()
                .child(
                    v_flex().rounded_xl().p_3().bg(pal.pill_bg)
                        .child(div().text_size(px(11.)).text_color(pal.text_muted).child("观察天数 / 较昨日变化"))
                        .child(div().text_size(px(14.)).font_semibold().mt_0p5().child(format!("{} 天 · 销量 {delta_str}", w.watch_days))),
                )
                .child(
                    v_flex().gap_2().mt_2()
                        .child(full_btn("insp-w-cand", "转入候选池", pal.accent_emerald, rgb(0xffffff).into(), cx.listener(move |this, _, _, cx| {
                            dispatch_decision(this.store.clone(), DecisionInput { product_key: pk1.clone(), action: "candidate".into(), reason_code: None, reason_note: None }, "已转入候选池".into(), cx);
                            this.inspector = None;
                            cx.notify();
                        })))
                        .child(full_btn("insp-w-res", "发起深度调研", pal.accent_blue, rgb(0xffffff).into(), cx.listener(move |this, _, _, cx| {
                            dispatch_decision(this.store.clone(), DecisionInput { product_key: pk2.clone(), action: "research".into(), reason_code: None, reason_note: None }, "已发起深度调研".into(), cx);
                            this.inspector = None;
                            cx.notify();
                        })))
                        .child(full_btn("insp-w-pass", "移出观察（不感兴趣）", pal.soft_tint(pal.accent_red, 0.12), pal.accent_red, cx.listener(move |this, _, _, cx| {
                            dispatch_decision(this.store.clone(), DecisionInput { product_key: pk3.clone(), action: "pass".into(), reason_code: Some("other".into()), reason_note: Some("观察期满移出".into()) }, "已停止观察，恢复前不再推荐".into(), cx);
                            this.inspector = None;
                            cx.notify();
                        }))),
                )
                .into_any_element()
        }
        PoolInspector::Candidate(c) => {
            let pk = c.product_key.clone();
            v_flex()
                .gap_3()
                .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(
                    "在店小秘建品或 Ozon 上架后，关联以下任意 ID 即可转入「已开发池」并自动追踪 T+1 实测经营数据：",
                ))
                .child(v_flex().gap_1().child(div().text_xs().text_color(pal.text_muted).child("店小秘商品 SKU（skuCode）")).child(Input::new(dxm_sku_input)))
                .child(v_flex().gap_1().child(div().text_xs().text_color(pal.text_muted).child("Ozon 产品 ID（productId）")).child(Input::new(ozon_id_input)))
                .child(
                    h_flex()
                        .id("insp-link-submit")
                        .mt_1().py_2p5().rounded_xl().justify_center().items_center().gap_2()
                        .bg(pal.accent_emerald).text_color(rgb(0xffffff)).text_size(px(13.)).font_semibold().cursor_pointer()
                        .hover(|s| s.opacity(0.88))
                        .on_click(cx.listener(move |this, _, _, cx| this.submit_link_developed(pk.clone(), cx)))
                        .child(Icon::new(IconName::Link2).size(px(14.)))
                        .child("关联并转入已开发池"),
                )
                .into_any_element()
        }
        PoolInspector::Developed(d) => {
            let rows = [
                ("30天实销 / 预测", format!("{} / {} 件", d.actual_sales_30d.map(|v| v.to_string()).unwrap_or_else(|| "—".into()), d.predicted_sales_30d.map(|v| v.to_string()).unwrap_or_else(|| "—".into()))),
                ("实测毛利 / 预测", format!("{} / {}", d.actual_margin_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into()), d.predicted_margin_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into()))),
                ("首单天数", d.first_order_days.map(|n| format!("上架第 {n} 天")).unwrap_or_else(|| "—".into())),
                ("退款率", d.refund_rate_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into())),
                ("实测广告占比 (DRR)", d.actual_ad_drr_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into())),
                ("仓库可用库存", d.available_stock.map(|v| format!("{v} 件")).unwrap_or_else(|| "—".into())),
            ];
            v_flex()
                .gap_2p5()
                .when(!d.is_paired, |el| {
                    el.child(
                        div().rounded_xl().p_3().text_xs()
                            .bg(pal.soft_tint(pal.accent_amber, 0.12)).border_1().border_color(pal.soft_tint(pal.accent_amber, 0.25))
                            .child("店小秘在线产品尚未与仓库商品 SKU 配对，暂缺真实采购成本。请前往店小秘后台完成配对，下次同步后自动核算毛利。"),
                    )
                })
                .children(rows.into_iter().map(|(k, v)| {
                    v_flex().rounded(px(10.)).px_3().py_2p5().bg(pal.pill_bg)
                        .child(div().text_size(px(11.)).text_color(pal.text_muted).child(k))
                        .child(div().text_size(px(14.)).font_semibold().mt_0p5().child(v))
                }))
                .into_any_element()
        }
    };

    let sheet = pal
        .sheet()
        .w(px(340.))
        .h_full()
        .p_5()
        .gap_4()
        .overflow_hidden()
        .child(
            h_flex().justify_between().items_center().gap_2()
                .child(div().flex_1().min_w_0().text_size(px(14.)).font_semibold().truncate().child(title))
                .child(
                    div().id("insp-close").w(px(28.)).h(px(28.)).rounded_full().bg(pal.pill_bg).text_color(pal.text_secondary)
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(|this, _, _, cx| { this.inspector = None; cx.notify(); }))
                        .child(Icon::new(IconName::X).size(px(14.))),
                ),
        )
        .child(div().id("insp-scroll").flex_1().min_h_0().overflow_y_scrollbar().child(body));

    deferred(
        div()
            .absolute()
            .top_3()
            .right_3()
            .bottom_3()
            .child(animate_drawer_in(sheet, SharedString::from(anim_key))),
    )
    .into_any_element()
}

pub fn render_feedback_modal(
    fb: Option<&FeedbackSummary>,
    pal: &Palette,
    cx: &mut Context<SelectionPoolsView>,
) -> AnyElement {
    let sheet = pal
        .sheet()
        .w(px(560.))
        .max_h(px(600.))
        .p_6()
        .gap_4()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            h_flex().justify_between().items_center()
                .child(div().text_size(px(15.)).font_semibold().child("经营反馈与选品校准摘要"))
                .child(
                    div().id("fb-close").p_1().rounded_full().cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(|this, _, _, cx| { this.feedback_open = false; cx.notify(); }))
                        .child(Icon::new(IconName::X).size(px(16.))),
                ),
        )
        .child(
            div().id("fb-body-scroll").flex_1().min_h_0().overflow_y_scrollbar().child(
                v_flex()
                    .gap_4()
                    .when_some(fb.filter(|f| !f.notes.is_empty()), |el, f| {
                        el.child(
                            v_flex().rounded_xl().p_3().gap_1().text_size(px(12.5))
                                .bg(pal.soft_tint(pal.accent_blue, 0.08)).border_1().border_color(pal.soft_tint(pal.accent_blue, 0.20))
                                .children(f.notes.iter().map(|n| div().child(format!("• {n}")))),
                        )
                    })
                    .child(
                        v_flex().gap_2()
                            .child(div().text_size(px(11.5)).font_semibold().text_color(pal.text_muted).child("按推荐档位命中率"))
                            .child(match fb.map(|f| f.by_tier.as_slice()).unwrap_or(&[]) {
                                [] => div().text_size(px(12.5)).text_color(pal.text_muted).child("暂无足够已开发商品样本").into_any_element(),
                                tiers => h_flex().gap_2().flex_wrap().children(tiers.iter().map(|t| {
                                    v_flex().flex_1().min_w(px(140.)).rounded_xl().p_3().bg(pal.pill_bg)
                                        .child(div().text_size(px(11.)).text_color(pal.text_muted).child(tier_label(&t.tier).to_string()))
                                        .child(div().text_size(px(17.)).font_semibold().mt_0p5().child(format!("{:.0}%", t.hit_rate_pct)))
                                        .child(div().text_size(px(11.)).text_color(pal.text_muted).child(format!("命中 {} / {}", t.hit, t.developed)))
                                })).into_any_element(),
                            }),
                    )
                    .child(
                        v_flex().gap_2()
                            .child(div().text_size(px(11.5)).font_semibold().text_color(pal.text_muted).child("近 30 天「不感兴趣」理由分布"))
                            .child(match fb.map(|f| f.pass_reasons_30d.as_slice()).unwrap_or(&[]) {
                                [] => div().text_size(px(12.5)).text_color(pal.text_muted).child("暂无淘汰记录").into_any_element(),
                                reasons => h_flex().gap_2().flex_wrap().children(reasons.iter().map(|r| {
                                    div().px_2p5().py_1().rounded_full().bg(pal.pill_bg).text_xs().child(format!("{} · {} 次", pass_reason_label(Some(&r.code)), r.n))
                                })).into_any_element(),
                            }),
                    ),
            ),
        );

    deferred(
        div()
            .id("fb-overlay")
            .absolute()
            .inset_0()
            .bg(rgba(0x00000033))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| { this.feedback_open = false; cx.notify(); }))
            .child(animate_modal_in(sheet, "fb-modal-anim")),
    )
    .into_any_element()
}

fn full_btn(
    id: &'static str,
    label: &'static str,
    bg: Hsla,
    fg: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .py_2()
        .rounded_xl()
        .bg(bg)
        .text_color(fg)
        .text_size(px(13.))
        .font_medium()
        .flex()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.opacity(0.88))
        .on_click(on_click)
        .child(label)
}
