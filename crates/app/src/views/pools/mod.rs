pub mod inspector;

use crate::runtime::background::GlobalRuntime;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::navigation::PoolTab;
use crate::state::store::{refresh_store, AppStore};
use crate::state::theme::{format_rub, Palette};
use crate::views::pools::inspector::{render_feedback_modal, render_pool_inspector};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{CandidatePoolItem, DevelopedPoolItem, WatchPoolItem};

const STAGES: [(&str, &str); 3] = [
    ("candidate", "候选"),
    ("developing", "开发中"),
    ("listed", "已上架"),
];

#[derive(Clone)]
pub enum PoolInspector {
    Watch(WatchPoolItem),
    Candidate(CandidatePoolItem),
    Developed(DevelopedPoolItem),
}

pub struct SelectionPoolsView {
    pub store: Entity<AppStore>,
    pub pool_tab: PoolTab,
    tab_initialized: bool,
    pub feedback_open: bool,
    pub inspector: Option<PoolInspector>,
    dxm_sku_input: Entity<InputState>,
    ozon_id_input: Entity<InputState>,
    _sub: Subscription,
}

impl SelectionPoolsView {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dxm_sku_input = cx.new(|cx| InputState::new(window, cx).placeholder("例如：SKU-A12"));
        let ozon_id_input = cx.new(|cx| InputState::new(window, cx).placeholder("例如：1782345678"));
        let sub = cx.observe(&store, |this, _, cx| {
            this.init_default_tab(cx);
            cx.notify();
        });
        let mut view = Self {
            store,
            pool_tab: PoolTab::Candidate,
            tab_initialized: false,
            feedback_open: false,
            inspector: None,
            dxm_sku_input,
            ozon_id_input,
            _sub: sub,
        };
        view.init_default_tab(cx);
        view
    }

    fn init_default_tab(&mut self, cx: &App) {
        if self.tab_initialized {
            return;
        }
        let s = self.store.read(cx);
        if !s.candidate_pool.is_empty() {
            self.pool_tab = PoolTab::Candidate;
            self.tab_initialized = true;
        } else if !s.watch_pool.is_empty() {
            self.pool_tab = PoolTab::Watch;
            self.tab_initialized = true;
        } else if s.developed_summary.as_ref().map(|d| !d.items.is_empty()).unwrap_or(false) {
            self.pool_tab = PoolTab::Developed;
            self.tab_initialized = true;
        } else if !s.passed_pool.is_empty() {
            self.pool_tab = PoolTab::Passed;
            self.tab_initialized = true;
        }
    }

    fn update_stage(&mut self, pk: String, stage: &'static str, cx: &mut Context<Self>) {
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.update_candidate_stage(&pk, stage, None).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(()) => refresh_store(store, cx),
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("更新阶段失败：{e}"), true, false); cx.notify(); }),
                });
            }
        })
        .detach();
    }

    pub fn submit_link_developed(&mut self, pk: String, cx: &mut Context<Self>) {
        let dxm = self.dxm_sku_input.read(cx).value().trim().to_string();
        let ozon = self.ozon_id_input.read(cx).value().trim().to_string();
        if dxm.is_empty() && ozon.is_empty() {
            return;
        }
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            rt.service
                .link_developed_product(&pk, (!dxm.is_empty()).then_some(dxm), (!ozon.is_empty()).then_some(ozon))
                .await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(()) => {
                        let _ = this.update(cx, |v, cx| {
                            v.inspector = None;
                            v.pool_tab = PoolTab::Developed;
                            cx.notify();
                        });
                        store.update(cx, |s, cx| { s.show_toast("已关联并转入已开发池", false, false); cx.notify(); });
                        refresh_store(store, cx);
                    }
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("关联失败：{e}"), true, false); cx.notify(); }),
                });
            }
        })
        .detach();
    }

    fn restore_passed(&mut self, pk: String, cx: &mut Context<Self>) {
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.restore_passed_item(&pk).await });
        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(()) => {
                        store.update(cx, |s, cx| { s.show_toast("已恢复选品", false, false); cx.notify(); });
                        refresh_store(store, cx);
                    }
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("恢复失败：{e}"), true, false); cx.notify(); }),
                });
            }
        })
        .detach();
    }
}

impl Render for SelectionPoolsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let state = self.store.read(cx).clone();
        let dev_items = state.developed_summary.as_ref().map(|d| d.items.clone()).unwrap_or_default();

        let tabs = [
            (PoolTab::Candidate, "候选池", state.candidate_pool.len()),
            (PoolTab::Watch, "观察池", state.watch_pool.len()),
            (PoolTab::Developed, "已开发", dev_items.len()),
            (PoolTab::Passed, "已淘汰", state.passed_pool.len()),
        ];

        let insp_el = self.inspector.as_ref().map(|i| render_pool_inspector(i, &self.dxm_sku_input, &self.ozon_id_input, &pal, cx));
        let fb_el = if self.feedback_open { Some(render_feedback_modal(state.feedback.as_ref(), &pal, cx)) } else { None };

        v_flex()
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .px_7()
            .py_5()
            // Top Frosted Segmented Control + Feedback Summary Button
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .mb_4()
                    .flex_shrink_0()
                    .child(
                        h_flex()
                            .p_1().rounded(px(11.)).bg(pal.pill_bg).gap_1()
                            .children(tabs.into_iter().map(|(tab, lbl, cnt)| {
                                let active = self.pool_tab == tab;
                                div()
                                    .id(SharedString::from(format!("pool-tab-{tab:?}")))
                                    .px_3p5().py_1p5().rounded(px(8.)).text_size(px(12.5)).font_medium().cursor_pointer()
                                    .bg(if active { pal.pill_active } else { gpui_kit::transparent_black() })
                                    .text_color(if active { pal.text_primary } else { pal.text_secondary })
                                    .when(active, |el| el.shadow(pal.pill_shadow()))
                                    .when(!active, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.pool_tab = tab;
                                        this.inspector = None;
                                        cx.notify();
                                    }))
                                    .child(format!("{lbl} {cnt}"))
                            })),
                    )
                    .child(
                        h_flex()
                            .id("open-feedback-modal")
                            .gap_1p5().items_center().px_3().py_1p5().rounded_full()
                            .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                            .text_xs().text_color(pal.text_secondary).cursor_pointer()
                            .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                            .on_click(cx.listener(|this, _, _, cx| { this.feedback_open = true; cx.notify(); }))
                            .child(Icon::new(IconName::ChartColumn).size(px(13.)))
                            .child("反馈校准摘要"),
                    ),
            )
            // Developed Pool: Max 3 Airy Top KPIs
            .when(self.pool_tab == PoolTab::Developed, |el| {
                let sum = state.developed_summary.as_ref();
                let tracking = sum.map(|s| s.tracking_count).unwrap_or(0);
                let act_m = sum.and_then(|s| s.avg_actual_margin_pct).map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into());
                let pred_m = sum.and_then(|s| s.avg_predicted_margin_pct).map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into());
                let unpaired = sum.map(|s| s.unpaired_count).unwrap_or(0);
                el.child(
                    h_flex().gap_3().mb_4().flex_shrink_0()
                        .child(dev_kpi("在追踪商品", format!("{tracking} 个"), pal.text_primary, &pal))
                        .child(dev_kpi("平均实测毛利 vs 预测", format!("{act_m} / {pred_m}"), pal.accent_emerald, &pal))
                        .child(dev_kpi("待配对店小秘 SKU", format!("{unpaired} 个"), if unpaired > 0 { pal.accent_amber } else { pal.text_primary }, &pal)),
                )
            })
            // 4-Column, 64px-Row, Zero-Vertical-Gridline Glass Table
            .child(
                pal.card()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .px_3()
                    .py_1p5()
                    .child(
                        div()
                            .id("pools-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(match self.pool_tab {
                                PoolTab::Candidate => v_flex()
                                    .child(table_hdr(["商品名称", "开发阶段", "采购上限 / 预测毛利", "关联状态"], [196., 160., 124.], &pal))
                                    .children(if state.candidate_pool.is_empty() {
                                        vec![empty_row("候选池为空。在「选品候选池」点「候选」，或在极速筛卡时按 4。", &pal)]
                                    } else {
                                        state.candidate_pool.iter().enumerate().map(|(i, c)| {
                                            let title = c.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&c.title_ru).to_string();
                                            let c_cl = c.clone();
                                            let ceil_s = c.purchase_ceiling_cny.map(|v| format!("¥{v:.1}")).unwrap_or_else(|| "—".into());
                                            let marg_s = c.predicted_margin_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into());
                                            h_flex()
                                                .id(SharedString::from(format!("pcand-{i}")))
                                                .h(px(64.)).px_3().rounded(px(10.)).items_center().border_b_1().border_color(pal.border_subtle).cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    let dxm = c_cl.dxm_sku_code.clone().unwrap_or_default();
                                                    let oz = c_cl.ozon_product_id.clone().unwrap_or_default();
                                                    this.dxm_sku_input.update(cx, |s, cx| s.set_value(dxm, window, cx));
                                                    this.ozon_id_input.update(cx, |s, cx| s.set_value(oz, window, cx));
                                                    this.inspector = Some(PoolInspector::Candidate(c_cl.clone()));
                                                    cx.notify();
                                                }))
                                                .child(v_flex().flex_1().min_w_0().pr_3()
                                                    .child(div().text_size(px(13.5)).font_medium().truncate().child(title))
                                                    .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(format!("Ozon SKU {}", c.sku))))
                                                .child(h_flex().w(px(196.)).flex_shrink_0().gap_1().pr_2().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).children(STAGES.into_iter().map(|(code, lbl)| {
                                                    let active = c.stage == code;
                                                    let pk = c.product_key.clone();
                                                    div().id(SharedString::from(format!("stg-{i}-{code}"))).px_2().py_0p5().rounded_full().text_size(px(11.5)).cursor_pointer()
                                                        .bg(if active { pal.soft_tint(pal.accent_blue, 0.16) } else { pal.pill_bg })
                                                        .text_color(if active { pal.accent_blue } else { pal.text_secondary })
                                                        .on_click(cx.listener(move |this, _, _, cx| this.update_stage(pk.clone(), code, cx)))
                                                        .child(lbl)
                                                })))
                                                .child(div().w(px(160.)).flex_shrink_0().pr_2().text_size(px(13.)).child(format!("{ceil_s} / {marg_s}")))
                                                .child(h_flex().w(px(124.)).flex_shrink_0().items_center().child(pal.badge(pal.accent_amber, "点击关联 SKU")))
                                                .into_any_element()
                                        }).collect()
                                    }),
                                PoolTab::Watch => v_flex()
                                    .child(table_hdr(["商品名称", "当前售价", "较昨日销量", "观察天数"], [150., 150., 130.], &pal))
                                    .children(if state.watch_pool.is_empty() {
                                        vec![empty_row("观察池为空。在「选品候选池」点「观察」，或在极速筛卡时按 2。", &pal)]
                                    } else {
                                        state.watch_pool.iter().enumerate().map(|(i, w)| {
                                            let title = w.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&w.title_ru).to_string();
                                            let w_cl = w.clone();
                                            let d_col = if w.delta_sales_pct.unwrap_or(0.0) >= 0.0 { pal.accent_emerald } else { pal.accent_red };
                                            h_flex()
                                                .id(SharedString::from(format!("pwatch-{i}")))
                                                .h(px(64.)).px_3().rounded(px(10.)).items_center().border_b_1().border_color(pal.border_subtle).cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(move |this, _, _, cx| { this.inspector = Some(PoolInspector::Watch(w_cl.clone())); cx.notify(); }))
                                                .child(v_flex().flex_1().min_w_0().pr_3()
                                                    .child(div().text_size(px(13.5)).font_medium().truncate().child(title))
                                                    .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(format!("Ozon SKU {}", w.sku))))
                                                .child(div().w(px(150.)).flex_shrink_0().pr_2().text_size(px(13.)).child(format_rub(w.price_rub)))
                                                .child(div().w(px(150.)).flex_shrink_0().pr_2().text_size(px(13.)).text_color(d_col).child(w.delta_sales_pct.map(|d| format!("{d:+.1}%")).unwrap_or_else(|| "—".into())))
                                                .child(h_flex().w(px(130.)).flex_shrink_0().items_center().child(pal.badge(if w.overdue { pal.accent_amber } else { pal.accent_blue }, format!("{} 天{}", w.watch_days, if w.overdue { "（提醒）" } else { "" }))))
                                                .into_any_element()
                                        }).collect()
                                    }),
                                PoolTab::Developed => v_flex()
                                    .child(table_hdr(["商品名称 / SKU", "近30天实销 (预测)", "实测毛利 (预测)", "配对与反馈"], [160., 160., 120.], &pal))
                                    .children(if dev_items.is_empty() {
                                        vec![empty_row("已开发池为空。在「候选池」关联店小秘 SKU 或 Ozon 产品 ID 后自动转入此处并开启 T+1 经营追踪。", &pal)]
                                    } else {
                                        dev_items.iter().enumerate().map(|(i, d)| {
                                            let title = d.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&d.title_ru).to_string();
                                            let sub = d.dxm_sku_code.as_deref().or(d.ozon_product_id.as_deref()).unwrap_or(&d.product_key).to_string();
                                            let d_cl = d.clone();
                                            let (st_col, st_lbl) = match d.hit_status.as_str() {
                                                "hit" => (pal.accent_emerald, "命中"),
                                                "unpaired" => (pal.accent_amber, "未配对"),
                                                "below" => (pal.accent_blue, "偏低"),
                                                _ => (pal.accent_blue, "追踪中"),
                                            };
                                            h_flex()
                                                .id(SharedString::from(format!("pdev-{i}")))
                                                .h(px(64.)).px_3().rounded(px(10.)).items_center().border_b_1().border_color(pal.border_subtle).cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(move |this, _, _, cx| { this.inspector = Some(PoolInspector::Developed(d_cl.clone())); cx.notify(); }))
                                                .child(v_flex().flex_1().min_w_0().pr_3()
                                                    .child(div().text_size(px(13.5)).font_medium().truncate().child(title))
                                                    .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(sub)))
                                                .child(div().w(px(160.)).flex_shrink_0().pr_2().text_size(px(13.)).child(format!(
                                                    "{} ({})",
                                                    d.actual_sales_30d.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                                    d.predicted_sales_30d.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                                )))
                                                .child(div().w(px(160.)).flex_shrink_0().pr_2().text_size(px(13.)).child(format!(
                                                    "{} ({})",
                                                    d.actual_margin_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into()),
                                                    d.predicted_margin_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into()),
                                                )))
                                                .child(h_flex().w(px(120.)).flex_shrink_0().items_center().child(pal.badge(st_col, st_lbl)))
                                                .into_any_element()
                                        }).collect()
                                    }),
                                PoolTab::Passed => v_flex()
                                    .child(table_hdr(["已淘汰商品", "淘汰理由", "决策日期", "反悔恢复"], [180., 110., 110.], &pal))
                                    .children(if state.passed_pool.is_empty() {
                                        vec![empty_row("暂无淘汰商品记录。在「选品候选池」点「不感兴趣」的商品会归档在此，随时可反悔恢复。", &pal)]
                                    } else {
                                        state.passed_pool.iter().enumerate().map(|(i, p)| {
                                            let title = p.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&p.title_ru).to_string();
                                            let pk = p.product_key.clone();
                                            h_flex()
                                                .id(SharedString::from(format!("ppass-{i}")))
                                                .min_h(px(64.)).py_2().px_3().rounded(px(10.)).items_center().border_b_1().border_color(pal.border_subtle)
                                                .child(v_flex().flex_1().min_w_0().pr_3()
                                                    .child(div().text_size(px(13.5)).font_medium().truncate().child(title))
                                                    .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(format!(
                                                        "Ozon SKU {}{}{}",
                                                        p.sku,
                                                        p.price_rub.map(|r| format!(" · {} ₽", r.round() as i64)).unwrap_or_default(),
                                                        p.sales_30d.map(|s| format!(" · 月销 {s}")).unwrap_or_default(),
                                                    ))))
                                                .child(v_flex().w(px(180.)).flex_shrink_0().pr_2()
                                                    .child(div().self_start().px_2p5().py_0p5().rounded_full().bg(pal.pill_bg).text_color(pal.text_secondary).text_size(px(11.5)).font_medium().child(p.reason_label.clone()))
                                                    .when_some(p.reason_note.clone(), |el, note| el.child(div().text_size(px(11.)).text_color(pal.text_muted).mt_0p5().truncate().child(note))))
                                                .child(div().w(px(110.)).flex_shrink_0().text_xs().text_color(pal.text_muted).child(p.decided_at.chars().take(10).collect::<String>()))
                                                .child(
                                                    h_flex().w(px(110.)).flex_shrink_0().justify_end().child(
                                                        h_flex().id(SharedString::from(format!("restore-{i}"))).gap_1().items_center().px_2p5().py_1().rounded_lg()
                                                            .bg(pal.soft_tint(pal.accent_blue, 0.12)).text_color(pal.accent_blue).text_size(px(11.5)).font_medium().cursor_pointer()
                                                            .on_click(cx.listener(move |this, _, _, cx| this.restore_passed(pk.clone(), cx)))
                                                            .child(Icon::new(IconName::RotateCcw).size(px(12.)))
                                                            .child("恢复选品"),
                                                    ),
                                                )
                                                .into_any_element()
                                        }).collect()
                                    }),
                            }),
                    ),
            )
            .children(insp_el)
            .children(fb_el)
    }
}

fn table_hdr(cols: [&'static str; 4], w: [f32; 3], pal: &Palette) -> Div {
    h_flex()
        .h(px(40.))
        .px_3()
        .items_center()
        .border_b_1()
        .border_color(pal.border_subtle)
        .text_size(px(11.5))
        .font_medium()
        .text_color(pal.text_muted)
        .child(div().flex_1().min_w_0().pr_3().child(cols[0]))
        .child(div().w(px(w[0])).flex_shrink_0().pr_2().child(cols[1]))
        .child(div().w(px(w[1])).flex_shrink_0().pr_2().child(cols[2]))
        .child(div().w(px(w[2])).flex_shrink_0().child(cols[3]))
}

fn empty_row(msg: &'static str, pal: &Palette) -> AnyElement {
    div()
        .py_12()
        .flex()
        .justify_center()
        .text_size(px(13.))
        .text_color(pal.text_muted)
        .child(msg)
        .into_any_element()
}

fn dev_kpi(label: &'static str, val: String, color: Hsla, pal: &Palette) -> Div {
    pal.card()
        .flex_1()
        .rounded(px(14.))
        .px_4()
        .py_3()
        .child(div().text_size(px(11.5)).text_color(pal.text_muted).child(label))
        .child(div().text_size(px(18.)).font_semibold().text_color(color).mt_0p5().child(val))
}
