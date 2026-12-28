pub mod overview;
pub mod report_body;
pub mod report_sections;
pub mod trend_chart;

use crate::components::economics_calc::EconomicsCalculator;
use crate::components::product_image::GlobalImageRegistry;
use crate::runtime::background::GlobalRuntime;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::store::{refresh_store, AppStore};
use crate::state::theme::{animate_card_in, Palette};
use crate::views::research::overview::render_research_overview;
use crate::views::research::report_body::{build_handoff_brief, render_report_content};
use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{ResearchReportView, ResearchTaskView};
use std::time::Duration;

const OVERVIEW_ID: &str = "__overview__";

pub struct DeepResearchView {
    store: Entity<AppStore>,
    selected_product_key: String, // OVERVIEW_ID or actual product_key
    reports: Vec<ResearchReportView>,
    selected_report_id: Option<String>,
    loading_reports: bool,
    show_markdown: bool,
    calculator: Option<(String, Entity<EconomicsCalculator>)>,
    _subs: Vec<Subscription>,
}

impl DeepResearchView {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let img_reg = cx.global::<GlobalImageRegistry>().0.clone();
        let subs = vec![
            cx.observe(&store, |this, _, cx| {
                this.sync_selection(cx);
                cx.notify();
            }),
            cx.observe(&img_reg, |_, _, cx| cx.notify()),
        ];
        let mut view = Self {
            store,
            selected_product_key: OVERVIEW_ID.to_string(),
            reports: Vec::new(),
            selected_report_id: None,
            loading_reports: false,
            show_markdown: false,
            calculator: None,
            _subs: subs,
        };
        view.sync_selection(cx);
        view
    }

    fn sync_selection(&mut self, cx: &mut Context<Self>) {
        let focus = self.store.read(cx).focus_research_key.clone();
        if let Some(pk) = focus {
            self.store.update(cx, |s, _| s.focus_research_key = None);
            self.select_product(pk, cx);
        }
    }

    pub fn select_overview(&mut self, cx: &mut Context<Self>) {
        self.selected_product_key = OVERVIEW_ID.to_string();
        self.reports.clear();
        self.selected_report_id = None;
        self.calculator = None;
        self.show_markdown = false;
        cx.notify();
    }

    pub fn select_product(&mut self, product_key: String, cx: &mut Context<Self>) {
        if self.selected_product_key == product_key && !self.reports.is_empty() {
            return;
        }
        self.selected_product_key = product_key.clone();
        self.loading_reports = true;
        self.show_markdown = false;
        self.reports.clear();
        self.selected_report_id = None;
        self.calculator = None;
        cx.notify();

        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let rx = tokio.spawn_for_ui(async move { rt.service.list_reports_for_product(&product_key).await });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(list)) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading_reports = false;
                    let first_id = list.iter().find(|r| !r.is_orphan_draft).or_else(|| list.first()).map(|r| r.report_id.clone());
                    v.reports = list;
                    v.selected_report_id = first_id;
                    cx.notify();
                });
            } else {
                let _ = this.update(cx, |v, cx| { v.loading_reports = false; cx.notify(); });
            }
        })
        .detach();
    }

    fn run_task_op(&mut self, op: &'static str, id: String, cx: &mut Context<Self>) {
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            match op {
                "boost" => rt.service.boost_research_task(&id).await.map(|_| "已置顶优先"),
                "cancel" => rt.service.cancel_research_task(&id).await.map(|_| "已取消任务"),
                "retry" => rt.service.retry_research_task(&id).await.map(|_| "已重新排队"),
                "rerun" => rt.service.enqueue_research_task(&id, 10, Some("运营手动发起重新调研".into())).await.map(|_| "已发起新一轮深度调研"),
                _ => Ok("完成"),
            }
        });

        cx.spawn(async move |_, cx| {
            if let Ok(res) = rx.await {
                cx.update(|cx| match res {
                    Ok(msg) => {
                        store.update(cx, |s, cx| { s.show_toast(msg, false, false); cx.notify(); });
                        refresh_store(store, cx);
                    }
                    Err(e) => store.update(cx, |s, cx| { s.show_toast(format!("操作失败：{e}"), true, false); cx.notify(); }),
                });
            }
        })
        .detach();
    }

    fn ensure_calculator(&mut self, rep: &ResearchReportView, window: &mut Window, cx: &mut Context<Self>) {
        if self.calculator.as_ref().map(|(id, _)| id.as_str()) == Some(rep.report_id.as_str()) {
            return;
        }
        let econ_cfg = self.store.read(cx).settings.economics.clone();
        let econ = rep.report.get("economics");
        let price = econ.and_then(|e| e.get("price_rub")).and_then(|v| v.as_f64()).unwrap_or(1290.0);
        let weight = econ.and_then(|e| e.get("weight_g")).and_then(|v| v.as_f64()).unwrap_or(400.0);
        let ret = econ
            .and_then(|e| e.get("assumptions").and_then(|a| a.get("return_rate_pct")).or_else(|| e.get("return_rate_pct")))
            .and_then(|v| v.as_f64())
            .unwrap_or(12.0);
        let ref_c = econ.and_then(|e| e.get("reference_cost_cny")).and_then(|v| v.as_f64());
        let ref_src = econ.and_then(|e| e.get("reference_cost_source")).and_then(|v| v.as_str()).map(str::to_string);
        let line_sc = econ.and_then(|e| e.get("line_scenario")).and_then(|ls| {
            Some((ls.get("price_rub")?.as_f64()?, ls.get("weight_g")?.as_f64()?))
        });

        let entity = cx.new(|cx| {
            EconomicsCalculator::new(econ_cfg, price, weight, ret, ref_c, ref_src, line_sc, window, cx)
        });
        self.calculator = Some((rep.report_id.clone(), entity));
    }
}

fn step_label(step: Option<&str>) -> &str {
    match step {
        Some("prepare") => "准备历史与背景",
        Some("benchmark") => "分析标杆 Top 100",
        Some("lifecycle") => "分析 24 个月趋势",
        Some("inventory") => "检索店小秘货盘",
        Some("economics") => "核算成本与定价",
        Some(s) => s,
        None => "准备中",
    }
}

impl Render for DeepResearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let state = self.store.read(cx);
        let tasks = state.tasks.clone();
        let latest_reports = state.latest_reports.clone();
        let all_products = state.all_today_products().to_vec();

        let is_overview = self.selected_product_key == OVERVIEW_ID;
        let selected_task: Option<ResearchTaskView> = if is_overview {
            None
        } else {
            tasks.iter().find(|t| t.product_key == self.selected_product_key).cloned()
        };

        let formal_reports: Vec<_> = self.reports.iter().filter(|r| !r.is_orphan_draft).cloned().collect();
        let orphan_drafts: Vec<_> = self.reports.iter().filter(|r| r.is_orphan_draft).cloned().collect();
        let active_report = self
            .selected_report_id
            .as_deref()
            .and_then(|id| self.reports.iter().find(|r| r.report_id == id))
            .or_else(|| formal_reports.first())
            .cloned();

        if let Some(ref rep) = active_report {
            self.ensure_calculator(rep, window, cx);
        }

        h_flex()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            // Left 276px Task Queue Sidebar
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
                    .gap_2()
                    .child(
                        div().px_1p5().py_1().text_size(px(11.5)).font_semibold().text_color(pal.text_muted)
                            .child("深度调研队列（按顺序逐个分析，防 Seerfar 顶号）"),
                    )
                    // Pinned Top Item: Multi-Product Comparison Overview
                    .child(
                        h_flex()
                            .id("res-nav-overview")
                            .justify_between().items_center().px_3().py_2p5().rounded_xl().cursor_pointer()
                            .bg(if is_overview { pal.card_bg } else { pal.pill_bg })
                            .border_1().border_color(if is_overview { pal.accent_blue } else { gpui_kit::transparent_black() })
                            .when(!is_overview, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                            .on_click(cx.listener(|this, _, _, cx| this.select_overview(cx)))
                            .child(
                                h_flex().gap_2().items_center().text_size(px(13.)).font_semibold()
                                    .child(Icon::new(IconName::ChartColumn).size(px(15.)).text_color(pal.accent_blue))
                                    .child("全部已调研对比"),
                            )
                            .child(pal.badge(pal.accent_blue, latest_reports.len().to_string())),
                    )
                    .child(div().h(px(1.)).bg(pal.border_subtle))
                    .child(
                        div()
                            .id("res-task-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(v_flex().gap_1p5().pb_4().children(if tasks.is_empty() {
                                vec![div()
                                    .rounded_xl().p_4().mt_2().bg(pal.pill_bg)
                                    .text_size(px(12.5)).text_color(pal.text_muted)
                                    .child("暂无调研任务。在「选品候选池」点「深调」，或在极速筛卡时按 3。")
                                    .into_any_element()]
                            } else {
                                tasks.iter().enumerate().map(|(i, t)| {
                                    let is_sel = !is_overview && self.selected_product_key == t.product_key;
                                    let pk = t.product_key.clone();
                                    let tid_boost = t.task_id.clone();
                                    let tid_cancel = t.task_id.clone();
                                    let tid_retry = t.task_id.clone();
                                    let title = t.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&t.title_ru).to_string();
                                    let dot_col = match t.status.as_str() {
                                        "running" => pal.accent_blue,
                                        "completed" | "done" => pal.accent_emerald,
                                        "failed" => pal.accent_red,
                                        _ => pal.text_muted,
                                    };
                                    let status_line = match t.status.as_str() {
                                        "running" => format!("分析中 · {} ({}%)", step_label(t.step.as_deref()), t.progress_pct),
                                        "queued" => format!("排队等待 · 优先级 {}", t.priority),
                                        "completed" | "done" => format!("已完成 · {}", t.latest_verdict_label.as_deref().unwrap_or("查看报告")),
                                        "failed" => format!("未完成 · 已重试 {}/3", t.attempts),
                                        "canceled" | "cancelled" => "已取消".to_string(),
                                        other => other.to_string(),
                                    };

                                    v_flex()
                                        .id(SharedString::from(format!("res-task-{i}")))
                                        .p_3().rounded_xl().cursor_pointer()
                                        .bg(if is_sel { pal.card_bg } else { gpui_kit::transparent_black() })
                                        .border_1().border_color(if is_sel { pal.border_glass } else { gpui_kit::transparent_black() })
                                        .when(is_sel, |el| el.shadow(pal.pill_shadow()))
                                        .when(!is_sel, |el| el.hover({ let h = pal.pill_hover; move |s| s.bg(h) }))
                                        .gap_1()
                                        .on_click(cx.listener(move |this, _, _, cx| this.select_product(pk.clone(), cx)))
                                        .child(
                                            h_flex().gap_2().items_center().text_size(px(13.)).font_medium()
                                                .child({
                                                    let dot = div().w(px(8.)).h(px(8.)).rounded_full().bg(dot_col).flex_shrink_0();
                                                    if t.status == "running" {
                                                        dot.with_animation(
                                                            SharedString::from(format!("run-dot-{i}")),
                                                            Animation::new(Duration::from_millis(1200)).repeat().with_easing(pulsating_between(0.4, 1.0)),
                                                            |el, v| el.opacity(v),
                                                        ).into_any_element()
                                                    } else {
                                                        dot.into_any_element()
                                                    }
                                                })
                                                .child(div().flex_1().truncate().child(title)),
                                        )
                                        .child(div().pl_4().text_size(px(11.5)).text_color(pal.text_muted).child(status_line))
                                        .when(t.status == "running", |el| {
                                            let pct = (t.progress_pct as f32 / 100.0).clamp(0.08, 1.0);
                                            el.child(
                                                div().mt_1().ml_4().h(px(3.)).rounded_full().bg(pal.bar_track).overflow_hidden()
                                                    .child(div().h_full().w(relative(pct)).rounded_full().bg(pal.accent_blue)),
                                            )
                                        })
                                        .when(matches!(t.status.as_str(), "queued" | "running" | "failed" | "canceled" | "cancelled"), |el| {
                                            el.child(
                                                h_flex().gap_1p5().pl_4().pt_1().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                    .when(t.status == "queued", |el| {
                                                        el.child(op_pill(format!("boost-{i}"), Some(IconName::ArrowUpToLine), "置顶优先", pal.pill_active, pal.accent_blue, &pal, cx.listener(move |this, _, _, cx| {
                                                            this.run_task_op("boost", tid_boost.clone(), cx);
                                                        })))
                                                    })
                                                    .when(t.status == "queued" || t.status == "running", |el| {
                                                        el.child(op_pill(format!("cancel-{i}"), Some(IconName::CircleX), "取消", pal.pill_bg, pal.accent_red, &pal, cx.listener(move |this, _, _, cx| {
                                                            this.run_task_op("cancel", tid_cancel.clone(), cx);
                                                        })))
                                                    })
                                                    .when(matches!(t.status.as_str(), "failed" | "canceled" | "cancelled"), |el| {
                                                        el.child(op_pill(format!("retry-{i}"), Some(IconName::RotateCcw), "重新排队", pal.pill_active, pal.accent_blue, &pal, cx.listener(move |this, _, _, cx| {
                                                            this.run_task_op("retry", tid_retry.clone(), cx);
                                                        })))
                                                    }),
                                            )
                                        })
                                        .into_any_element()
                                }).collect()
                            })),
                    ),
            )
            // Right Decision Workbench Canvas
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("research-report-scroll")
                            .size_full()
                            .overflow_y_scrollbar()
                            .px_7()
                            .py_6()
                            .child(if is_overview {
                        render_research_overview(&latest_reports, &tasks, &all_products, &pal, cx).into_any_element()
                    } else if let Some(task) = selected_task {
                        let pk_rerun = task.product_key.clone();
                        let tid_retry = task.task_id.clone();
                        v_flex()
                            .w_full()
                            .max_w(px(960.))
                            .mx_auto()
                            .gap_5()
                            .pb_10()
                            .when_some(active_report.clone(), |el, rep| {
                                let brief = build_handoff_brief(&task, &rep);
                                let md = rep.markdown.clone();
                                let show_md = self.show_markdown;
                                el.child(
                                    h_flex()
                                        .justify_between()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(
                                            h_flex().gap_1p5().flex_wrap()
                                                .children(formal_reports.iter().map(|r| {
                                                    let is_cur = rep.report_id == r.report_id;
                                                    let rid = r.report_id.clone();
                                                    div().id(SharedString::from(format!("ver-{}", r.report_id))).px_2p5().py_1().rounded_full().text_size(px(11.5)).font_medium().cursor_pointer()
                                                        .bg(if is_cur { pal.accent_blue } else { pal.pill_bg })
                                                        .text_color(if is_cur { rgb(0xffffff).into() } else { pal.text_secondary })
                                                        .on_click(cx.listener(move |this, _, _, cx| { this.selected_report_id = Some(rid.clone()); cx.notify(); }))
                                                        .child(format!("第 {} 版 · {}", r.version, r.created_at.chars().take(10).collect::<String>()))
                                                }))
                                                .children(orphan_drafts.iter().map(|r| {
                                                    let rid = r.report_id.clone();
                                                    div().id(SharedString::from(format!("orp-{}", r.report_id))).px_2p5().py_1().rounded_full().text_size(px(11.5)).cursor_pointer()
                                                        .bg(pal.soft_tint(pal.accent_amber, 0.14)).text_color(pal.accent_amber)
                                                        .on_click(cx.listener(move |this, _, _, cx| { this.selected_report_id = Some(rid.clone()); cx.notify(); }))
                                                        .child("超时补交参考版（不影响正式报告）")
                                                })),
                                        )
                                        .child(
                                            h_flex().gap_1p5().flex_wrap()
                                                .child(op_pill("toggle-md".into(), Some(IconName::FileText), if show_md { "返回可视化报告" } else { "查看文字版全文" }, pal.pill_bg, pal.text_primary, &pal, cx.listener(|this, _, _, cx| {
                                                    this.show_markdown = !this.show_markdown; cx.notify();
                                                })))
                                                .child(op_pill("copy-brief".into(), Some(IconName::ClipboardList), "复制采购+美工交接单", pal.soft_tint(pal.accent_emerald, 0.14), pal.accent_emerald, &pal, cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(brief.clone()));
                                                    this.store.update(cx, |s, cx| { s.show_toast("已复制交接单", false, false); cx.notify(); });
                                                })))
                                                .child(op_pill("copy-md".into(), Some(IconName::Copy), "复制全文", pal.pill_bg, pal.text_secondary, &pal, cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(md.clone()));
                                                    this.store.update(cx, |s, cx| { s.show_toast("已复制全文", false, false); cx.notify(); });
                                                })))
                                                .child(op_pill("rerun-research".into(), Some(IconName::RefreshCw), "重新调研", pal.pill_bg, pal.text_secondary, &pal, cx.listener(move |this, _, _, cx| {
                                                    this.run_task_op("rerun", pk_rerun.clone(), cx);
                                                }))),
                                        ),
                                )
                            })
                            .child(if self.loading_reports {
                                div().text_size(px(13.)).text_color(pal.text_muted).child("正在载入深度调研报告...").into_any_element()
                            } else if let Some(rep) = active_report {
                                animate_card_in(
                                    render_report_content(&task, &rep, self.show_markdown, self.calculator.as_ref().map(|(_, e)| e), &pal, cx),
                                    SharedString::from(format!("rep-card-{}", rep.report_id)),
                                ).into_any_element()
                            } else {
                                let title = task.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&task.title_ru).to_string();
                                let desc = match task.status.as_str() {
                                    "running" => format!("正在自动分析中：{}（{}%）", step_label(task.step.as_deref()), task.progress_pct),
                                    "queued" => self.store.read(cx).assistants.as_ref().map(|a| {
                                        format!("{} {}检查一次队列。可在左侧点击「置顶优先」。", a.active.label(), a.research_frequency())
                                    }).unwrap_or_else(|| "任务正在排队，可在左侧点击「置顶优先」。".into()),
                                    _ => task.last_error.clone().unwrap_or_else(|| "尚未生成调研报告。".into()),
                                };
                                pal.card().max_w(px(700.)).mx_auto().p_8().items_center().gap_3()
                                    .child(div().text_size(px(17.)).font_semibold().child(title))
                                    .child(div().text_size(px(13.)).text_color(pal.text_secondary).child(desc))
                                    .when(task.status == "failed", |el| {
                                        el.child(
                                            div().id("res-retry-big").px_4().py_2().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                                                .text_size(px(13.)).font_medium().cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| this.run_task_op("retry", tid_retry.clone(), cx)))
                                                .child("重新排队分析"),
                                        )
                                    })
                                    .into_any_element()
                            })
                            .into_any_element()
                    } else {
                        v_flex().h_full().items_center().justify_center().max_w(px(420.)).mx_auto().gap_2()
                            .child(Icon::new(IconName::Microscope).size(px(34.)).text_color(pal.text_muted))
                            .child(div().text_size(px(16.)).font_semibold().child("深度调研决策工作台"))
                            .child(div().text_size(px(13.)).text_color(pal.text_secondary).child(
                                "点击左侧「全部已调研对比」或任意商品，查看标杆拆解、24 个月趋势曲线、店小秘货盘匹配与实时成本试算器。",
                            ))
                            .into_any_element()
                    }),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn op_pill(
    id: String,
    icon: Option<IconName>,
    label: &'static str,
    bg: Hsla,
    fg: Hsla,
    pal: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover_bg = pal.pill_hover;
    h_flex()
        .id(SharedString::from(id))
        .gap_1()
        .items_center()
        .px_2p5()
        .py_1()
        .rounded_xl()
        .bg(bg)
        .border_1()
        .border_color(pal.border_subtle)
        .text_xs()
        .font_medium()
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(on_click)
        .when_some(icon, |el, ic| el.child(Icon::new(ic).size(px(12.))))
        .child(label)
}
