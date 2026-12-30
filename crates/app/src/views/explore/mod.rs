pub mod actions;
mod calendar;
pub mod card_mode;
pub mod completed_summary;
mod filter;
pub mod funnel_modal;
mod list_controls;
mod list_mode;
pub mod pass_modal;
mod share;
mod toolbar;

use crate::components::product_drawer::{render_product_drawer, DrawerCallbacks};
use crate::components::product_image::GlobalImageRegistry;
use crate::state::navigation::NavTab;
use crate::state::store::{dispatch_decision, dispatch_undo, AppStore};
use crate::state::theme::Palette;
pub use crate::views::explore::actions::bind_explore_keys;
use crate::views::explore::actions::*;
use crate::views::explore::card_mode::render_card_mode;
use crate::views::explore::funnel_modal::render_funnel_modal;
use crate::views::explore::pass_modal::PASS_PRESETS;
use chrono::NaiveDate;
use filter::{selection_today, DateFilter, Selection};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ozon_sel_core::models::{DecisionInput, ExploreCardItem};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ViewMode {
    Card,
    #[default]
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
    tutorial_entry: FocusHandle,
    pub view_mode: ViewMode,
    date_filter: DateFilter,
    displayed_today: NaiveDate,
    calendar_month: Option<NaiveDate>,
    list_page: usize,
    list_scroll: ScrollHandle,
    list_options: bool,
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
        let mut active = store.read(cx).active_tab == NavTab::Explore;
        if active {
            window.focus(&focus_handle, cx);
        }
        subs.push(cx.observe_in(&store, window, move |this, store, window, cx| {
            let entering = store.read(cx).active_tab == NavTab::Explore;
            if entering && !active {
                window.focus(&this.focus_handle, cx);
            }
            active = entering;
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

        let state = store.read(cx);
        let displayed_today = selection_today(&state.archive, &state.settings.timezone);
        let mut view = Self {
            store,
            focus_handle,
            tutorial_entry: cx.focus_handle(),
            view_mode: ViewMode::default(),
            date_filter: DateFilter::All,
            displayed_today,
            calendar_month: None,
            list_page: 0,
            list_scroll: ScrollHandle::new(),
            list_options: false,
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

    fn select_date(&mut self, filter: DateFilter, window: &mut Window, cx: &mut Context<Self>) {
        self.date_filter = filter;
        self.reset_position();
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn reset_position(&mut self) {
        self.calendar_month = None;
        self.card_idx = 0;
        self.img_idx = 0;
        self.set_list_page(0);
        self.drawer_item = None;
        self.funnel_open = false;
        self.pass_open = false;
        self.show_other_input = false;
    }

    pub(crate) fn open_from_tutorial(&mut self, funnel: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.select_date(DateFilter::All, window, cx);
        self.funnel_open = funnel;
        if !funnel {
            self.view_mode = ViewMode::Card;
            self.show_all_in_card_mode = self.selection(cx).pending.is_empty();
        }
    }

    fn sync_focus_product(&mut self, cx: &mut Context<Self>) {
        if self.store.read(cx).active_tab != NavTab::Explore {
            self.calendar_month = None;
        }
        let Some(pk) = self.store.read(cx).focus_explore_key.clone() else {
            return;
        };
        if self.date_filter != DateFilter::All && !self.selection(cx).all.iter().any(|c| c.product_key == pk)
        {
            self.date_filter = DateFilter::All;
        }
        self.reset_position();
        let selection = self.selection(cx);
        let pending = selection.pending.iter().position(|x| x.product_key == pk);
        let found = pending.or_else(|| selection.all.iter().position(|x| x.product_key == pk));
        if let Some(idx) = found {
            self.show_all_in_card_mode = pending.is_none();
            self.view_mode = ViewMode::Card;
            self.card_idx = idx;
            self.img_idx = 0;
        }
        self.store.update(cx, |s, _| s.focus_explore_key = None);
    }

    fn selection<'a>(&self, cx: &'a App) -> Selection<'a> {
        let state = self.store.read(cx);
        // A shortcut spanning midnight must operate on the card still on screen.
        Selection::new(
            state.queue.as_deref(),
            &state.archive,
            self.date_filter,
            self.displayed_today,
        )
    }

    fn can_triage(&self) -> bool {
        self.view_mode == ViewMode::Card
            && self.calendar_month.is_none()
            && !self.funnel_open
            && self.drawer_item.is_none()
    }

    fn navigate(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.store.read(cx);
        if state.active_tab != NavTab::Explore
            || state.drive.confirmation.is_some()
            || self.calendar_month.is_some()
            || self.funnel_open
            || self.drawer_item.is_some()
            || self.pass_open
        {
            return;
        }
        match self.view_mode {
            ViewMode::List => self.turn_list_page(delta, window, cx),
            ViewMode::Card if delta < 0 => self.prev_card(cx),
            ViewMode::Card => self.next_card(cx),
        }
    }

    fn current_item(&self, cx: &App) -> Option<ExploreCardItem> {
        let selection = self.selection(cx);
        let deck = selection.deck(self.show_all_in_card_mode);
        deck.get(self.card_idx.min(deck.len().saturating_sub(1)))
            .map(|item| (*item).clone())
    }

    pub fn prev_card(&mut self, cx: &mut Context<Self>) {
        if self.can_triage() && self.card_idx > 0 {
            self.card_idx -= 1;
            self.img_idx = 0;
            self.close_pass_popover(cx);
        }
    }

    pub fn next_card(&mut self, cx: &mut Context<Self>) {
        if self.can_triage() && self.card_idx + 1 < self.selection(cx).deck(self.show_all_in_card_mode).len()
        {
            self.card_idx += 1;
            self.img_idx = 0;
            self.close_pass_popover(cx);
        }
    }

    pub fn toggle_pass_popover(&mut self, cx: &mut Context<Self>) {
        if !self.can_triage() || self.current_item(cx)
            .is_none_or(|item| item.current_decision.as_deref() == Some("pass"))
        {
            return;
        }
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
        if !self.show_other_input {
            self.other_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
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
        if !self.can_triage() {
            return;
        }
        let Some(item) = self.current_item(cx) else {
            return;
        };
        if item.current_decision.as_deref() == Some("pass") {
            self.close_pass_popover(cx);
            return;
        }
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
        self.decide_current(
            "pass",
            Some(code.to_string()),
            None,
            &format!("已淘汰（{label}）"),
            cx,
        );
    }

    pub fn submit_pass_other(&mut self, cx: &mut Context<Self>) {
        let note = self.other_input.read(cx).value().trim().to_string();
        if note.is_empty() {
            return;
        }
        let short: String = note.chars().take(8).collect();
        self.decide_current(
            "pass",
            Some("other".to_string()),
            Some(note),
            &format!("已淘汰（{short}），恢复前不再推荐"),
            cx,
        );
    }

    fn handle_digit_shortcut(&mut self, num: usize, cx: &mut Context<Self>) {
        if !self.can_triage() {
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
}

impl Render for ExploreQueueView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let state = self.store.read(cx);
        let queue = state.queue.clone();
        let archive = state.archive.clone();
        let today = selection_today(&archive, &state.settings.timezone);
        if self.displayed_today != today {
            self.displayed_today = today;
            if matches!(
                self.date_filter,
                DateFilter::Today | DateFilter::Yesterday | DateFilter::Week
            ) {
                self.reset_position();
            }
        }
        let selection = Selection::new(queue.as_deref(), &archive, self.date_filter, today);
        if selection.all.is_empty() {
            self.set_list_page(0);
        }
        let deck = selection.deck(self.show_all_in_card_mode);
        self.card_idx = self.card_idx.min(deck.len().saturating_sub(1));
        let single_day = selection
            .batch
            .as_ref()
            .filter(|b| {
                selection
                    .all
                    .iter()
                    .all(|p| p.run_date.is_none_or(|date| date == b.day))
            })
            .map(|b| b.day.to_string());
        let has_insight = queue.as_ref().is_some_and(|q| q.insight.is_some());
        let drawer_el = self.drawer_item.clone().map(|item| {
            let v_entity = cx.entity().clone();
            let v_close = v_entity.clone();
            let store_jump = self.store.clone();
            render_product_drawer(
                &item,
                &pal,
                DrawerCallbacks {
                    on_close: Rc::new(move |_, cx| {
                        v_close.update(cx, |this, cx| {
                            this.drawer_item = None;
                            cx.notify();
                        });
                    }),
                    on_quick_action: Some(Rc::new(move |pk, act, _, cx| {
                        let lbl = match act {
                            "research" => "已加入深度调研队列",
                            "candidate" => "已加入候选池",
                            _ => "已加入观察池",
                        };
                        v_entity.update(cx, |this, cx| {
                            this.decide_for_key(pk, act, None, None, lbl, cx);
                            this.drawer_item = None;
                            cx.notify();
                        });
                    })),
                    on_jump_report: Some(Rc::new(move |pk, _, cx| {
                        store_jump.update(cx, |s, cx| {
                            s.jump_to_research(Some(pk));
                            cx.notify();
                        });
                    })),
                },
                cx,
            )
        });

        let funnel_el = if self.funnel_open {
            selection
                .batch
                .as_ref()
                .map(|batch| render_funnel_modal(batch, &pal, cx))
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
            .on_action(cx.listener(|this, _: &ActionWatch, _, cx| {
                this.decide_current("watch", None, None, "已加入观察池", cx)
            }))
            .on_action(cx.listener(|this, _: &ActionResearch, _, cx| {
                this.decide_current("research", None, None, "已加入深度调研队列", cx)
            }))
            .on_action(cx.listener(|this, _: &ActionCandidate, _, cx| {
                this.decide_current("candidate", None, None, "已加入候选池", cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleDetailDrawer, _, cx| {
                if this.view_mode != ViewMode::Card || this.calendar_month.is_some() || this.funnel_open {
                    return;
                }
                this.drawer_item = if this.drawer_item.is_some() {
                    None
                } else {
                    this.current_item(cx)
                };
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NavigatePrevious, window, cx| {
                if this.focus_handle.is_focused(window) {
                    this.navigate(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NavigateNext, window, cx| {
                if this.focus_handle.is_focused(window) {
                    this.navigate(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &UndoDecision, _, cx| dispatch_undo(this.store.clone(), cx)))
            .on_action(cx.listener(|this, _: &DismissOverlays, window, cx| {
                this.drawer_item = None;
                this.funnel_open = false;
                this.calendar_month = None;
                this.close_pass_popover(cx);
                window.focus(&this.focus_handle, cx);
            }))
            .on_action(cx.listener(|this, _: &PickPass1, _, cx| this.handle_digit_shortcut(1, cx)))
            .on_action(cx.listener(|this, _: &PickPass2, _, cx| this.handle_digit_shortcut(2, cx)))
            .on_action(cx.listener(|this, _: &PickPass3, _, cx| this.handle_digit_shortcut(3, cx)))
            .on_action(cx.listener(|this, _: &PickPass4, _, cx| this.handle_digit_shortcut(4, cx)))
            .on_action(cx.listener(|this, _: &PickPass5, _, cx| this.handle_digit_shortcut(5, cx)))
            .on_action(cx.listener(|this, _: &PickPass6, _, cx| this.handle_digit_shortcut(6, cx)))
            .on_action(cx.listener(|this, _: &PickPass7, _, cx| this.handle_digit_shortcut(7, cx)))
            .child(self.toolbar(&selection, deck.len(), has_insight, &pal, cx))
            .child(self.date_bar(today, selection.pending.len(), &pal, cx))
            .child(
                if selection.all.is_empty() && self.date_filter != DateFilter::All {
                    self.empty_date(today, &pal, cx)
                } else if selection.all.is_empty() && (self.view_mode == ViewMode::List || deck.is_empty()) {
                    crate::onboarding::empty(&self.store, &self.tutorial_entry, &pal, cx)
                } else {
                    match self.view_mode {
                        ViewMode::Card => render_card_mode(
                            deck,
                            &selection.all,
                            single_day.as_deref(),
                            self.card_idx,
                            self.img_idx,
                            self.pass_open,
                            self.show_other_input,
                            &self.other_input,
                            &pal,
                            cx,
                        ),
                        ViewMode::List => self.render_list_mode(&selection.all, window, &pal, cx),
                    }
                },
            )
            .children(funnel_el)
            .children(drawer_el)
    }
}
