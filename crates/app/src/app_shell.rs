use crate::components::banners::render_top_banners;
use crate::components::product_image::GlobalImageRegistry;
use crate::components::sidebar::Sidebar;
use crate::components::toast::render_toast_overlay;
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
        subscriptions.push(cx.observe(&store, |_, _, cx| cx.notify()));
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
            _subscriptions: subscriptions,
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
            .children(render_top_banners(&self.store, &pal, cx))
            .child(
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
                    )),
            )
            .children(render_toast_overlay(&self.store, &pal, cx))
    }
}
