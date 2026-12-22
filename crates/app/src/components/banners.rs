use crate::state::navigation::{NavTab, SettingsSection};
use crate::state::drive::{dispatch, Action as DriveAction};
use crate::state::store::AppStore;
use crate::state::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon, StyledExt as _};
use gpui_kit::*;

pub fn render_top_banners(
    store: &Entity<AppStore>,
    pal: &Palette,
    in_tutorial: bool,
    cx: &App,
) -> Option<AnyElement> {
    let state = store.read(cx);

    let drive = &state.drive;
    let message = if let Some(prompt) = &drive.confirmation {
        Some(format!("请确认所选 Google 账号（{}）是原备份账号。", prompt.account))
    } else if drive.authorizing && drive.status.lock != ozon_sel_core::service::DriveLock::Checking {
        Some("正在授权 Google Drive，请在浏览器中完成操作。".into())
    } else if drive.checking {
        Some("正在核验 Google Drive 设备状态…".into())
    } else if let Some(remote) = drive.status.remote() {
        Some(format!("当前工作区只读，另一台电脑（{}）正在使用中。", remote.hostname))
    } else {
        drive.status.warning().map(|reason| {
            if drive.status.read_only() { format!("暂时只读。{reason}") } else { reason }
        })
    };
    if let Some(message) = message {
        let button = |id: &'static str| {
            div().id(id).px_3().py_1().rounded_full().flex_shrink_0()
                .bg(pal.accent_amber).text_color(rgb(0x211609))
                .text_xs().font_semibold().cursor_pointer()
        };
        let mut banner = h_flex()
            .min_h(px(38.)).py_1().px_4().gap_3()
            .items_center().flex_shrink_0()
            .bg(pal.soft_tint(pal.accent_amber, 0.16))
            .border_b_1().border_color(pal.soft_tint(pal.accent_amber, 0.28))
            .text_xs().font_semibold()
            .child(Icon::new(IconName::Lock).size(px(13.)))
            .child(div().flex_1().min_w_0().child(message));
        if drive.confirmation.is_some() {
            for (id, label, accept) in [
                ("cancel-drive-account", "取消", false),
                ("confirm-drive-account", "确认是原账号", true),
            ] {
                let target = store.clone();
                banner = banner.child(button(id).child(label).on_click(move |_, _, cx| {
                    target.update(cx, |s, cx| {
                        if let Some(prompt) = s.drive.confirmation.take() {
                            let _ = prompt.answer.try_send(accept);
                        }
                        cx.notify();
                    });
                }));
            }
        } else if let Some(action) = drive.action().filter(|_| !in_tutorial) {
            let target = store.clone();
            let label = match action {
                DriveAction::Authorize => "重新授权 Google Drive",
                DriveAction::Retry => "重新检查云盘",
                DriveAction::Takeover => "同步最新数据并切换为本机操作",
            };
            banner = banner.child(button("drive-action").child(label)
                .on_click(move |_, _, cx| dispatch(target.clone(), action, cx)));
        }
        return Some(banner.into_any_element());
    }

    // 2. Only the active assistant contributes a setup reminder.
    if in_tutorial || (state.active_tab == NavTab::Explore && state.all_today_products().is_empty()) {
        return None;
    }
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
