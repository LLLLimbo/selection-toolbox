use crate::state::navigation::NavTab;
use crate::state::store::{dispatch_drive_backup, dispatch_dxm_sync, AppStore};
use crate::state::theme::{animate_modal_in, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::theme::ActiveTheme as _;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

pub const BUSINESS_TABS: [NavTab; 5] = [
    NavTab::Market, NavTab::Explore, NavTab::Research, NavTab::History, NavTab::Pools,
];

pub fn sidebar_width(collapsed: bool) -> f32 {
    if collapsed { 64. } else { 196. }
}

pub fn tab_label(tab: NavTab, collapsed: bool) -> Div {
    let icon = match tab {
        NavTab::Market => IconName::TrendingUp,
        NavTab::Explore => IconName::Sparkles,
        NavTab::Research => IconName::Microscope,
        NavTab::History => IconName::Archive,
        NavTab::Pools => IconName::Layers,
        NavTab::Settings => IconName::Settings,
    };
    h_flex().gap_2p5().items_center()
        .child(Icon::new(icon).size(px(16.)))
        .when(!collapsed, |el| el.child(tab.label()))
}

pub struct Sidebar {
    store: Entity<AppStore>,
    pub(crate) collapsed: bool,
    health_open: bool,
    copied_version: bool,
    _sub: Subscription,
}

impl Sidebar {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&store, |_, _, cx| cx.notify());
        Self {
            store,
            collapsed: false,
            health_open: false,
            copied_version: false,
            _sub: sub,
        }
    }

    fn copy_version(&mut self, cx: &mut Context<Self>) {
        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        cx.write_to_clipboard(ClipboardItem::new_string(ver));
        self.copied_version = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |s, cx| {
                s.copied_version = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn render_health_popover(&self, pal: &Palette, cx: &mut Context<Self>) -> AnimationElement<Div> {
        let state = self.store.read(cx);
        let health = state.health.clone();
        let assistants = state.assistants.as_ref();
        let store_wizard = self.store.clone();
        let store_dxm = self.store.clone();
        let store_drive = self.store.clone();

        let sheet = pal
            .sheet()
            .gap_3()
            .p_4()
            .w(px(310.))
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(13.)).font_semibold().child("自动任务与数据同步"))
                    .child(
                        div()
                            .id("health-open-wizard")
                            .text_size(px(11.5))
                            .font_medium()
                            .text_color(pal.accent_blue)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.health_open = false;
                                store_wizard.update(cx, |s, cx| {
                                    s.open_wizard();
                                    cx.notify();
                                });
                                cx.notify();
                            }))
                            .child("自动任务设置"),
                    ),
            )
            .when_some(
                health.as_ref().filter(|h| !h.warnings.is_empty()),
                |el, h| {
                    el.child(
                        v_flex()
                            .w_full()
                            .gap_1p5()
                            .p_2p5()
                            .rounded_xl()
                            .bg(pal.soft_tint(pal.accent_amber, 0.12))
                            .border_1()
                            .border_color(pal.soft_tint(pal.accent_amber, 0.28))
                            .text_xs()
                            .children(h.warnings.iter().map(|w| {
                                h_flex()
                                    .w_full()
                                    .gap_1p5()
                                    .items_start()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .mt(px(1.5))
                                            .child(
                                                Icon::new(IconName::TriangleAlert)
                                                    .size(px(13.))
                                                    .text_color(pal.accent_amber),
                                            ),
                                    )
                                    .child(div().flex_1().min_w_0().child(w.clone()))
                            })),
                    )
                },
            )
            .child(
                v_flex()
                    .gap_2()
                    .text_xs()
                    .children(
                        health
                            .as_ref()
                            .map(|h| h.crons.clone())
                            .unwrap_or_default()
                            .into_iter()
                            .map(|c| {
                                let title = match (c.job_type.as_str(), assistants) {
                                    ("daily", Some(a)) => format!("每日自动选品（{}）", a.daily_time()),
                                    ("daily", None) => "每日自动选品".to_string(),
                                    (_, Some(a)) => format!("深度调研巡检（{}）", a.research_frequency()),
                                    (_, None) => "深度调研巡检".to_string(),
                                };
                                let seen = c
                                    .last_seen_at
                                    .as_deref()
                                    .map(|s| {
                                        format!(
                                            "最近运行：{}",
                                            s.chars().take(16).collect::<String>().replace('T', " ")
                                        )
                                    })
                                    .unwrap_or_else(|| "尚未运行".to_string());
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .px_2p5()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(pal.pill_bg)
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(div().font_medium().child(title))
                                            .child(div().text_size(px(11.)).text_color(pal.text_muted).child(seen)),
                                    )
                                    .child(if c.overdue {
                                        Icon::new(IconName::TriangleAlert)
                                            .size(px(14.))
                                            .text_color(pal.accent_amber)
                                    } else {
                                        Icon::new(IconName::CircleCheck)
                                            .size(px(14.))
                                            .text_color(pal.accent_emerald)
                                    })
                            }),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .px_2p5()
                            .py_2()
                            .rounded_lg()
                            .bg(pal.pill_bg)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(div().font_medium().child("店小秘自有货盘"))
                                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child(format!(
                                        "已同步 {} 个 SKU · {}",
                                        health.as_ref().map(|h| h.dxm_item_count).unwrap_or(0),
                                        health
                                            .as_ref()
                                            .and_then(|h| h.dxm_last_sync.as_deref())
                                            .map(|s| s.chars().take(10).collect::<String>())
                                            .unwrap_or_else(|| "未同步".into())
                                    ))),
                            )
                            .child(
                                div()
                                    .id("sidebar-dxm-sync")
                                    .p_1p5()
                                    .rounded_lg()
                                    .bg(pal.pill_active)
                                    .cursor_pointer()
                                    .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                    .on_click(move |_, _, cx| {
                                        dispatch_dxm_sync(store_dxm.clone(), cx);
                                    })
                                    .child(Icon::new(IconName::RefreshCw).size(px(13.))),
                            ),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .px_2p5()
                            .py_2()
                            .rounded_lg()
                            .bg(pal.pill_bg)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(div().font_medium().child(if state.drive.status.can_backup() {
                                        "Google 云盘自动备份".to_string()
                                    } else {
                                        format!("Google 云盘 · {}", state.drive.label())
                                    }))
                                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child(
                                        health
                                            .as_ref()
                                            .and_then(|h| h.drive_last_backup.as_deref())
                                            .map(crate::state::drive::backup_time)
                                            .unwrap_or_else(|| "尚未备份".into()),
                                    )),
                            )
                            .child(
                                div()
                                    .id("sidebar-drive-backup")
                                    .p_1p5()
                                    .rounded_lg()
                                    .bg(pal.pill_active)
                                    .when(!state.drive.can_backup(), |el| el.opacity(0.4))
                                    .when(state.drive.can_backup(), |el| el.cursor_pointer()
                                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                        .on_click(move |_, _, cx| {
                                            dispatch_drive_backup(store_drive.clone(), cx);
                                        }))
                                    .child(Icon::new(IconName::CloudUpload).size(px(13.))),
                            ),
                    ),
            );

        animate_modal_in(sheet, "health-popover-anim")
    }
}

impl Render for Sidebar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::for_mode(cx.theme().is_dark());
        let state = self.store.read(cx);
        let active_tab = state.active_tab;
        let explore_count = state.archive.pending;
        let research_count = if !state.latest_reports.is_empty() {
            state.latest_reports.len()
        } else {
            state.tasks.len()
        };
        let history_count = state.runs.len();
        let pools_count = state.pools_total_count();
        let is_warn = state
            .health
            .as_ref()
            .map(|h| h.overall == "warn")
            .unwrap_or(false);
        let warn_len = state
            .health
            .as_ref()
            .map(|h| h.warnings.len())
            .unwrap_or(1);

        let version_label = format!("v{}", env!("CARGO_PKG_VERSION"));
        let target_w = sidebar_width(self.collapsed);

        let nav_items = BUSINESS_TABS.into_iter().zip([
            None, Some(explore_count), Some(research_count),
            (history_count > 0).then_some(history_count), Some(pools_count),
        ]);

        let status_color = if is_warn {
            pal.accent_amber
        } else {
            pal.accent_emerald
        };

        let aside = div()
            .relative()
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .flex_shrink_0()
            .bg(pal.sidebar_bg)
            .border_r_1()
            .border_color(pal.border_subtle)
            .px(if self.collapsed { px(8.) } else { px(12.) })
            .pt(px(14.))
            .pb(px(14.))
            // Top Brand + 5 Navigation Tabs
            .child(
                v_flex()
                    .gap_5()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .px_2()
                            .when(!self.collapsed, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .font_bold()
                                        .text_color(pal.text_primary)
                                        .child("OZON 智能选品"),
                                )
                            })
                            .child(
                                div()
                                    .id("sidebar-toggle")
                                    .p_1p5()
                                    .rounded_lg()
                                    .cursor_pointer()
                                    .text_color(pal.text_muted)
                                    .hover(move |s| s.bg(pal.pill_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.collapsed = !this.collapsed;
                                        cx.notify();
                                    }))
                                    .child(
                                        Icon::new(if self.collapsed {
                                            IconName::PanelLeftOpen
                                        } else {
                                            IconName::PanelLeftClose
                                        })
                                        .size(px(15.)),
                                    ),
                            ),
                    )
                    .child(v_flex().gap_1().children(nav_items.map(
                        |(tab, badge)| {
                            let active = active_tab == tab;
                            let store_click = self.store.clone();
                            let active_shadow = pal.pill_shadow();
                            h_flex()
                                .id(SharedString::from(format!("nav-{:?}", tab)))
                                .test_support()
                                .aria_label(match badge {
                                    Some(n) => format!("{} ({n})", tab.label()),
                                    None => tab.label().to_string(),
                                })
                                .justify_between()
                                .items_center()
                                .px_2p5()
                                .py_2p5()
                                .rounded(px(10.))
                                .cursor_pointer()
                                .bg(if active {
                                    pal.pill_active
                                } else {
                                    gpui_kit::transparent_black()
                                })
                                .when(active, |el| el.shadow(active_shadow))
                                .when(!active, |el| el.hover(move |s| s.bg(pal.pill_hover)))
                                .text_color(if active {
                                    pal.text_primary
                                } else {
                                    pal.text_secondary
                                })
                                .text_size(px(13.5))
                                .font_medium()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.health_open = false;
                                    store_click.update(cx, |s, cx| {
                                        s.set_tab(tab);
                                        cx.notify();
                                    });
                                    cx.notify();
                                }))
                                .child(tab_label(tab, self.collapsed))
                                .when(!self.collapsed, |el| {
                                    el.when_some(badge, |el, count| {
                                        el.child(
                                            div()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(pal.pill_bg)
                                                .text_color(pal.text_muted)
                                                .text_size(px(11.))
                                                .child(count.to_string()),
                                        )
                                    })
                                })
                        },
                    ))),
            )
            // Account and workspace actions
            .child(
                v_flex()
                    .gap_1p5()
                    .pt_3()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .child(crate::login::account(self.collapsed, &pal, cx))
                    .child(
                        h_flex()
                            .id("sidebar-health-trigger")
                            .gap_2p5()
                            .items_center()
                            .px_2p5()
                            .py_2()
                            .rounded(px(10.))
                            .cursor_pointer()
                            .bg(if self.health_open {
                                pal.pill_bg
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .hover(move |s| s.bg(pal.pill_hover))
                            .text_color(pal.text_secondary)
                            .text_size(px(12.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.health_open = !this.health_open;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(14.))
                                    .h(px(14.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(pal.soft_tint(status_color, 0.22))
                                    .child(
                                        div()
                                            .w(px(7.))
                                            .h(px(7.))
                                            .rounded_full()
                                            .bg(status_color),
                                    )
                                    .with_animation(
                                        "sidebar-health-pulse",
                                        Animation::new(Duration::from_millis(2200))
                                            .repeat()
                                            .with_easing(pulsating_between(0.65, 1.0)),
                                        |el, v| el.opacity(v),
                                    ),
                            )
                            .when(!self.collapsed, |el| {
                                el.child(if is_warn {
                                    format!("有 {warn_len} 项待关注")
                                } else {
                                    "系统运行正常".to_string()
                                })
                            }),
                    )
                    .child({
                        let active = active_tab == NavTab::Settings;
                        let store_settings = self.store.clone();
                        let active_shadow = pal.pill_shadow();
                        h_flex()
                            .id("nav-settings")
                            .gap_2p5()
                            .items_center()
                            .px_2p5()
                            .py_2()
                            .rounded(px(10.))
                            .cursor_pointer()
                            .bg(if active {
                                pal.pill_active
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .when(active, |el| el.shadow(active_shadow))
                            .when(!active, |el| el.hover(move |s| s.bg(pal.pill_hover)))
                            .text_color(if active {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            })
                            .text_size(px(12.5))
                            .font_medium()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.health_open = false;
                                store_settings.update(cx, |s, cx| {
                                    s.set_tab(NavTab::Settings);
                                    cx.notify();
                                });
                                cx.notify();
                            }))
                            .child(Icon::new(IconName::Settings).size(px(15.)))
                            .when(!self.collapsed, |el| el.child("系统设置"))
                    })
                    .child(
                        h_flex()
                            .id("sidebar-version-copy")
                            .justify_between()
                            .items_center()
                            .px_2p5()
                            .py_1()
                            .rounded(px(8.))
                            .cursor_pointer()
                            .text_size(px(11.))
                            .text_color(if self.copied_version {
                                pal.accent_emerald
                            } else {
                                pal.text_muted
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_version(cx);
                            }))
                            .when(self.collapsed, |el| {
                                el.justify_center().child(if self.copied_version {
                                    "已复制".to_string()
                                } else {
                                    version_label.clone()
                                })
                            })
                            .when(!self.collapsed, |el| {
                                el.child(if self.copied_version {
                                    "已复制版本"
                                } else {
                                    "当前版本"
                                })
                                .child(version_label)
                            }),
                    ),
            )
            // Floating Health Popover anchored above bottom-left of sidebar
            .when(self.health_open, |el| {
                el.child(deferred(
                    div()
                        .absolute()
                        .left_3()
                        .bottom(px(116.))
                        .child(self.render_health_popover(&pal, cx)),
                ))
            });

        aside.with_spring(
            "sidebar-width-spring",
            SpringAnimation::new(SpringConfig::new(320.0, 34.0, 1.0)).to(target_w),
            |el, w| el.w(px(w)),
        )
    }
}
