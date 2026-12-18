pub mod actions;
pub mod card_mode;
pub mod completed_summary;
pub mod funnel_modal;
pub mod list_mode;
pub mod pass_modal;

use crate::components::product_drawer::{decision_label, render_product_drawer, tier_label, DrawerCallbacks};
use crate::components::product_image::GlobalImageRegistry;
use crate::runtime::background::GlobalRuntime;
use crate::runtime::platform::open_local_path;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::navigation::NavTab;
use crate::state::store::{dispatch_decision, dispatch_undo, AppStore};
use crate::state::theme::{format_cny, Palette};
pub use crate::views::explore::actions::bind_explore_keys;
use crate::views::explore::actions::*;
use crate::views::explore::card_mode::render_card_mode;
use crate::views::explore::funnel_modal::render_funnel_modal;
use crate::views::explore::list_mode::render_list_mode;
use crate::views::explore::pass_modal::PASS_PRESETS;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::models::{DecisionInput, ExploreCardItem};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Card,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ListSort {
    #[default]
    Rank,
    Score,
    Ceiling,
    Sales,
    Price,
}

pub struct ExploreQueueView {
    pub store: Entity<AppStore>,
    pub focus_handle: FocusHandle,
    pub view_mode: ViewMode,
    pub show_all_in_card_mode: bool,
    pub card_idx: usize,
    pub img_idx: usize,
    pub drawer_item: Option<ExploreCardItem>,
    pub pass_open: bool,
    pub funnel_open: bool,
    pub show_other_input: bool,
    pub other_input: Entity<InputState>,
    pub tier_filter: String,
    pub list_sort: ListSort,
    pub exporting: bool,
    _subs: Vec<Subscription>,
}

impl ExploreQueueView {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let other_input = cx.new(|cx| InputState::new(window, cx).placeholder("请填写具体原因..."));
        let img_reg = cx.global::<GlobalImageRegistry>().0.clone();
        let mut subs = Vec::new();
        subs.push(cx.observe(&store, |this, _, cx| {
            this.sync_focus_product(cx);
            cx.notify();
        }));
        subs.push(cx.observe(&img_reg, |_, _, cx| cx.notify()));
        subs.push(cx.subscribe(&other_input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit_pass_other(cx);
            } else if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));

        let mut view = Self {
            store,
            focus_handle,
            view_mode: ViewMode::Card,
            show_all_in_card_mode: false,
            card_idx: 0,
            img_idx: 0,
            drawer_item: None,
            pass_open: false,
            funnel_open: false,
            show_other_input: false,
            other_input,
            tier_filter: "all".to_string(),
            list_sort: ListSort::Rank,
            exporting: false,
            _subs: subs,
        };
        view.sync_focus_product(cx);
        view
    }

    fn sync_focus_product(&mut self, cx: &mut Context<Self>) {
        let Some(pk) = self.store.read(cx).focus_explore_key.clone() else {
            return;
        };
        let (undecided, all) = self.decks(cx);
        if let Some(idx) = undecided.iter().position(|x| x.product_key == pk) {
            self.show_all_in_card_mode = false;
            self.view_mode = ViewMode::Card;
            self.card_idx = idx;
            self.img_idx = 0;
        } else if let Some(idx) = all.iter().position(|x| x.product_key == pk) {
            self.show_all_in_card_mode = true;
            self.view_mode = ViewMode::Card;
            self.card_idx = idx;
            self.img_idx = 0;
        }
        self.store.update(cx, |s, _| s.focus_explore_key = None);
    }

    fn decks(&self, cx: &App) -> (Vec<ExploreCardItem>, Vec<ExploreCardItem>) {
        let state = self.store.read(cx);
        let undecided = state.queue.as_ref().map(|q| q.items.clone()).unwrap_or_default();
        let all = state.all_today_products().to_vec();
        (undecided, all)
    }

    fn active_deck(&self, cx: &App) -> Vec<ExploreCardItem> {
        let (undecided, all) = self.decks(cx);
        if self.show_all_in_card_mode { all } else { undecided }
    }

    fn current_item(&self, cx: &App) -> Option<ExploreCardItem> {
        let deck = self.active_deck(cx);
        deck.get(self.card_idx.min(deck.len().saturating_sub(1))).cloned()
    }

    pub fn prev_card(&mut self, cx: &mut Context<Self>) {
        if self.card_idx > 0 {
            self.card_idx -= 1;
            self.img_idx = 0;
            self.close_pass_popover(cx);
        }
    }

    pub fn next_card(&mut self, cx: &mut Context<Self>) {
        if self.card_idx + 1 < self.active_deck(cx).len() {
            self.card_idx += 1;
            self.img_idx = 0;
            self.close_pass_popover(cx);
        }
    }

    pub fn toggle_pass_popover(&mut self, cx: &mut Context<Self>) {
        self.pass_open = !self.pass_open;
        if !self.pass_open {
            self.show_other_input = false;
        }
        cx.notify();
    }

    pub fn close_pass_popover(&mut self, cx: &mut Context<Self>) {
        self.pass_open = false;
        self.show_other_input = false;
        cx.notify();
    }

    pub fn open_other_reason_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_other_input = true;
        let fh = self.other_input.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        cx.notify();
    }

    pub fn decide_current(
        &mut self,
        action: &str,
        reason_code: Option<String>,
        reason_note: Option<String>,
        toast_prefix: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.current_item(cx) else {
            return;
        };
        let short_name: String = item
            .title_zh
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&item.title_ru)
            .chars()
            .take(14)
            .collect();
        self.pass_open = false;
        self.show_other_input = false;
        self.decide_for_key(
            item.product_key,
            action,
            reason_code,
            reason_note,
            &format!("{toast_prefix}：{short_name}"),
            cx,
        );
    }

    pub fn decide_for_key(
        &mut self,
        product_key: String,
        action: &str,
        reason_code: Option<String>,
        reason_note: Option<String>,
        toast_msg: &str,
        cx: &mut Context<Self>,
    ) {
        dispatch_decision(
            self.store.clone(),
            DecisionInput {
                product_key,
                action: action.to_string(),
                reason_code,
                reason_note,
            },
            toast_msg.to_string(),
            cx,
        );
        cx.notify();
    }

    pub fn submit_pass_preset(&mut self, code: &str, label: &str, cx: &mut Context<Self>) {
        self.decide_current("pass", Some(code.to_string()), None, &format!("已淘汰（{label}）"), cx);
    }

    pub fn submit_pass_other(&mut self, cx: &mut Context<Self>) {
        let note = self.other_input.read(cx).value().trim().to_string();
        if note.is_empty() {
            return;
        }
        let short: String = note.chars().take(8).collect();
        self.decide_current("pass", Some("other".to_string()), Some(note), &format!("已标记不感兴趣（{short}）"), cx);
    }

    pub fn copy_candidate_list(&mut self, cx: &mut Context<Self>) {
        let (_, all) = self.decks(cx);
        let run_date = self.store.read(cx).queue.as_ref().and_then(|q| q.run_date.clone()).unwrap_or_else(|| "最新".into());
        let lines: Vec<String> = all
            .iter()
            .filter(|x| matches!(x.current_decision.as_deref(), Some("candidate" | "research" | "watch")))
            .map(|p| {
                let tag = p.current_decision.as_deref().map(decision_label).unwrap_or("关注");
                let title = p.title_zh.as_deref().filter(|s| !s.is_empty()).unwrap_or(&p.title_ru);
                let price = p.price_rub.map(|r| format!("{}₽", r.round() as i64)).unwrap_or_else(|| "—".into());
                let sales = p.sales_30d.map(|s| s.to_string()).unwrap_or_else(|| "—".into());
                format!(
                    "[{tag}] {title}｜{} {:.1}分｜售价 {price}｜30天月销 {sales}｜采购上限 {}｜{}",
                    tier_label(&p.tier), p.total_score, format_cny(p.purchase_ceiling_cny), p.ozon_url.as_deref().unwrap_or("")
                )
            })
            .collect();
        let text = if lines.is_empty() {
            "当前尚未勾选候选或观察商品。".to_string()
        } else {
            format!("Ozon 选品清单（{run_date}）：\n{}", lines.join("\n"))
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let count = lines.len();
        self.store.update(cx, |s, cx| {
            s.show_toast(format!("已复制 {count} 个商品清单，可直接粘贴到微信/飞书发给采购"), false, false);
            cx.notify();
        });
    }

    fn handle_digit_shortcut(&mut self, num: usize, cx: &mut Context<Self>) {
        if self.view_mode != ViewMode::Card {
            return;
        }
        if self.pass_open && !self.show_other_input {
            if let Some((code, label)) = PASS_PRESETS.get(num - 1) {
                self.submit_pass_preset(code, label, cx);
            }
            return;
        }
        match num {
            1 => self.toggle_pass_popover(cx),
            2 => self.decide_current("watch", None, None, "已加入观察池", cx),
            3 => self.decide_current("research", None, None, "已加入深度调研队列", cx),
            4 => self.decide_current("candidate", None, None, "已加入候选池", cx),
            _ => {}
        }
    }

    pub fn export_today_html(&mut self, run_date: String, cx: &mut Context<Self>) {
        if self.exporting {
            return;
        }
        self.exporting = true;
        cx.notify();
        let Some(rt) = GlobalRuntime::active(cx) else { return; };
        let tokio = cx.global::<TokioBridge>().clone();
        let store = self.store.clone();
        let rx = tokio.spawn_for_ui(async move {
            let output_dir = directories::UserDirs::new()
                .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| rt.data_dir.join("exports"));
            rt.service.export_run_html_report(&run_date, &output_dir).await
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.await {
                let _ = this.update(cx, |v, cx| {
                    v.exporting = false;
                    match res {
                        Ok(r) => {
                            let _ = open_local_path(&r.file_path);
                            store.update(cx, |s, cx| {
                                s.show_toast(format!("已导出网页版日报「{}」到下载目录", r.file_name), false, false);
                                cx.notify();
                            });
                        }
                        Err(e) => store.update(cx, |s, cx| {
                            s.show_toast(format!("导出失败：{e}"), true, false);
                            cx.notify();
                        }),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for ExploreQueueView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let queue_opt = self.store.read(cx).queue.clone();
        let (undecided, all_items) = self.decks(cx);
        let deck = if self.show_all_in_card_mode { &all_items } else { &undecided };
        let safe_idx = if deck.is_empty() { 0 } else { self.card_idx.min(deck.len() - 1) };
        let run_date = queue_opt.as_ref().and_then(|q| q.run_date.clone());
        let has_insight = queue_opt.as_ref().and_then(|q| q.insight.as_ref()).is_some();
        let has_funnel = queue_opt.as_ref().and_then(|q| q.funnel.as_ref()).is_some();

        let decided_count = all_items.iter().filter(|x| x.current_decision.is_some()).count();
        let prog_pct = if all_items.is_empty() { 0.0_f32 } else { decided_count as f32 / all_items.len() as f32 };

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
                        let lbl = match act { "research" => "已加入深度调研队列", "candidate" => "已加入候选池", _ => "已加入观察池" };
                        v_entity.update(cx, |this, cx| {
                            this.decide_for_key(pk, act, None, None, lbl, cx);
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

        let funnel_el = if self.funnel_open {
            queue_opt.as_ref().map(|q| render_funnel_modal(q, &pal, cx))
        } else {
            None
        };

        v_flex()
            .id("explore-root")
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .px_7()
            .py_4()
            .key_context("ExploreTriage")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &TogglePass, _, cx| this.toggle_pass_popover(cx)))
            .on_action(cx.listener(|this, _: &ActionWatch, _, cx| this.decide_current("watch", None, None, "已加入观察池", cx)))
            .on_action(cx.listener(|this, _: &ActionResearch, _, cx| this.decide_current("research", None, None, "已加入深度调研队列", cx)))
            .on_action(cx.listener(|this, _: &ActionCandidate, _, cx| this.decide_current("candidate", None, None, "已加入候选池", cx)))
            .on_action(cx.listener(|this, _: &ToggleDetailDrawer, _, cx| {
                this.drawer_item = if this.drawer_item.is_some() { None } else { this.current_item(cx) };
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PrevCard, _, cx| this.prev_card(cx)))
            .on_action(cx.listener(|this, _: &NextCard, _, cx| this.next_card(cx)))
            .on_action(cx.listener(|this, _: &UndoDecision, _, cx| dispatch_undo(this.store.clone(), cx)))
            .on_action(cx.listener(|this, _: &DismissOverlays, _, cx| {
                this.drawer_item = None;
                this.funnel_open = false;
                this.close_pass_popover(cx);
            }))
            .on_action(cx.listener(|this, _: &PickPass1, _, cx| this.handle_digit_shortcut(1, cx)))
            .on_action(cx.listener(|this, _: &PickPass2, _, cx| this.handle_digit_shortcut(2, cx)))
            .on_action(cx.listener(|this, _: &PickPass3, _, cx| this.handle_digit_shortcut(3, cx)))
            .on_action(cx.listener(|this, _: &PickPass4, _, cx| this.handle_digit_shortcut(4, cx)))
            .on_action(cx.listener(|this, _: &PickPass5, _, cx| this.handle_digit_shortcut(5, cx)))
            .on_action(cx.listener(|this, _: &PickPass6, _, cx| this.handle_digit_shortcut(6, cx)))
            .on_action(cx.listener(|this, _: &PickPass7, _, cx| this.handle_digit_shortcut(7, cx)))
            // Exact Original Top Bar
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .mb_3()
                    .flex_shrink_0()
                    .flex_wrap()
                    .child(
                        h_flex()
                            .gap_3()
                            .items_center()
                            .flex_wrap()
                            .child(
                                h_flex()
                                    .p_0p5().rounded(px(10.)).bg(pal.pill_bg).gap_0p5()
                                    .child(
                                        h_flex().id("mode-card").gap_1p5().items_center().px_3().py_1p5().rounded(px(8.)).text_xs().font_medium().cursor_pointer()
                                            .bg(if self.view_mode == ViewMode::Card { pal.pill_active } else { gpui_kit::transparent_black() })
                                            .text_color(if self.view_mode == ViewMode::Card { pal.text_primary } else { pal.text_secondary })
                                            .when(self.view_mode == ViewMode::Card, |el| el.shadow(pal.pill_shadow()))
                                            .on_click(cx.listener(|this, _, _, cx| { this.view_mode = ViewMode::Card; cx.notify(); }))
                                            .child(Icon::new(IconName::LayoutGrid).size(px(13.)))
                                            .child("极速筛卡"),
                                    )
                                    .child(
                                        h_flex().id("mode-list").gap_1p5().items_center().px_3().py_1p5().rounded(px(8.)).text_xs().font_medium().cursor_pointer()
                                            .bg(if self.view_mode == ViewMode::List { pal.pill_active } else { gpui_kit::transparent_black() })
                                            .text_color(if self.view_mode == ViewMode::List { pal.text_primary } else { pal.text_secondary })
                                            .when(self.view_mode == ViewMode::List, |el| el.shadow(pal.pill_shadow()))
                                            .on_click(cx.listener(|this, _, _, cx| { this.view_mode = ViewMode::List; cx.notify(); }))
                                            .child(Icon::new(IconName::List).size(px(13.)))
                                            .child(format!("全览清单 ({})", all_items.len())),
                                    ),
                            )
                            .when(self.view_mode == ViewMode::Card && !all_items.is_empty(), |el| {
                                el.child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .child(div().text_xs().font_medium().text_color(pal.text_secondary).child(
                                            if !deck.is_empty() {
                                                format!("第 {} / {} 张", safe_idx + 1, deck.len())
                                            } else {
                                                format!("已处理 {decided_count} / {}", all_items.len())
                                            },
                                        ))
                                        .child(
                                            div().w(px(96.)).h(px(6.)).rounded_full().bg(pal.bar_track).overflow_hidden().child(
                                                div().h_full().rounded_full().bg(pal.accent_blue).with_spring(
                                                    "explore-prog-spring",
                                                    SpringAnimation::new(SpringConfig::new(280.0, 32.0, 1.0)).to(prog_pct),
                                                    |el, p| el.w(relative(p.clamp(0.0, 1.0))),
                                                ),
                                            ),
                                        )
                                        .child(
                                            div().id("toggle-show-all-cards").px_2p5().py_1().rounded_full().bg(pal.pill_bg)
                                                .text_size(px(11.5)).text_color(pal.text_secondary).cursor_pointer()
                                                .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.show_all_in_card_mode = !this.show_all_in_card_mode;
                                                    this.card_idx = 0;
                                                    this.img_idx = 0;
                                                    cx.notify();
                                                }))
                                                .child(if self.show_all_in_card_mode {
                                                    format!("全部 {} 品", all_items.len())
                                                } else {
                                                    format!("仅未处理 ({})", undecided.len())
                                                }),
                                        ),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .when(has_insight, |el| {
                                el.child(
                                    h_flex().id("explore-go-market").gap_1p5().items_center().px_3().py_1p5().rounded_full()
                                        .bg(pal.soft_tint(pal.accent_blue, 0.12)).border_1().border_color(pal.soft_tint(pal.accent_blue, 0.25))
                                        .text_xs().text_color(pal.accent_blue).cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.store.update(cx, |s, cx| { s.set_tab(NavTab::Market); cx.notify(); });
                                        }))
                                        .child(Icon::new(IconName::TrendingUp).size(px(13.)))
                                        .child("市场大盘"),
                                )
                            })
                            .when(has_funnel, |el| {
                                el.child(
                                    h_flex().id("explore-open-funnel").gap_1p5().items_center().px_3().py_1p5().rounded_full()
                                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                        .text_xs().text_color(pal.text_secondary).cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(cx.listener(|this, _, _, cx| { this.funnel_open = true; cx.notify(); }))
                                        .child(Icon::new(IconName::Funnel).size(px(13.)))
                                        .child("筛选过程"),
                                )
                            })
                            .when_some(run_date.clone(), |el, d| {
                                let exporting = self.exporting;
                                el.child(
                                    h_flex().id("explore-export-html").gap_1p5().items_center().px_3().py_1p5().rounded_full()
                                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                        .text_xs().text_color(pal.text_secondary).cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(cx.listener(move |this, _, _, cx| this.export_today_html(d.clone(), cx)))
                                        .child(Icon::new(IconName::Download).size(px(13.)))
                                        .child(if exporting { "导出中..." } else { "导出网页版" }),
                                )
                            }),
                    ),
            )
            // Main Workspace
            .child(if all_items.is_empty() {
                v_flex()
                    .flex_1().items_center().justify_center().gap_2().max_w(px(440.)).mx_auto()
                    .child(Icon::new(IconName::Sparkles).size(px(34.)).text_color(pal.accent_blue))
                    .child(div().text_size(px(18.)).font_semibold().child("等待今日选品推荐"))
                    .child(div().text_size(px(13.)).text_color(pal.text_secondary).child(
                        self.store.read(cx).assistants.as_ref().map(|a| {
                            format!("每日选品时间为 {}。{} 提交的推荐将在这里显示。", a.daily_time(), a.active.label())
                        }).unwrap_or_else(|| "自动选品任务提交的推荐将在这里显示。".into()),
                    ))
            } else {
                match self.view_mode {
                    ViewMode::Card => render_card_mode(
                        deck,
                        &all_items,
                        run_date.as_deref(),
                        safe_idx,
                        self.img_idx,
                        self.pass_open,
                        self.show_other_input,
                        &self.other_input,
                        &pal,
                        cx,
                    ),
                    ViewMode::List => render_list_mode(&all_items, &self.tier_filter, self.list_sort, &pal, cx),
                }
            })
            .children(funnel_el)
            .children(drawer_el)
    }
}
