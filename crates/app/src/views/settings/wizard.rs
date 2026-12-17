use super::SettingsView;
use crate::runtime::platform::open_local_path;
use crate::state::navigation::SettingsSection;
use crate::state::theme::Palette;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ozon_sel_core::integrations::{Assistant, InstallPart, SetupStatus, WORKBUDDY_BATCH_LIMIT};
use ozon_sel_core::models::CronStatusItem;

fn cred_chip(label: &'static str, ok: bool, pal: &Palette) -> Div {
    div()
        .px_2()
        .py_0p5()
        .rounded_full()
        .text_size(px(11.5))
        .font_medium()
        .bg(if ok {
            pal.soft_tint(pal.accent_emerald, 0.12)
        } else {
            pal.pill_bg
        })
        .text_color(if ok { pal.accent_emerald } else { pal.text_muted })
        .child(format!("{} {label}", if ok { "✓" } else { "○" }))
}

fn adv_btn(
    id: &'static str,
    label: &'static str,
    pal: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let h = pal.pill_hover;
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(pal.pill_bg)
        .border_1()
        .border_color(pal.border_subtle)
        .text_xs()
        .cursor_pointer()
        .hover(move |s| s.bg(h))
        .on_click(on_click)
        .child(label)
}

pub fn render_wizard_section(view: &SettingsView, pal: &Palette, cx: &mut Context<SettingsView>) -> Div {
    let root = v_flex().w_full().max_w(px(740.)).mx_auto().gap_4().child(
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(div().text_size(px(19.)).font_semibold().child("自动选品任务"))
            .child(adv_btn(
                "wiz-refresh",
                if view.wizard_busy {
                    "处理中…"
                } else {
                    "重新检测"
                },
                pal,
                cx.listener(|this, _, _, cx| this.refresh_wizard_status(cx)),
            )),
    );
    let store = view.store.read(cx);
    let Some(all) = &store.assistants else {
        return root.child(
            div().text_sm().text_color(pal.text_secondary).child(
                view.wizard_message
                    .as_ref()
                    .map(|(_, msg)| msg.clone())
                    .unwrap_or_else(|| "正在检测本机助手…".into()),
            ),
        );
    };
    let selected = view.wizard_selection.unwrap_or(all.active);
    let current = selected == all.active;
    let profile = all.profiles[&selected].clone();
    let active_label = all.active.label();
    let wb = selected.is_workbuddy();
    let ready = profile.attention().is_none();
    let configured = current && ready && (!wb || all.has_schedule);
    let mut statuses = Vec::new();
    for assistant in Assistant::ALL {
        let status = &all.profiles[&assistant];
        let label = if assistant == all.active && (status.detected || status.mcp_configured) {
            "当前使用"
        } else if !status.detected {
            "未检测到"
        } else if status.attention().is_none() {
            "已配置"
        } else {
            "已检测到"
        };
        statuses.push((assistant, label));
    }
    let last = current.then(|| all.last_contact.clone()).flatten();
    let activity = task_status(
        profile.task_files,
        current,
        configured,
        store
            .health
            .as_ref()
            .map_or(&[], |health| health.crons.as_slice()),
    );
    let accounts = ["seerfar", "dianxiaomi", "google_drive"]
        .map(|id| store.credentials.iter().any(|c| c.system == id && c.configured));
    let cta = if view.wizard_busy {
        "处理中…"
    } else if !current {
        "一键配置并切换"
    } else if configured {
        "更新配置"
    } else {
        "一键配置"
    };
    let help = if !current {
        format!("当前由 {active_label} 执行。切换后请暂停原助手的两项定时任务，避免继续消耗额度。")
    } else if wb && configured {
        "修改时间后请更新配置，并向 WorkBuddy 重新发送任务指令。".into()
    } else if wb {
        "配置后请在 WorkBuddy 新对话中粘贴并发送任务指令，确认两项任务的时间和权限。".into()
    } else {
        "同一个助手负责每日选品和深度调研。任务运行期间请保持电脑和两个客户端在线。".into()
    };
    root.child(
        h_flex().w_full().gap_2p5()
            .children(statuses.into_iter().map(|(assistant, text)| {
                let picked = assistant == selected;
                v_flex().id(assistant.id()).flex_1().min_w_0().p_3().gap_1p5()
                    .rounded_xl().border_1()
                    .border_color(if picked { pal.accent_blue } else { pal.border_subtle })
                    .bg(if picked { pal.soft_tint(pal.accent_blue, 0.09) } else { pal.card_bg })
                    .when(!view.wizard_busy, |el| el.cursor_pointer()
                        .hover({ let color = pal.accent_blue; move |s| s.border_color(color) })
                        .on_click(cx.listener(move |this, _, _, cx| this.select_assistant(assistant, cx))))
                    .child(div().text_size(px(13.)).font_semibold()
                        .text_color(if picked { pal.accent_blue } else { pal.text_primary })
                        .child(assistant.label()))
                    .child(h_flex().items_center().justify_between().h(px(16.))
                        .child(div().text_xs().text_color(pal.text_secondary).child(text))
                        .when(picked, |el| el.child(Icon::new(IconName::CircleCheck).size(px(15.)).text_color(pal.accent_blue))))
            })),
    )
    .child(
        pal.card().p_4().gap_3()
            .child(h_flex().items_start().justify_between().gap_4().flex_wrap()
                .child(v_flex().gap_1p5()
                    .child(div().text_xs().text_color(pal.text_secondary)
                        .child(format!("每日选品 · {}", profile.schedule.timezone)))
                    .child(h_flex().gap_1p5().items_center()
                        .child(div().w(px(66.)).child(Input::new(&view.daily_hour_in)))
                        .child("∶")
                        .child(div().w(px(66.)).child(Input::new(&view.daily_min_in)))))
                .child(v_flex().gap_1p5().flex_1().min_w(px(152.))
                    .child(div().text_xs().text_color(pal.text_secondary)
                        .child(if wb { "深度调研" } else { "调研间隔（分钟）" }))
                    .child(if wb {
                        div().py_2().text_size(px(13.)).font_medium()
                            .child(format!("每小时 · 每轮最多 {WORKBUDDY_BATCH_LIMIT} 件"))
                    } else {
                        div().max_w(px(112.)).child(Input::new(&view.research_interval_in))
                    }))
                .child(h_flex().id("wizard-install").gap_2().mt_5().items_center()
                    .px_4().py_2().rounded_xl().bg(pal.accent_blue).text_color(rgb(0xffffff))
                    .text_size(px(13.)).font_semibold().flex_shrink_0()
                    .when(view.wizard_busy, |el| el.opacity(0.55))
                    .when(!view.wizard_busy, |el| el.cursor_pointer().hover(|s| s.opacity(0.88))
                        .on_click(cx.listener(|this, _, _, cx| this.run_setup(InstallPart::All, cx))))
                    .child(Icon::new(IconName::Sparkles).size(px(15.))).child(cta)))
            .child(div().text_xs().text_color(pal.text_secondary).child(help))
            .when(wb && last.is_none(), |el| el.child(
                div().text_xs().text_color(pal.text_secondary)
                    .child("首次使用请在「连接器 → 自定义连接器 → 我的 MCP」核对并信任 ozon-selection，再发送任务指令。")))
            .when(!profile.detected, |el| el.child(div().text_xs().text_color(pal.accent_amber)
                .child(format!("暂未检测到 {}。可提前写入配置，安装并登录后请点击「重新检测」。", selected.label()))))
            .when(!profile.bridge_available, |el| el.child(div().text_xs().text_color(pal.accent_red)
                .child("缺少 ozon-sel-mcp，请确认桥接程序和选品客户端在同一目录。")))
            .when_some(view.wizard_message.as_ref(), |el, (error, msg)| {
                let col = if *error { pal.accent_red } else { pal.accent_emerald };
                el.child(div().rounded_lg().px_3().py_2().bg(pal.soft_tint(col, 0.09)).text_color(col).text_xs().child(msg.clone()))
            })
            .when(configured && wb, |el| el.child(h_flex().items_center().gap_2().flex_wrap()
                .child(adv_btn("wizard-copy", "复制任务指令", pal, cx.listener(|this, _, _, cx| this.copy_instructions(false, cx))))
                .when(profile.detected, |el| el
                    .child(adv_btn("wizard-open", "复制并打开 WorkBuddy", pal, cx.listener(|this, _, _, cx| this.copy_instructions(true, cx))))
                    .child(div().text_xs().text_color(pal.text_muted).child("未找到连接器时，请重启 WorkBuddy。")))))
            .when(configured && !wb, |el| el.child(div().text_xs().text_color(pal.text_secondary)
                .child("刷新或重启 Antigravity，并在 Automations 中启用「Ozon 每日选品」和「Ozon 深度调研轮询」。"))),
    )
    .child(status_panel(&profile, current, last, activity, pal))
    .child(
        h_flex().items_center().gap_2().flex_wrap()
            .child(cred_chip("Seerfar", accounts[0], pal))
            .child(cred_chip("店小秘", accounts[1], pal))
            .child(cred_chip("Google 云盘", accounts[2], pal))
            .child(div().id("wiz-go-creds").text_xs().text_color(pal.accent_blue).cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.store.update(cx, |s, cx| { s.settings_section = SettingsSection::Credentials; cx.notify(); });
                })).child("管理账号 →")),
    )
    .child(advanced_panel(view, &profile, current, pal, cx))
}

fn task_status(
    task_files: Option<u8>,
    current: bool,
    configured: bool,
    crons: &[CronStatusItem],
) -> (bool, String) {
    if let Some(n) = task_files {
        return (n == 2, format!("已生成 {n}/2 个任务文件"));
    }
    if !current {
        return (false, "当前未启用".into());
    }
    if !configured {
        return (false, "待配置".into());
    }
    let mut seen = 0;
    for cron in crons.iter().filter(|cron| cron.last_seen_at.is_some()) {
        let name = if cron.job_type == "daily" {
            "每日选品"
        } else {
            "深度调研"
        };
        if cron.overdue {
            return (false, format!("{name}已超时，请检查定时任务"));
        }
        match cron.last_status.as_str() {
            "failed" => return (false, format!("{name}上次运行失败")),
            "partial" => return (false, format!("{name}上次仅部分完成")),
            _ => seen += 1,
        }
    }
    if seen == 0 {
        (false, "已生成指令，待首次运行".into())
    } else {
        (seen == 2, format!("已收到 {seen}/2 类任务调用"))
    }
}

fn status_panel(
    status: &SetupStatus,
    current: bool,
    last: Option<String>,
    (tasks_ok, tasks): (bool, String),
    pal: &Palette,
) -> Div {
    let connection = status.mcp_matches && status.bridge_available;
    let mcp = if connection {
        "配置已写入"
    } else if status.mcp_configured {
        "需更新"
    } else {
        "未配置"
    };
    let skills = if status.skills_up_to_date {
        "已同步"
    } else if status.skills_installed {
        "需更新"
    } else {
        "未安装"
    };
    let contact = last
        .as_deref()
        .and_then(|ts| chrono::DateTime::parse_from_rfc3339(ts).ok())
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| {
            if current {
                "待首次连接"
            } else {
                "当前未启用"
            }
            .into()
        });
    let rows = [
        ("MCP 配置", connection, mcp.to_owned()),
        ("选品与调研技能", status.skills_up_to_date, skills.to_owned()),
        (
            if status.assistant.is_workbuddy() {
                "任务调用"
            } else {
                "定时任务"
            },
            tasks_ok,
            tasks,
        ),
        ("最近成功调用", last.is_some(), contact),
    ];
    pal.card()
        .px_4()
        .py_1()
        .children(rows.into_iter().enumerate().map(|(i, (label, ok, info))| {
            let col = if ok { pal.accent_emerald } else { pal.text_muted };
            h_flex()
                .items_center()
                .py_2p5()
                .justify_between()
                .gap_3()
                .when(i > 0, |el| el.border_t_1().border_color(pal.border_subtle))
                .child(div().text_size(px(13.)).child(label))
                .child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .text_color(col)
                        .text_xs()
                        .child(
                            Icon::new(if ok {
                                IconName::CircleCheck
                            } else {
                                IconName::Clock
                            })
                            .size(px(14.)),
                        )
                        .child(info),
                )
        }))
}

fn advanced_panel(
    view: &SettingsView,
    profile: &SetupStatus,
    current: bool,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let dir = profile.config_dir.clone();
    let mcp_json = serde_json::to_string_pretty(&profile.snippet).unwrap_or_default();
    let copy_json = mcp_json.clone();
    pal.card()
        .overflow_hidden()
        .child(
            h_flex()
                .id("wiz-toggle-adv")
                .px_4()
                .py_3()
                .justify_between()
                .items_center()
                .text_size(px(12.5))
                .font_medium()
                .text_color(pal.text_secondary)
                .cursor_pointer()
                .hover({
                    let h = pal.pill_hover;
                    move |s| s.bg(h)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_advanced_details = !this.show_advanced_details;
                    cx.notify();
                }))
                .child("高级选项")
                .child(
                    Icon::new(if view.show_advanced_details {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(px(15.)),
                ),
        )
        .when(view.show_advanced_details, |el| {
            el.child(
                v_flex()
                    .px_4()
                    .pb_4()
                    .pt_3()
                    .border_t_1()
                    .border_color(pal.border_subtle)
                    .gap_3()
                    .text_xs()
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(adv_btn(
                                "wiz-write-mcp",
                                "仅写入 MCP",
                                pal,
                                cx.listener(|this, _, _, cx| this.run_setup(InstallPart::Connection, cx)),
                            ))
                            .child(adv_btn(
                                "wiz-skills",
                                "仅同步技能",
                                pal,
                                cx.listener(|this, _, _, cx| this.run_setup(InstallPart::Skills, cx)),
                            ))
                            .when(!profile.assistant.is_workbuddy() && current, |el| {
                                el.child(adv_btn(
                                    "ag-write-auto",
                                    "仅写入定时任务",
                                    pal,
                                    cx.listener(|this, _, _, cx| {
                                        this.run_setup(InstallPart::AntigravityTasks, cx)
                                    }),
                                ))
                            })
                            .child(adv_btn(
                                "copy-mcp-json",
                                "复制 MCP 片段",
                                pal,
                                cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy_json.clone()));
                                    this.store.update(cx, |s, cx| {
                                        s.show_toast("已复制 MCP 配置片段", false, false);
                                        cx.notify();
                                    });
                                }),
                            ))
                            .child(adv_btn(
                                "wiz-open-dir",
                                "打开配置目录",
                                pal,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = open_local_path(&dir) {
                                        this.wizard_message = Some((true, e.to_string()));
                                        cx.notify();
                                    }
                                }),
                            )),
                    )
                    .child(
                        div().text_color(pal.text_muted).child(
                            profile
                                .config_dir
                                .join(profile.assistant.mcp_file())
                                .display()
                                .to_string(),
                        ),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .p_3()
                            .bg(pal.solid_bg)
                            .border_1()
                            .border_color(pal.border_subtle)
                            .text_size(px(11.))
                            .child(mcp_json),
                    ),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{task_status, CronStatusItem};

    #[test]
    fn workbuddy_files_alone_do_not_count_as_successful_task_calls() {
        let mut crons = ["daily", "research"].map(|job| CronStatusItem {
            job_type: job.into(),
            last_seen_at: Some("2026-12-17T00:00:00Z".into()),
            last_tool: None,
            last_status: "ok".into(),
            last_message: None,
            overdue: false,
        });
        assert!(!task_status(None, true, true, &[]).0);
        assert!(!task_status(None, true, true, &crons[..1]).0);
        assert!(!task_status(None, false, true, &crons).0);
        assert!(task_status(None, true, true, &crons).0);
        crons[0].last_status = "failed".into();
        assert!(!task_status(None, true, true, &crons).0);
        crons[0].last_status = "partial".into();
        assert!(!task_status(None, true, true, &crons).0);
        crons[0].last_status = "ok".into();
        crons[1].overdue = true;
        assert!(!task_status(None, true, true, &crons).0);
    }
}
