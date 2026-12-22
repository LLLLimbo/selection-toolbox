use crate::login::current_account;
use crate::runtime::auth::{Command, Login};
use crate::runtime::{platform::open_external_url, tokio_bridge::TokioBridge};
use crate::state::store::dispatch_drive_backup;
use crate::state::theme::Palette;
use crate::views::settings::SettingsView;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

fn manage_password(view: &SettingsView, cx: &mut Context<SettingsView>) {
    let Some(page) = current_account(cx).and_then(|account| account.password_page) else {
        return;
    };
    let rx = cx
        .global::<TokioBridge>()
        .spawn_for_ui(async move { open_external_url(page.as_str()) });
    let store = view.store.clone();
    cx.spawn(async move |_, cx| {
        if let Ok(Err(_)) = rx.await {
            cx.update(|cx| {
                store.update(cx, |s, cx| {
                    s.show_toast("无法打开密码管理页，请检查默认浏览器。", true, false);
                    cx.notify();
                });
            });
        }
    })
    .detach();
}

fn workspace_account_card(can_import: bool, pal: &Palette, cx: &Context<SettingsView>) -> Option<Div> {
    let account = current_account(cx)?;
    let can_manage_password = account.password_page.is_some();
    let account_action = |label: &'static str, cmd: Command| {
        div().id(label).flex_shrink_0().px_4().py_2().rounded_xl()
            .bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
            .text_size(px(12.5)).font_medium().cursor_pointer()
            .hover(move |s| s.bg(pal.pill_hover))
            .on_click(move |_, _, cx| cx.global::<Login>().send(cmd)).child(label)
    };
    let hint = |message: &'static str| {
        div()
            .text_size(px(12.5))
            .text_color(pal.text_secondary)
            .child(message)
    };
    let heading = h_flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(16.))
                .font_semibold()
                .child(account.label),
        )
        .child(account_action("切换账号", Command::Switch))
        .when(can_manage_password, |row| {
            row.child(
                div()
                    .id("manage-password")
                    .flex_shrink_0()
                    .px_4()
                    .py_2()
                    .rounded_xl()
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.border_subtle)
                    .text_size(px(12.5))
                    .font_medium()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.pill_hover))
                    .on_click(cx.listener(|this, _, _, cx| manage_password(this, cx)))
                    .child("管理密码"),
            )
        });
    Some(
        pal.card()
            .p_5()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(pal.text_secondary)
                    .child("当前工作区账号"),
            )
            .child(heading)
            .when(can_import, |card| card.child(h_flex().items_center().gap_3()
                .child(hint("本机有未导入的旧数据，请重新登录此账号后确认。"))
                .child(account_action("导入旧版数据", Command::ImportLegacy)))
                .child(hint("如需导入旧数据，请先导入，再保存平台账号或配置助手。")))
            .child(hint(if can_manage_password {
                "请先核对浏览器中的账号，再选择「更改」。忘记密码请联系管理员。"
            } else {
                "如需开通密码登录，请联系管理员。"
            }))
            .child(hint(
                "切换或退出账号后，此工作区的自动选品和同步将暂停。",
            )),
    )
}

pub fn render_credentials_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let state = view.store.read(cx);
    let creds = &state.credentials;
    let sf = creds.iter().find(|c| c.system == "seerfar");
    let dxm = creds.iter().find(|c| c.system == "dianxiaomi");
    let gd = creds.iter().find(|c| c.system == "google_drive");
    let sf_ok = sf.map(|c| c.configured).unwrap_or(false);
    let offer_setup = sf_ok && !state.loading && state.writable()
        && !state.checking_assistants && state.assistants.as_ref().is_some_and(|all| !all.configured());
    let dxm_ok = dxm.map(|c| c.configured).unwrap_or(false);
    let drive = view.store.read(cx).drive.clone();
    let gd_ok = drive.status.can_backup();
    let can_connect = !drive.busy() && drive.status.remote().is_none() && !drive.backing_up;

    v_flex()
        .w_full()
        .max_w(px(640.))
        .mx_auto()
        .gap_5()
        .children(workspace_account_card(state.can_import, pal, cx))
        .child(div().text_size(px(18.)).font_semibold().child("凭证与系统钥匙串"))
        .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(
            "所有明文凭证均保存在操作系统钥匙串（macOS Keychain / Windows 凭据管理器），绝不写入本地数据库或日志。店小秘仅保存开放平台密钥与 Token，不保存账号密码。",
        ))
        // 1. Seerfar Card
        .child(
            pal.card()
                .id("seerfar-card")
                .anchor_scroll(Some(view.seerfar_anchor.clone()))
                .p_5()
                .gap_3()
                .child(
                    h_flex().justify_between().items_center()
                        .child(div().text_size(px(14.)).font_semibold().child("1. Seerfar 专用子账号"))
                        .child(status_pill(
                            sf_ok,
                            if sf_ok {
                                format!("已配置 ({})", sf.and_then(|c| c.masked_hint.as_deref()).unwrap_or(""))
                            } else if sf.is_none() {
                                if state.loading { "正在检查…" } else { "状态未知" }.into()
                            } else {
                                "未配置".into()
                            },
                            pal,
                        )),
                )
                .child(
                    h_flex().gap_3()
                        .child(div().flex_1().child(Input::new(&view.sf_user_in)))
                        .child(div().flex_1().child(Input::new(&view.sf_pass_in))),
                )
                .child(
                    h_flex().gap_2().items_center().flex_wrap().child(
                        div().id("save-sf").px_4().py_1p5().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                            .text_size(px(12.5)).font_medium().cursor_pointer().hover(|s| s.opacity(0.88))
                            .on_click(cx.listener(|this, _, _, cx| this.save_seerfar(cx)))
                            .child("保存到钥匙串"),
                    ).when(offer_setup, |row| row.child(
                        div().id("sf-setup").px_3().py_1p5().rounded_xl().bg(pal.pill_bg)
                            .text_size(px(12.5)).font_medium().cursor_pointer().hover(move |s| s.bg(pal.pill_hover))
                            .on_click(cx.listener(|this, _, window, cx| this.open_wizard(false, window, cx)))
                            .child("配置自动选品任务"))),
                ),
        )
        // 2. Dianxiaomi Open API Card
        .child(
            pal.card()
                .p_5()
                .gap_3()
                .child(
                    h_flex().justify_between().items_center()
                        .child(div().text_size(px(14.)).font_semibold().child("2. 店小秘开放平台 API"))
                        .child(status_pill(
                            dxm_ok,
                            if dxm_ok {
                                format!("已配置 ({})", dxm.and_then(|c| c.masked_hint.as_deref()).unwrap_or(""))
                            } else {
                                "未配置".into()
                            },
                            pal,
                        )),
                )
                .child(
                    h_flex().gap_3()
                        .child(div().flex_1().child(Input::new(&view.dxm_appid_in)))
                        .child(div().flex_1().child(Input::new(&view.dxm_secret_in))),
                )
                .child(
                    h_flex().gap_3()
                        .child(div().flex_1().child(Input::new(&view.dxm_access_in)))
                        .child(div().flex_1().child(Input::new(&view.dxm_refresh_in))),
                )
                .child(
                    h_flex().gap_2()
                        .child(
                            div().id("save-dxm").px_4().py_1p5().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                                .text_size(px(12.5)).font_medium().cursor_pointer().hover(|s| s.opacity(0.88))
                                .on_click(cx.listener(|this, _, _, cx| this.save_dxm(cx)))
                                .child("保存密钥"),
                        )
                        .child(
                            div().id("test-dxm").px_4().py_1p5().rounded_xl().bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                .text_size(px(12.5)).font_medium().cursor_pointer().hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                .on_click(cx.listener(|this, _, _, cx| this.test_dxm(cx)))
                                .child("测试连通性"),
                        ),
                ),
        )
        // 3. Google Drive OAuth Card
        .child(
            pal.card()
                .p_5()
                .gap_3()
                .child(
                    h_flex().justify_between().items_center()
                        .child(div().text_size(px(14.)).font_semibold().child("3. Google Drive 云端持久化"))
                        .child(status_pill(
                            gd_ok,
                            match gd.and_then(|c| c.masked_hint.as_deref()) {
                                Some(hint) if gd_ok => format!("{} ({hint})", drive.label()),
                                _ => drive.label().to_string(),
                            },
                            pal,
                        )),
                )
                .child(div().text_xs().text_color(pal.text_secondary).child(
                    "单独授权 Google Drive 后，可备份选品库和归档报告。云盘账号可以与工具箱账号不同，退出工具箱会暂停同步并保留授权。",
                ))
                .child(
                    h_flex().gap_2()
                        .when(can_connect, |row| row.child(
                            div().id("gd-connect").px_4().py_2().rounded_xl().bg(pal.accent_emerald).text_color(rgb(0xffffff))
                                .text_size(px(12.5)).font_semibold().cursor_pointer().hover(|s| s.opacity(0.88))
                                .on_click(cx.listener(|this, _, _, cx| crate::state::drive::authorize(this.store.clone(), cx)))
                                .child(if drive.linked() { "重新授权 Google Drive" } else { "授权 Google Drive" }),
                        ))
                        .when(gd_ok && can_connect, |el| {
                            el.child(
                                div().id("gd-del").px_3p5().py_2().rounded_xl().bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
                                    .text_xs().text_color(pal.text_secondary).cursor_pointer().hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                    .on_click(cx.listener(|this, _, _, cx| this.delete_cred("google_drive", cx)))
                                    .child("断开连接"),
                            )
                        }),
                ),
        )
}

pub fn render_cloud_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let drive = view.store.read(cx).drive.clone();
    let can_backup = drive.can_backup();
    v_flex()
        .w_full()
        .max_w(px(640.))
        .mx_auto()
        .gap_4()
        .child(
            h_flex().justify_between().items_center()
                .child(div().text_size(px(18.)).font_semibold().child("Google Drive 快照与恢复"))
                .child(
                    div().id("gd-backup-now").px_4().py_1p5().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                        .text_size(px(12.5)).font_semibold()
                        .when(!can_backup, |el| el.opacity(0.5))
                        .when(can_backup, |el| el.cursor_pointer().hover(|s| s.opacity(0.88))
                            .on_click(cx.listener(|this, _, _, cx| dispatch_drive_backup(this.store.clone(), cx))))
                        .child(if drive.backing_up { "正在备份…" } else { "立即备份快照" }),
                ),
        )
        .child(h_flex().justify_between().items_center().gap_2()
            .child(div().text_xs().text_color(pal.text_secondary).child(if view.old_backups {
                "仅显示当前账号可用的旧备份。请核对无账号信息的备份来源。"
            } else { "当前账号的备份" }))
            .when(drive.can_list(), |el| el.child(div().id("gd-old-backups").text_sm().text_color(pal.accent_blue).cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.show_snapshots(!this.old_backups, cx)))
                .child(if view.old_backups { "返回当前备份" } else { "查找旧版备份" }))))
        .child(
            pal.card()
                .p_4()
                .gap_2()
                .children(if !drive.can_list() {
                    vec![div().py_6().text_sm().text_color(pal.text_secondary)
                        .child(if drive.linked() || drive.busy() {
                            "完成云盘状态核验后可查看备份。"
                        } else { "请先在「平台账号连接」授权 Google Drive。" })
                        .into_any_element()]
                } else if let Some(message) = &view.snapshot_error {
                    vec![h_flex().py_4().gap_3().items_center()
                        .child(div().flex_1().text_sm().text_color(pal.accent_amber).child(message.clone()))
                        .child(div().id("retry-drive-list").text_sm().text_color(pal.accent_blue).cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.show_snapshots(this.old_backups, cx)))
                            .child("重新加载"))
                        .into_any_element()]
                } else if view.snapshots.is_empty() {
                    vec![div()
                        .py_8().flex().justify_center().text_size(px(13.)).text_color(pal.text_muted)
                        .child(if view.loading_backups || view.snapshot_revision != Some(drive.snapshot_revision) { "正在核验云端备份…" } else if view.old_backups {
                            "没有可导入的旧版备份。"
                        } else { "暂无云端备份。" })
                        .into_any_element()]
                } else {
                    view.snapshots.iter().enumerate().map(|(i, s)| {
                        let fid = s.file_id.clone();
                        let legacy = view.legacy_snapshot.as_ref() == Some(&fid);
                        h_flex()
                            .justify_between().items_center().px_3p5().py_2p5().rounded_xl().bg(pal.pill_bg).text_size(px(12.5))
                            .child(
                                v_flex()
                                    .child(div().font_medium().child(s.name.clone()))
                                    .when(legacy, |el| el.child(div().text_xs().text_color(pal.accent_amber)
                                        .child("旧备份无账号信息。确认来源后，将替换本机数据并绑定到当前账号。")))
                                    .child(div().text_size(px(11.)).text_color(pal.text_muted).child(format!(
                                        "{} · {}",
                                        crate::state::drive::backup_time(&s.created_time),
                                        s.size_bytes.map(|b| format!("{} KB", b / 1024)).unwrap_or_else(|| "—".into())
                                    ))),
                            )
                            .when(can_backup, |el| el.child(
                                div().id(SharedString::from(format!("snap-rest-{i}"))).px_3().py_1().rounded_lg()
                                    .bg(pal.pill_active).border_1().border_color(pal.border_subtle)
                                    .text_xs().text_color(pal.accent_blue).cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| this.restore_snapshot(fid.clone(), cx)))
                                    .child(if legacy { "确认导入旧备份" } else { "恢复此快照" }),
                            ))
                            .into_any_element()
                    }).collect()
                }),
        )
}

fn status_pill(ok: bool, text: String, pal: &Palette) -> Div {
    div()
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .text_size(px(11.5))
        .bg(if ok {
            pal.soft_tint(pal.accent_emerald, 0.14)
        } else {
            pal.pill_bg
        })
        .text_color(if ok {
            pal.accent_emerald
        } else {
            pal.text_muted
        })
        .child(text)
}
