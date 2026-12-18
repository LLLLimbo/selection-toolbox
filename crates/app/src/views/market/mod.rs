pub mod insight_panel;
mod insight_sections;

use crate::runtime::background::GlobalRuntime;
use crate::runtime::platform::open_local_path;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::store::AppStore;
use crate::state::theme::{format_insight_cycle_label, Palette};
use crate::views::market::insight_panel::render_market_insight_panel;
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::HtmlExportResult;

pub struct MarketDashboardView {
    store: Entity<AppStore>,
    selected_date: Option<String>,
    exporting: bool,
    export_res: Option<HtmlExportResult>,
    export_err: Option<String>,
    _sub: Subscription,
}

impl MarketDashboardView {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            selected_date: None,
            exporting: false,
            export_res: None,
            export_err: None,
            _sub: sub,
        }
    }

    fn export_html(&mut self, run_date: String, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        self.exporting = true;
        self.export_err = None;
        cx.notify();

        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let rx = tokio.spawn_for_ui(async move {
            let output_dir = directories::UserDirs::new()
                .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| rt.data_dir.join("exports"));
            rt.service
                .export_run_html_report(&run_date, &output_dir)
                .await
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.exporting = false;
                    match res {
                        Ok(r) => v.export_res = Some(r),
                        Err(e) => v.export_err = Some(e.to_string()),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for MarketDashboardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let state = self.store.read(cx);

        let active_entry = if state.insights.is_empty() {
            None
        } else {
            self.selected_date
                .as_deref()
                .and_then(|d| state.insights.iter().find(|e| e.run_date == d))
                .or_else(|| state.insights.first())
        };

        let effective_insight = active_entry
            .map(|e| &e.insight)
            .or_else(|| state.queue.as_ref().and_then(|q| q.insight.as_ref()));
        let effective_date = active_entry
            .map(|e| e.run_date.clone())
            .or_else(|| state.queue.as_ref().and_then(|q| q.run_date.clone()));

        let interval_days = state.settings.insight_interval_days;
        let insight_dates: Vec<String> = state.insights.iter().map(|e| e.run_date.clone()).collect();
        let current_date_sel = active_entry.map(|e| e.run_date.clone());
        let known_titles = state.known_product_titles();

        v_flex()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            // Top Bar
            .child(
                h_flex()
                    .px_7()
                    .py_4()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(pal.border_subtle)
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(div().text_size(px(18.)).font_bold().child("市场大盘洞察"))
                            .child(div().text_size(px(12.)).text_color(pal.text_muted).child(format!(
                                "{}更新俄语区核心大盘数据、高增类目、4 个月消费日历与税费汇率预警",
                                format_insight_cycle_label(interval_days)
                            ))),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .children(insight_dates.into_iter().take(5).map(|d| {
                                let is_sel = current_date_sel.as_deref() == Some(d.as_str());
                                let d_click = d.clone();
                                div()
                                    .id(SharedString::from(format!("ins-date-{d}")))
                                    .px_2p5()
                                    .py_1()
                                    .rounded_lg()
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(if is_sel { pal.pill_active } else { pal.pill_bg })
                                    .text_color(if is_sel { pal.text_primary } else { pal.text_secondary })
                                    .font_medium()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_date = Some(d_click.clone());
                                        this.export_res = None;
                                        cx.notify();
                                    }))
                                    .child(format!("{d} 期"))
                            }))
                            .when_some(effective_date.clone(), |el, d| {
                                let exporting = self.exporting;
                                el.child(
                                    h_flex()
                                        .id("market-export-html")
                                        .gap_1p5()
                                        .items_center()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_xl()
                                        .bg(pal.pill_bg)
                                        .border_1()
                                        .border_color(pal.border_subtle)
                                        .text_xs()
                                        .font_medium()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.export_html(d.clone(), cx);
                                        }))
                                        .child(Icon::new(IconName::Download).size(px(13.)))
                                        .child(if exporting { "导出中..." } else { "导出网页版报告" }),
                                )
                            }),
                    ),
            )
            // Export Result Banner
            .when(self.export_res.is_some() || self.export_err.is_some(), |el| {
                let is_err = self.export_err.is_some();
                let accent = if is_err { pal.accent_red } else { pal.accent_emerald };
                let msg = if let Some(err) = &self.export_err {
                    format!("导出失败：{err}")
                } else if let Some(res) = &self.export_res {
                    format!(
                        "已导出离线网页版报告「{}」（含 {} 品与 {} 份深度报告），可直接发微信/飞书群双击打开",
                        res.file_name, res.item_count, res.report_count
                    )
                } else {
                    String::new()
                };
                el.child(
                    h_flex()
                        .mx_7()
                        .mt_3()
                        .px_4()
                        .py_2p5()
                        .rounded_xl()
                        .justify_between()
                        .items_center()
                        .gap_3()
                        .bg(pal.soft_tint(accent, 0.12))
                        .border_1()
                        .border_color(pal.soft_tint(accent, 0.28))
                        .text_xs()
                        .child(msg)
                        .when_some(self.export_res.clone(), |el, res| {
                            let fp = res.file_path.clone();
                            let dp = res.dir_path.clone();
                            el.child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        h_flex()
                                            .id("market-open-exported-file")
                                            .gap_1()
                                            .items_center()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_lg()
                                            .bg(pal.accent_emerald)
                                            .text_color(rgb(0xffffff))
                                            .font_semibold()
                                            .cursor_pointer()
                                            .on_click(move |_, _, _| {
                                                let _ = open_local_path(&fp);
                                            })
                                            .child(Icon::new(IconName::FileText).size(px(12.)))
                                            .child("浏览器打开"),
                                    )
                                    .child(
                                        h_flex()
                                            .id("market-open-exported-dir")
                                            .gap_1()
                                            .items_center()
                                            .px_2p5()
                                            .py_1()
                                            .rounded_lg()
                                            .bg(pal.card_bg)
                                            .border_1()
                                            .border_color(pal.border_subtle)
                                            .cursor_pointer()
                                            .on_click(move |_, _, _| {
                                                let _ = open_local_path(&dp);
                                            })
                                            .child(Icon::new(IconName::FolderOpen).size(px(12.)))
                                            .child("打开文件夹"),
                                    ),
                            )
                        }),
                )
            })
            // Scrollable Main Canvas
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("market-scroll")
                            .size_full()
                            .overflow_y_scrollbar()
                            .px_7()
                            .py_5()
                            .child(
                                v_flex()
                                    .w_full()
                                    .max_w(px(1160.))
                                    .mx_auto()
                                    .pb_6()
                                    .child(render_market_insight_panel(
                                        effective_insight,
                                        effective_date.as_deref(),
                                        state.all_today_products(),
                                        Some(&known_titles),
                                        interval_days,
                                        Some(self.store.clone()),
                                        &pal,
                                    )),
                            ),
                    ),
            )
    }
}
