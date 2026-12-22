use crate::components::banners::render_top_banners;
use crate::components::product_image::GlobalImageRegistry;
use crate::components::sidebar::Sidebar;
use crate::components::toast::render_toast_overlay;
use crate::onboarding::{guidance, Request, Target, Tutorial};
use crate::state::navigation::NavTab;
use crate::state::store::{refresh_store, AppStore};
use crate::state::theme::{animate_card_in, Palette};
use crate::views::explore::ExploreQueueView;
use crate::views::history::HistoryReportsView;
use crate::views::market::MarketDashboardView;
use crate::views::pools::SelectionPoolsView;
use crate::views::research::DeepResearchView;
use crate::views::settings::SettingsView;
use gpui_kit::component::theme::{ActiveTheme as _, Theme};
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub struct AppShell {
    store: Entity<AppStore>,
    sidebar: Entity<Sidebar>,
    market_view: Entity<MarketDashboardView>,
    explore_view: Entity<ExploreQueueView>,
    research_view: Entity<DeepResearchView>,
    history_view: Entity<HistoryReportsView>,
    pools_view: Entity<SelectionPoolsView>,
    settings_view: Entity<SettingsView>,
    tutorial: Option<Tutorial>,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sidebar = cx.new(|cx| Sidebar::new(store.clone(), cx));
        let market_view = cx.new(|cx| MarketDashboardView::new(store.clone(), cx));
        let explore_view = cx.new(|cx| ExploreQueueView::new(store.clone(), window, cx));
        let research_view = cx.new(|cx| DeepResearchView::new(store.clone(), cx));
        let history_view = cx.new(|cx| HistoryReportsView::new(store.clone(), window, cx));
        let pools_view = cx.new(|cx| SelectionPoolsView::new(store.clone(), window, cx));
        let settings_view = cx.new(|cx| SettingsView::new(store.clone(), window, cx));
        let img_reg = cx.global::<GlobalImageRegistry>().0.clone();

        let mut subscriptions = Vec::new();
        // Both native close and the custom title bar can release a window.
        subscriptions.push(cx.on_release(|this, cx| {
            this.store.update(cx, |s, _| s.invite_pending = false);
        }));
        subscriptions.push(cx.observe_in(&store, window, |this, store, window, cx| {
            if store.read(cx).drive.confirmation.is_some() && this.tutorial.is_some() {
                this.exit_tutorial(window, cx);
            }
            cx.notify();
        }));
        subscriptions.push(cx.subscribe_in(
            &store,
            window,
            |this, _, event: &Request, window, cx| {
                this.handle_request(*event, window, cx);
            },
        ));
        subscriptions.push(cx.observe(&img_reg, |_, _, cx| cx.notify()));
        subscriptions.push(window.observe_window_appearance(|window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
        }));

        refresh_store(store.clone(), cx);

        Self {
            store,
            sidebar,
            market_view,
            explore_view,
            research_view,
            history_view,
            pools_view,
            settings_view,
            tutorial: None,
            _subscriptions: subscriptions,
        }
    }

    fn exit_tutorial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tour) = self.tutorial.take() {
            let store = self.store.read(cx);
            if store.active_tab == NavTab::Explore && !store.all_today_products().is_empty() {
                let focus = self.explore_view.read(cx).focus_handle.clone();
                window.focus(&focus, cx);
            } else {
                tour.restore_focus(window, cx);
            }
        }
    }

    fn handle_request(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        match request {
            Request::Start | Request::Skip => {
                if self.store.read(cx).drive.confirmation.is_some() {
                    return;
                }
                self.store.update(cx, |s, cx| {
                    s.invite_pending = false;
                    cx.notify();
                });
                if matches!(request, Request::Start) {
                    self.tutorial = Some(Tutorial::new(window, cx));
                }
            }
            Request::Show(step) => {
                if let Some(tour) = self.tutorial.as_mut() {
                    tour.show(step, window, cx);
                }
            }
            Request::Exit => self.exit_tutorial(window, cx),
            Request::Navigate(target) => {
                // A changed workspace must not turn a click into a different action.
                if guidance(self.store.read(cx)).target != Some(target) {
                    return;
                }
                self.exit_tutorial(window, cx);
                self.store.update(cx, |s, cx| {
                    s.invite_pending = false;
                    cx.notify();
                });
                self.navigate(target, window, cx);
            }
        }
        cx.notify();
    }

    fn navigate(&self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Import | Target::Seerfar | Target::Configure | Target::Status => {
                window.blur(cx);
                self.settings_view.update(cx, |view, cx| {
                    if matches!(target, Target::Import | Target::Seerfar) {
                        view.open_credentials(target == Target::Seerfar, window, cx);
                    } else {
                        view.open_wizard(target == Target::Status, window, cx);
                    }
                });
            }
            Target::RetryQueue => refresh_store(self.store.clone(), cx),
            Target::RetryAssistant => self
                .settings_view
                .update(cx, |view, cx| view.refresh_wizard_status(cx)),
            Target::Today | Target::Funnel => {
                self.store.update(cx, |s, cx| {
                    s.set_tab(NavTab::Explore);
                    cx.notify();
                });
                self.explore_view.update(cx, |view, cx| {
                    view.funnel_open = target == Target::Funnel;
                    window.focus(&view.focus_handle, cx);
                    cx.notify();
                });
            }
            Target::Report => {
                let date = self
                    .store
                    .read(cx)
                    .queue
                    .as_ref()
                    .and_then(|q| q.run_date.clone());
                if let Some(date) = date {
                    window.blur(cx);
                    self.store.update(cx, |s, cx| {
                        s.set_tab(NavTab::History);
                        cx.notify();
                    });
                    self.history_view
                        .update(cx, |v, cx| v.open_report(date, cx));
                }
            }
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let active_tab = self.store.read(cx).active_tab;

        let main_content: AnyElement = match active_tab {
            NavTab::Market => self.market_view.clone().into_any_element(),
            NavTab::Explore => self.explore_view.clone().into_any_element(),
            NavTab::Research => self.research_view.clone().into_any_element(),
            NavTab::History => self.history_view.clone().into_any_element(),
            NavTab::Pools => self.pools_view.clone().into_any_element(),
            NavTab::Settings => self.settings_view.clone().into_any_element(),
        };

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(pal.shell_bg)
            .text_color(pal.text_primary)
            // Soft ambient dual-tone backdrop glow for authentic frosted-glass depth
            .child(pal.ambient_backdrop())
            // Minimal transparent overlay titlebar (drag + native window controls only, matching original)
            .child(
                TitleBar::new()
                    .bg(gpui_kit::transparent_black())
                    .border_b_0(),
            )
            .children(render_top_banners(
                &self.store,
                &pal,
                self.tutorial.is_some(),
                cx,
            ))
            .child(if let Some(tour) = &self.tutorial {
                tour.render(&self.store, self.sidebar.read(cx).collapsed, &pal, cx)
            } else {
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .overflow_hidden()
                    .child(self.sidebar.clone())
                    .child(animate_card_in(
                        div()
                            .flex_1()
                            .h_full()
                            .min_h_0()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(main_content),
                        SharedString::from(format!("tab-view-{active_tab:?}")),
                    ))
            })
            .when(self.tutorial.is_none(), |el| {
                el.children(render_toast_overlay(&self.store, &pal, cx))
            })
    }
}

#[cfg(test)]
mod tests;
