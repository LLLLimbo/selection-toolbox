use crate::components::product_drawer::{decision_label, render_product_drawer, tier_label, DrawerCallbacks};
use crate::components::product_image::{render_product_thumb, resolve_product_image, GlobalImageRegistry};
use crate::components::run_outcome::run_outcome;
use crate::runtime::background::GlobalRuntime;
use crate::runtime::platform::{open_external_url, open_local_path};
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::store::{dispatch_decision, AppStore};
use crate::state::theme::{animate_card_in, format_cny, format_int, format_rub, Palette};
use crate::views::market::insight_panel::render_market_insight_panel;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{DecisionInput, ExploreCardItem, HtmlExportResult, RecRunDetailResponse};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum DetailTab {
    #[default]
    Items,
    Funnel,
    Insight,
}

pub struct HistoryReportsView {
    store: Entity<AppStore>,
    search_input: Entity<InputState>,
    only_insight: bool,
    selected_date: Option<String>,
    revision: u64,
    detail_request: u64,
    tier_filter: String,
    detail_tab: DetailTab,
    detail: Option<RecRunDetailResponse>,
    loading: bool,
    drawer_item: Option<ExploreCardItem>,
    exporting: bool,
    export_res: Option<HtmlExportResult>,
    _subs: Vec<Subscription>,
}

impl HistoryReportsView {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索日期或大盘关键词..."));
        let img_reg = cx.global::<GlobalImageRegistry>().0.clone();
        let mut subs = Vec::new();
        subs.push(cx.observe(&store, |this, _, cx| {
            let revision = this.store.read(cx).snapshot_revision;
            if revision != this.revision || this.selected_date.is_none() {
                this.revision = revision;
                let date = this.selected_date.clone().or_else(|| this.store.read(cx).runs.first().map(|r| r.run_date.clone()));
                if let Some(day) = date {
                    this.load_run(day, cx);
                }
            }
            cx.notify();
        }));
        subs.push(cx.observe(&img_reg, |_, _, cx| cx.notify()));
        subs.push(cx.subscribe(&search_input, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));

        let mut view = Self {
            store,
            search_input,
            only_insight: false,
            selected_date: None,
            revision: 0,
            detail_request: 0,
            tier_filter: "all".to_string(),
            detail_tab: DetailTab::Items,
            detail: None,
            loading: false,
            drawer_item: None,
            exporting: false,
            export_res: None,
            _subs: subs,
        };
        if let Some(first) = view.store.read(cx).runs.first().map(|r| r.run_date.clone()) {
            view.load_run(first, cx);
        }
        view
    }

    pub fn open_report(&mut self, run_date: String, cx: &mut Context<Self>) {
        self.detail_tab = DetailTab::Items;
        self.tier_filter = "all".into();
        self.load_run(run_date, cx);
    }

    fn load_run(&mut self, run_date: String, cx: &mut Context<Self>) {
        if self.selected_date.as_ref() != Some(&run_date) {
            self.detail = None;
        }
        self.selected_date = Some(run_date.clone());
        self.loading = true;
        self.export_res = None;
        cx.notify();

        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        self.detail_request = self.detail_request.wrapping_add(1);
        let request = self.detail_request;
        let session = rt.service.session().clone();
        let requested = run_date.clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.get_rec_run_detail(&run_date).await });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    if !session.active() || v.detail_request != request || v.selected_date.as_ref() != Some(&requested) {
                        return;
                    }
                    v.loading = false;
                    v.detail = res.ok();
                    if let Some(item) = v.drawer_item.as_ref() {
                        v.drawer_item = v.detail.as_ref().and_then(|d| d.items.iter().find(|p| p.product_key == item.product_key)).cloned();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn quick_action(&mut self, pk: String, act: &'static str, cx: &mut Context<Self>) {
        let lbl = match act {
            "research" => "已加入深度调研队列",
            "candidate" => "已加入候选池",
            _ => "已加入观察池",
        };
        dispatch_decision(
            self.store.clone(),
            DecisionInput { product_key: pk, action: act.to_string(), reason_code: None, reason_note: None },
            lbl.to_string(),
            cx,
        );
        if let Some(d) = self.selected_date.clone() {
            self.load_run(d, cx);
        }
    }

    fn export_html(&mut self, run_date: String, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        self.exporting = true;
        cx.notify();
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            let output_dir = rt.data_dir.join("exports");
            rt.service.export_run_html_report(&run_date, &output_dir).await
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.exporting = false;
                    match res {
                        Ok(r) => v.export_res = Some(r),
                        Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("导出失败：{e}"), true, false); cx.notify(); }),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for HistoryReportsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let query = self.search_input.read(cx).value().trim().to_lowercase();
        let runs: Vec<_> = self
            .store
            .read(cx)
            .runs
            .iter()
            .filter(|r| !self.only_insight || r.has_insight)
            .filter(|r| {
                query.is_empty()
                    || r.run_date.to_lowercase().contains(&query)
                    || r.insight_headline.as_deref().unwrap_or("").to_lowercase().contains(&query)
            })
            .cloned()
            .collect();

        let drawer_el = self.drawer_item.clone().map(|item| {
            let v_entity = cx.entity().clone();
            let v_close = v_entity.clone();
            let store_jump = self.store.clone();
            render_product_drawer(
                &item,
                &pal,
                DrawerCallbacks {
                    on_close: Rc::new(move |_, cx| {
                        v_close.update(cx, |this, cx| { this.drawer_item = None; cx.notify(); });
                    }),
                    on_quick_action: Some(Rc::new(move |pk, act, _, cx| {
                        v_entity.update(cx, |this, cx| {
                            this.quick_action(pk, act, cx);
                            this.drawer_item = None;
                            cx.notify();
                        });
                    })),
                    on_jump_report: Some(Rc::new(move |pk, _, cx| {
                        store_jump.update(cx, |s, cx| { s.jump_to_research(Some(pk)); cx.notify(); });
                    })),
                },
                cx,
            )
        });

        let interval_days = self.store.read(cx).settings.insight_interval_days;

        h_flex()
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            // Left 276px Date Timeline
            .child(
                v_flex()
                    .w(px(276.))
                    .h_full()
                    .min_h_0()
                    .flex_shrink_0()
                    .bg(pal.sidebar_bg)
                    .border_r_1()
                    .border_color(pal.border_subtle)
                    .p_3p5()
                    .gap_2p5()
                    .child(
                        v_flex().px_1()
                            .child(div().text_size(px(14.)).font_bold().child("历史选品报告"))
                            .child(div().text_size(px(11.5)).text_color(pal.text_muted).mt_0p5().child("按日期归档全部历史日报，随时复盘与导出分享")),
                    )
                    .child(Input::new(&self.search_input))
                    .child(
                        h_flex()
                            .id("hist-only-insight")
                            .gap_2().items_center().px_1().text_xs().text_color(pal.text_secondary).cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| { this.only_insight = !this.only_insight; cx.notify(); }))
                            .child(
                                div().w(px(14.)).h(px(14.)).rounded_sm().border_1()
                                    .border_color(if self.only_insight { pal.accent_blue } else { pal.border_subtle })
                                    .bg(if self.only_insight { pal.accent_blue } else { gpui_kit::transparent_black() })
                                    .flex().items_center().justify_center()
                                    .when(self.only_insight, |el| el.child(Icon::new(IconName::Check).size(px(10.)).text_color(rgb(0xffffff)))),
                            )
                            .child("仅看含大盘洞察的周一"),
                    )
                    .child(
                        div()
                            .id("hist-runs-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(v_flex().gap_1p5().pb_4().children(if runs.is_empty() {
                                vec![div().rounded_xl().p_4().mt_4().bg(pal.pill_bg).text_xs().text_color(pal.text_muted).child("暂无符合条件的选品记录").into_any_element()]
                            } else {
                                runs.into_iter().enumerate().map(|(i, r)| {
                                    let is_sel = self.selected_date.as_deref() == Some(r.run_date.as_str());
                                    let d = r.run_date.clone();
                                    v_flex()
                                        .id(SharedString::from(format!("hist-run-{i}")))
                                        .p_3().rounded_xl().cursor_pointer()
                                        .bg(if is_sel { pal.card_bg } else { gpui_kit::transparent_black() })
                                        .border_1().border_color(if is_sel { pal.border_glass } else { gpui_kit::transparent_black() })
                                        .when(is_sel, |el| el.shadow(pal.pill_shadow()))
                                        .when(!is_sel, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                                        .gap_1()
                                        .on_click(cx.listener(move |this, _, _, cx| this.load_run(d.clone(), cx)))
                                        .child(
                                            h_flex().justify_between().items_center().gap_2()
                                                .child(
                                                    h_flex().gap_1p5().items_center().text_size(px(13.)).font_bold()
                                                        .child(Icon::new(IconName::Calendar).size(px(12.)).text_color(pal.accent_blue))
                                                        .child(r.run_date.clone()),
                                                )
                                                .when(r.has_insight, |el| {
                                                    el.child(div().px_1p5().py_0p5().rounded_full().bg(pal.soft_tint(pal.accent_blue, 0.12)).text_color(pal.accent_blue).text_size(px(10.5)).font_medium().child("含大盘"))
                                                }),
                                        )
                                        .children(run_outcome(&r, &pal))
                                        .child(
                                            h_flex().gap_1p5().text_size(px(11.5)).text_color(pal.text_muted)
                                                .child(format!("已处理 {}/{} 款", r.decided_count, r.actual_count))
                                                .when(r.researched_count > 0, |el| {
                                                    el.child(div().text_color(pal.accent_emerald).child(format!("· {} 深调", r.researched_count)))
                                                }),
                                        )
                                        .when_some(r.insight_headline.clone(), |el, hl| {
                                            el.child(div().text_size(px(11.5)).text_color(pal.text_secondary).truncate().child(hl))
                                        })
                                        .into_any_element()
                                }).collect()
                            })),
                    ),
            )
            // Right Full Historical Report Archive
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_h_0()
                    .overflow_hidden()
                    .when_some(self.detail.clone(), |el, det| {
                        let exporting = self.exporting;
                        let sd_exp = det.run_date.clone();
                        let tabs = [
                            (DetailTab::Items, format!("当日推荐清单（{}）", det.items.len())),
                            (DetailTab::Funnel, "筛选过程与已否决热门品".to_string()),
                            (DetailTab::Insight, if det.insight.is_some() { "当日市场大盘".to_string() } else { "当日市场大盘（无）".to_string() }),
                        ];
                        el.child(
                            h_flex()
                                .px_7().py_4().justify_between().items_center().gap_3().flex_wrap()
                                .border_b_1().border_color(pal.border_subtle).flex_shrink_0()
                                .child(
                                    v_flex().gap_2()
                                        .child(div().text_size(px(17.)).font_bold().child(format!("{} 选品日报（共 {} 品）", det.run_date, det.items.len())))
                                    .when_some(det.outcome.as_ref(), |el, outcome| el.child(div().text_xs().text_color(pal.text_secondary)
                                        .child(outcome.summary(det.actual_count, det.requested))))
                                        .child(h_flex().gap_1p5().children(tabs.into_iter().map(|(tab, lbl)| {
                                            let active = self.detail_tab == tab;
                                            div()
                                                .id(SharedString::from(format!("hist-tab-{tab:?}")))
                                                .px_3().py_1p5().rounded_lg().text_xs().font_medium().cursor_pointer()
                                                .bg(if active { pal.pill_active } else { pal.pill_bg })
                                                .text_color(if active { pal.text_primary } else { pal.text_secondary })
                                                .when(active, |el| el.shadow(pal.pill_shadow()))
                                                .when(!active, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                                                .on_click(cx.listener(move |this, _, _, cx| { this.detail_tab = tab; cx.notify(); }))
                                                .child(lbl)
                                        }))),
                                )
                                .child(
                                    h_flex()
                                        .id("hist-export-html")
                                        .gap_1p5().items_center().px_4().py_2().rounded_xl()
                                        .bg(pal.accent_blue).text_color(rgb(0xffffff)).text_size(px(12.5)).font_semibold().cursor_pointer()
                                        .hover(|s| s.opacity(0.88))
                                        .on_click(cx.listener(move |this, _, _, cx| this.export_html(sd_exp.clone(), cx)))
                                        .child(Icon::new(IconName::Download).size(px(14.)))
                                        .child(if exporting { "正在生成离线网页..." } else { "导出离线网页版报告 (.html)" }),
                                ),
                        )
                    })
                    .when_some(self.export_res.clone(), |el, res| {
                        let fp = res.file_path.clone();
                        let dp = res.dir_path.clone();
                        el.child(
                            h_flex()
                                .mx_7().mt_3().px_4().py_2p5().rounded_xl().justify_between().items_center().gap_3().text_size(px(12.5))
                                .bg(pal.soft_tint(pal.accent_emerald, 0.12)).border_1().border_color(pal.soft_tint(pal.accent_emerald, 0.28))
                                .child(format!(
                                    "已导出 {}（{} KB，含 {} 品与 {} 份深度报告），可直接发给老板或采购双击打开",
                                    res.file_name, res.size_bytes / 1024, res.item_count, res.report_count
                                ))
                                .child(
                                    h_flex().gap_2()
                                        .child(h_flex().id("hist-open-file").gap_1().items_center().px_2p5().py_1().rounded_lg().bg(pal.accent_emerald).text_color(rgb(0xffffff)).text_size(px(11.5)).font_semibold().cursor_pointer()
                                            .on_click(move |_, _, _| { let _ = open_local_path(&fp); }).child(Icon::new(IconName::FileText).size(px(12.))).child("立即打开"))
                                        .child(h_flex().id("hist-open-dir").gap_1().items_center().px_2p5().py_1().rounded_lg().bg(pal.card_bg).border_1().border_color(pal.border_subtle).text_size(px(11.5)).cursor_pointer()
                                            .on_click(move |_, _, _| { let _ = open_local_path(&dp); }).child(Icon::new(IconName::FolderOpen).size(px(12.))).child("打开文件夹")),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .w_full()
                            .min_h_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("hist-detail-scroll")
                                    .size_full()
                                    .overflow_y_scrollbar()
                                    .px_7()
                                    .py_4()
                                    .child(match (&self.detail, self.loading) {
                                (_, true) => div().py_12().text_size(px(13.)).text_color(pal.text_muted).child("正在加载该期选品日报...").into_any_element(),
                                (None, false) => div().py_12().text_size(px(13.)).text_color(pal.text_muted).child(
                                    self.selected_date.as_deref().map(|d| format!("未能读取 {d} 的选品记录")).unwrap_or_else(|| "请在左侧选择一期历史选品报告".into())
                                ).into_any_element(),
                                (Some(det), false) => match self.detail_tab {
                                    DetailTab::Items => {
                                        let items: Vec<_> = det.items.iter().filter(|it| self.tier_filter == "all" || it.tier == self.tier_filter).cloned().collect();
                                        animate_card_in(
                                            v_flex()
                                                .gap_3().pb_6()
                                                .child(
                                                    h_flex().justify_between().items_center().flex_wrap().gap_2()
                                                        .child(h_flex().gap_1p5().children([("all", "全部"), ("main", "主推"), ("early", "提前布局"), ("secondary", "次推"), ("watch", "观察")].into_iter().map(|(id, lbl)| {
                                                            let active = self.tier_filter == id;
                                                            let id_s = id.to_string();
                                                            div().id(SharedString::from(format!("htier-{id}"))).px_2p5().py_1().rounded_full().text_size(px(11.5)).font_medium().cursor_pointer()
                                                                .bg(if active { pal.accent_blue } else { pal.pill_bg })
                                                                .text_color(if active { rgb(0xffffff).into() } else { pal.text_secondary })
                                                                .on_click(cx.listener(move |this, _, _, cx| { this.tier_filter = id_s.clone(); cx.notify(); }))
                                                                .child(lbl)
                                                        })))
                                                        .child(div().text_xs().text_color(pal.text_muted).child("点击任意商品可展开完整详情抽屉（含跨境先例、长尾词与 7 维评分）")),
                                                )
                                                .child(
                                                    pal.card().w_full().overflow_hidden()
                                                        .child(
                                                            h_flex().w_full().px_3().py_2p5().bg(pal.pill_bg).border_b_1().border_color(pal.border_subtle).text_size(px(12.)).font_medium().text_color(pal.text_muted)
                                                                .child(div().flex_1().min_w_0().pr_3().child("商品"))
                                                                .child(div().w(px(108.)).flex_shrink_0().pr_2().child("档位 / 分"))
                                                                .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().child("售价"))
                                                                .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().child("30天销量"))
                                                                .child(h_flex().w(px(64.)).flex_shrink_0().justify_end().pr_3().child("重量"))
                                                                .child(h_flex().w(px(76.)).flex_shrink_0().justify_end().pr_3().child("采购上限"))
                                                                .child(div().w(px(126.)).flex_shrink_0().pr_2().child("当前状态"))
                                                                .child(h_flex().w(px(94.)).flex_shrink_0().justify_end().child("操作")),
                                                        )
                                                        .children(items.into_iter().enumerate().map(|(i, it)| {
                                                            let thumb = resolve_product_image(it.cached_images.first().map(String::as_str), it.image_urls.first().map(String::as_str), cx);
                                                            let title = it.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&it.title_ru).to_string();
                                                            let sub = it.core_keyword.as_ref().map(|k| k.ru.clone()).unwrap_or_else(|| it.sku.clone());
                                                            let it_draw = it.clone();
                                                            let (pk_r, pk_c, pk_rep) = (it.product_key.clone(), it.product_key.clone(), it.product_key.clone());
                                                            let url = it.ozon_url.clone().unwrap_or_else(|| format!("https://www.ozon.ru/product/{}/", it.sku));
                                                            let (t_bg, t_fg) = match it.tier.as_str() {
                                                                "main" => (pal.soft_tint(pal.accent_emerald, 0.14), pal.accent_emerald),
                                                                "early" => (pal.soft_tint(pal.accent_blue, 0.14), pal.accent_blue),
                                                                _ => (pal.pill_bg, pal.text_secondary),
                                                            };
                                                            h_flex()
                                                                .id(SharedString::from(format!("hrow-{i}")))
                                                                .w_full().px_3().py_2p5().items_center().border_b_1().border_color(pal.border_subtle).text_size(px(12.5)).cursor_pointer()
                                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                                .on_click(cx.listener(move |this, _, _, cx| { this.drawer_item = Some(it_draw.clone()); cx.notify(); }))
                                                                .child(h_flex().flex_1().min_w_0().gap_2p5().pr_3().items_center()
                                                                    .child(render_product_thumb(thumb, px(40.), px(40.), ObjectFit::Cover, &pal))
                                                                    .child(v_flex().flex_1().min_w_0().child(div().font_medium().truncate().child(title)).children(crate::components::run_outcome::reentry(&it, &pal)).child(div().text_size(px(11.)).text_color(pal.text_muted).truncate().child(sub))))
                                                                .child(h_flex().w(px(108.)).flex_shrink_0().items_center().pr_2().child(div().px_2().py_0p5().rounded_full().bg(t_bg).text_color(t_fg).text_size(px(11.)).font_semibold().child(format!("{} · {:.1}", tier_label(&it.tier), it.total_score))))
                                                                .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().child(format_rub(it.price_rub)))
                                                                .child(h_flex().w(px(74.)).flex_shrink_0().justify_end().pr_3().font_medium().child(format_int(it.sales_30d)))
                                                                .child(h_flex().w(px(64.)).flex_shrink_0().justify_end().pr_3().child(it.weight_g.map(|w| format!("{w:.0} g")).unwrap_or_else(|| "—".into())))
                                                                .child(h_flex().w(px(76.)).flex_shrink_0().justify_end().pr_3().font_semibold().text_color(if it.purchase_ceiling_cny.unwrap_or(0.0) > 0.0 { pal.accent_emerald } else { pal.accent_red }).child(format_cny(it.purchase_ceiling_cny)))
                                                                .child(h_flex().w(px(126.)).flex_shrink_0().gap_1().items_center().flex_wrap().pr_2()
                                                                    .child(if let Some(d) = it.current_decision.as_deref() {
                                                                        div().px_2().py_0p5().rounded_full().bg(pal.pill_bg).text_size(px(11.)).text_color(pal.text_secondary).child(decision_label(d).to_string())
                                                                    } else {
                                                                        div().text_size(px(11.)).text_color(pal.text_muted).child("未处理")
                                                                    })
                                                                    .when(it.has_research_report, |el| {
                                                                        el.child(div().id(SharedString::from(format!("hrep-{i}"))).px_1p5().py_0p5().rounded_full().bg(pal.soft_tint(pal.accent_emerald, 0.14)).text_color(pal.accent_emerald).text_size(px(10.5)).font_semibold().cursor_pointer()
                                                                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                                            .on_click(cx.listener(move |this, _, _, cx| { this.store.update(cx, |s, cx| { s.jump_to_research(Some(pk_rep.clone())); cx.notify(); }); }))
                                                                            .child(it.latest_verdict_label.clone().unwrap_or_else(|| "看报告".into())))
                                                                    }))
                                                                .child(h_flex().w(px(94.)).flex_shrink_0().gap_1().items_center().justify_end().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                                    .when(it.current_decision.as_deref() != Some("pass"), |el| el.child(icon_op(format!("hr-{i}"), IconName::Microscope, pal.accent_blue, &pal, cx.listener(move |this, _, _, cx| this.quick_action(pk_r.clone(), "research", cx))))
                                                                    .child(icon_op(format!("hc-{i}"), IconName::Sparkles, pal.accent_emerald, &pal, cx.listener(move |this, _, _, cx| this.quick_action(pk_c.clone(), "candidate", cx)))))
                                                                    .child(icon_op(format!("ho-{i}"), IconName::ExternalLink, pal.text_secondary, &pal, move |_, _, _| { let _ = open_external_url(&url); })))
                                                        })),
                                                ),
                                            SharedString::from(format!("hist-items-{}", det.run_date)),
                                        ).into_any_element()
                                    }
                                    DetailTab::Funnel => animate_card_in(
                                        v_flex()
                                            .max_w(px(960.)).gap_5().pb_6()
                                            .when_some(det.funnel.as_ref(), |el, f| {
                                                let boxes = [
                                                    ("命中类目", f.categories), ("跨境新链接", f.products), ("人工排查", f.reviewed),
                                                    ("保留候选", f.candidates), ("查核心词", f.keywords_checked), ("最终入选", f.selected),
                                                ];
                                                el.child(pal.card().p_5().gap_3()
                                                    .child(div().text_size(px(15.)).font_semibold().child(format!("三层筛选漏斗（怎么筛出这 {} 个品）", det.items.len())))
                                                    .child(h_flex().gap_2p5().flex_wrap().children(boxes.into_iter().map(|(k, v)| {
                                                        v_flex().flex_1().min_w(px(120.)).rounded_xl().p_3().bg(pal.pill_bg)
                                                            .child(div().text_size(px(11.)).text_color(pal.text_muted).child(k))
                                                            .child(div().text_size(px(20.)).font_bold().mt_0p5().child(v.map(|n| n.to_string()).unwrap_or_else(|| "—".into())))
                                                    }))))
                                            })
                                            .when(!det.notes.is_empty(), |el| {
                                                el.child(pal.card().p_5().gap_2()
                                                    .child(div().text_size(px(15.)).font_semibold().child("本轮时间窗口判断与选品备注"))
                                                    .children(det.notes.iter().map(|n| div().text_size(px(13.)).text_color(pal.text_secondary).child(format!("• {n}")))))
                                            })
                                            .when(!det.rejected_hot.is_empty(), |el| {
                                                el.child(pal.card().w_full().p_5().gap_3()
                                                    .child(div().text_size(px(15.)).font_semibold().child("已否决的高风险热门品（避坑参考）"))
                                                    .children(det.rejected_hot.chunks(2).map(|chunk| {
                                                        h_flex().w_full().gap_3().items_stretch().children(chunk.iter().map(|rj| {
                                                            v_flex().flex_1().min_w_0().rounded_xl().p_3p5().bg(pal.pill_bg).border_l_2().border_color(pal.accent_red).gap_1()
                                                                .child(div().text_size(px(13.5)).font_semibold().child(rj.category.clone()))
                                                                .child(div().text_xs().text_color(pal.text_muted).child(rj.evidence.clone()))
                                                                .child(div().text_size(px(12.5)).child(rj.reason.clone()))
                                                        }))
                                                        .when(chunk.len() == 1, |row| row.child(div().flex_1().min_w_0()))
                                                    })))
                                            })
                                            .child(pal.card().p_5().gap_2()
                                                .child(div().text_size(px(14.5)).font_semibold().child("7 维评分与分档规则说明"))
                                                .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(crate::state::selection::scoring_reference()))
                                                .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(
                                                    "下一个季节节点的商品归入「提前布局」。至少 3 个跨境新链接已跑出的归入「主推」。其余总分 ≥ 3.5 的归入「次推」，其余为「观察」。采购价上限 ≤ 0 时自动降级并标明利润不足。",
                                                ))),
                                        SharedString::from(format!("hist-funnel-{}", det.run_date)),
                                    ).into_any_element(),
                                    DetailTab::Insight => v_flex().w_full().max_w(px(1120.)).pb_6().child(render_market_insight_panel(
                                        det.insight.as_ref(),
                                        Some(&det.run_date),
                                        &det.items,
                                        None,
                                        interval_days,
                                        None,
                                        &pal,
                                    )).into_any_element(),
                                },
                            }),
                            ),
                    ),
            )
            .children(drawer_el)
    }
}

fn icon_op(
    id: String,
    icon: IconName,
    fg: Hsla,
    pal: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover = pal.pill_hover;
    div()
        .id(SharedString::from(id))
        .p_1p5()
        .rounded_lg()
        .bg(pal.pill_bg)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(on_click)
        .child(Icon::new(icon).size(px(13.)))
}
