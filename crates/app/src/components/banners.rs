use crate::state::navigation::{NavTab, SettingsSection};
use crate::state::store::{dispatch_takeover_lock, AppStore};
use crate::state::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon, StyledExt as _};
use gpui_kit::*;

pub fn render_top_banners(
    store: &Entity<AppStore>,
    pal: &Palette,
    cx: &App,
) -> Option<AnyElement> {
    let state = store.read(cx);

    // 1. Multi-device read-only lock banner (highest priority)
    if let Some(lock) = state.read_only_lock() {
        let host = lock.hostname.clone();
        let retry = lock.device_id.is_empty();
        let store_btn = store.clone();
        return Some(
            h_flex()
                .h(px(38.))
                .px_4()
                .justify_between()
                .items_center()
                .flex_shrink_0()
                .bg(pal.soft_tint(pal.accent_amber, 0.16))
                .border_b_1()
                .border_color(pal.soft_tint(pal.accent_amber, 0.28))
                .text_xs()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .font_semibold()
                        .child(Icon::new(IconName::Lock).size(px(13.)))
                        .child(if retry {
                            "暂时只读。请检查网络或在设置中重新授权 Google Drive。".to_owned()
                        } else {
                            format!("只读模式，另一台电脑（{host}）正在使用中")
                        }),
                )
                .child(
                    div()
                        .id("btn-takeover-lock")
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .bg(pal.accent_amber)
                        .text_color(rgb(0xffffff))
                        .text_xs()
                        .font_semibold()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            dispatch_takeover_lock(store_btn.clone(), cx);
                        })
                        .child(if retry { "重新检查云盘" } else { "同步最新数据并切换为本机操作" }),
                )
                .into_any_element(),
        );
    }

    // 2. Only the active assistant contributes a setup reminder.
    let on_wizard = state.active_tab == NavTab::Settings
        && state.settings_section == SettingsSection::Wizard;
    if !state.setup_banner_dismissed && !on_wizard {
        if let Some(assistants) = &state.assistants {
            if let Some(reason) = assistants.setup_reminder() {
                let store_go = store.clone();
                let store_dismiss = store.clone();
                return Some(
                    h_flex()
                        .h(px(38.))
                        .px_4()
                        .justify_between()
                        .items_center()
                        .flex_shrink_0()
                        .bg(pal.soft_tint(pal.accent_blue, 0.10))
                        .border_b_1()
                        .border_color(pal.soft_tint(pal.accent_blue, 0.22))
                        .text_xs()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .font_semibold()
                                .child(
                                    Icon::new(IconName::Sparkles)
                                        .size(px(13.))
                                        .text_color(pal.accent_blue),
                                )
                                .child(format!("自动选品环境待配置：{reason}")),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .id("btn-open-wizard-banner")
                                        .px_3()
                                        .py_1()
                                        .rounded_full()
                                        .bg(pal.accent_blue)
                                        .text_color(rgb(0xffffff))
                                        .text_xs()
                                        .font_semibold()
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            store_go.update(cx, |s, cx| {
                                                s.open_wizard();
                                                cx.notify();
                                            });
                                        })
                                        .child("前往一键配置"),
                                )
                                .child(
                                    div()
                                        .id("btn-dismiss-setup-banner")
                                        .p_1()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .text_color(pal.text_muted)
                                        .on_click(move |_, _, cx| {
                                            store_dismiss.update(cx, |s, cx| {
                                                s.setup_banner_dismissed = true;
                                                cx.notify();
                                            });
                                        })
                                        .child(Icon::new(IconName::X).size(px(13.))),
                                ),
                        )
                        .into_any_element(),
                );
            }
        }
    }

    None
}
