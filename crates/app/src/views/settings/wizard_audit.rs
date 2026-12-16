use crate::runtime::platform::open_local_path;
use crate::state::navigation::SettingsSection;
use crate::state::theme::Palette;
use crate::views::settings::SettingsView;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const AUDIT_FILTERS: [(&str, &str); 6] = [
    ("", "全部工具"),
    ("get_credential", "get_credential"),
    ("save_recommendations", "save_recommendations"),
    ("claim_research_task", "claim_research_task"),
    ("submit_research_report", "submit_research_report"),
    ("ping", "ping"),
];

pub fn render_wizard_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    let status = view.ag_status.as_ref();
    let last_ev = view.store.read(cx).last_mcp_event.clone();
    let creds = &view.store.read(cx).credentials;
    let sf_ok = creds.iter().any(|c| c.system == "seerfar" && c.configured);
    let dxm_ok = creds.iter().any(|c| c.system == "dianxiaomi" && c.configured);
    let gd_ok = creds.iter().any(|c| c.system == "google_drive" && c.configured);
    let all_three = sf_ok && dxm_ok && gd_ok;

    let mut active_pref_parts = Vec::new();
    if view.draft.category_scope_enabled && !view.draft.target_categories.is_empty() {
        active_pref_parts.push(format!("限定 {} 个类目", view.draft.target_categories.len()));
    }
    if !view.draft.custom_preferences.trim().is_empty() {
        active_pref_parts.push("已设其他偏好".to_string());
    }
    let active_cat_sum = if active_pref_parts.is_empty() {
        String::new()
    } else {
        format!(" · {}", active_pref_parts.join(" · "))
    };

    let mcp_ok = status.map(|s| s.mcp_configured && s.mcp_path_matches).unwrap_or(false);
    let skills_ok = status.map(|s| s.skills_installed && s.skills_up_to_date).unwrap_or(false);
    let auto_ok = status.map(|s| s.daily_automation_installed && s.research_automation_installed).unwrap_or(false);
    let all_ready = status.map(|s| s.all_ready).unwrap_or(false);

    let cards = [
        (
            "1. AI 助手数据连接",
            mcp_ok,
            match status {
                None => "检测中...",
                Some(s) if s.mcp_configured && s.mcp_path_matches => "已就绪",
                Some(s) if s.mcp_configured => "路径需更新",
                _ => "未配置",
            }
            .to_string(),
            match status {
                None => "正在读取本机连接配置".into(),
                Some(s) if s.mcp_configured && s.mcp_path_matches => "已正确指向当前客户端程序，原有其他工具配置已自动保留。".into(),
                Some(s) if s.mcp_configured => "检测到客户端安装目录有变化，一键配置会自动更新连接路径。".into(),
                _ => "一键配置将自动建立客户端与 AI 助手之间的安全数据通道。".into(),
            },
        ),
        (
            "2. 选品与深度调研方案",
            skills_ok,
            match status {
                None => "检测中...",
                Some(s) if s.skills_installed && s.skills_up_to_date => "已是最新",
                Some(s) if s.skills_installed => "有新版本",
                _ => "未安装",
            }
            .to_string(),
            match status {
                None => "正在比对内置方案版本".into(),
                Some(s) if s.skills_installed && s.skills_up_to_date => "已同步最新 v2.1 每日选品与深度调研执行方案。".into(),
                Some(s) if s.skills_installed => "客户端内置方案已更新，点击一键配置即可无感升级。".into(),
                _ => "将自动安装每日选品与单品深度调研两套内置执行方案。".into(),
            },
        ),
        (
            "3. 自动定时任务",
            auto_ok,
            if status.is_none() { "检测中..." } else if auto_ok { "已创建 (2/2)" } else { "未创建" }.to_string(),
            match status {
                None => "正在检查定时任务模板".into(),
                Some(s) if auto_ok => format!(
                    "每日 {:02}:{:02} 选品{active_cat_sum} · 每 {} 分钟检查深度调研",
                    s.daily_hour, s.daily_minute, s.research_interval_minutes
                ),
                _ => "将自动生成「Ozon 每日选品」与「Ozon 深度调研轮询」两项任务。".into(),
            },
        ),
        (
            "4. 实时连通监测",
            last_ev.is_some(),
            if last_ev.is_some() { "已收到回调" } else { "待首次运行" }.to_string(),
            match &last_ev {
                Some(ev) => format!("最近收到数据回调：{}（运行正常）", ev.ts.chars().take(19).collect::<String>().replace('T', " ")),
                None => "在 Antigravity 中开启任务并运行一次后，此处会自动亮绿提示。".into(),
            },
        ),
    ];

    let mcp_json = view
        .ag_templates
        .as_ref()
        .map(|t| serde_json::to_string_pretty(&t.mcp_snippet).unwrap_or_default())
        .unwrap_or_default();
    let copy_json = mcp_json.clone();
    let cfg_dir = status.map(|s| s.config_dir.clone()).filter(|s| !s.is_empty());

    v_flex()
        .w_full()
        .max_w(px(700.))
        .mx_auto()
        .gap_5()
        // Header
        .child(
            h_flex().justify_between().items_start().gap_4()
                .child(
                    v_flex().gap_1()
                        .child(div().text_size(px(18.)).font_semibold().child("自动选品环境一键配置"))
                        .child(div().text_size(px(12.5)).text_color(pal.text_secondary).child(
                            "点击下方按钮即可自动完成 AI 助手连接、内置选品方案与自动定时任务配置，无需手动编辑配置文件。",
                        )),
                )
                .child(
                    h_flex().id("wiz-refresh").gap_1p5().items_center().px_3().py_1p5().rounded_xl()
                        .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_xs().text_color(pal.text_secondary).flex_shrink_0().cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_wizard_status(cx)))
                        .child(Icon::new(IconName::RefreshCw).size(px(13.)))
                        .child("重新检测"),
                ),
        )
        // Soft hint if config dir missing
        .when(status.map(|s| !s.config_dir_exists).unwrap_or(false), |el| {
            el.child(
                h_flex().rounded_2xl().p_4().gap_3().items_start().text_size(px(12.5))
                    .bg(pal.soft_tint(pal.accent_amber, 0.12)).border_1().border_color(pal.soft_tint(pal.accent_amber, 0.28))
                    .child(Icon::new(IconName::TriangleAlert).size(px(16.)).text_color(pal.accent_amber))
                    .child(
                        v_flex().flex_1().min_w_0().gap_0p5()
                            .child(div().font_semibold().child("暂未检测到本机 Antigravity 配置目录"))
                            .child(div().text_color(pal.text_secondary).child("您仍可以直接点击下方「一键自动配置」，客户端会提前在标准目录生成所需文件；安装并打开 Antigravity 后即可直接生效。")),
                    ),
            )
        })
        // 4 Live Health Status Cards (2x2)
        .child(
            v_flex().gap_3()
                .child(h_flex().gap_3().child(wiz_card(&cards[0], pal)).child(wiz_card(&cards[1], pal)))
                .child(h_flex().gap_3().child(wiz_card(&cards[2], pal)).child(wiz_card(&cards[3], pal))),
        )
        // Platform Credentials Pre-Check Strip
        .child(
            pal.card().px_4().py_3().flex_row().justify_between().items_center().flex_wrap().gap_3()
                .child(
                    h_flex().gap_2p5().items_center().flex_wrap().text_xs()
                        .child(div().font_semibold().text_color(pal.text_secondary).child("平台账号状态："))
                        .child(cred_chip("Seerfar", sf_ok, pal))
                        .child(cred_chip("店小秘", dxm_ok, pal))
                        .child(cred_chip("Google 云盘", gd_ok, pal)),
                )
                .when(!all_three, |el| {
                    el.child(
                        div().id("wiz-go-creds").text_xs().font_medium().text_color(pal.accent_blue).cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.store.update(cx, |s, cx| { s.settings_section = SettingsSection::Credentials; cx.notify(); });
                            }))
                            .child("前往补充账号 →"),
                    )
                }),
        )
        // Schedule Picker + Primary One-Click Setup Card
        .child(
            pal.card().p_5().gap_4()
                .child(
                    h_flex().justify_between().items_center()
                        .child(h_flex().gap_2().items_center().text_size(px(14.)).font_semibold()
                            .child(Icon::new(IconName::Clock).size(px(15.)).text_color(pal.accent_blue))
                            .child("自动运行时间设置"))
                        .child(div().px_2p5().py_0p5().rounded_full().bg(pal.pill_bg).text_size(px(11.5)).text_color(pal.text_secondary).child(format!(
                            "默认模型：{}",
                            view.ag_templates.as_ref().map(|t| t.model_label.as_str()).unwrap_or("Gemini 4 neon HIGH")
                        ))),
                )
                .child(
                    h_flex().w_full().gap_3()
                        .child(v_flex().flex_1().min_w_0().gap_1p5().child(div().text_xs().text_color(pal.text_secondary).child("每天自动选品时间（时 : 分）"))
                            .child(h_flex().gap_1p5().child(div().flex_1().min_w_0().child(Input::new(&view.daily_hour_in))).child(div().flex_1().min_w_0().child(Input::new(&view.daily_min_in)))))
                        .child(v_flex().flex_1().min_w_0().gap_1p5().child(div().text_xs().text_color(pal.text_secondary).child("深度调研自动检查频率（分）"))
                            .child(Input::new(&view.research_interval_in)))
                        .child(v_flex().flex_1().min_w_0().gap_1p5().child(div().text_xs().text_color(pal.text_secondary).child("执行时区"))
                            .child(div().px_3().py_2().rounded_xl().bg(pal.pill_bg).text_size(px(13.)).child(view.draft.timezone.clone()))),
                )
                .child(
                    h_flex().gap_3().pt_1().flex_wrap()
                        .child(
                            h_flex().id("ag-one-click").gap_2().items_center().px_5().py_2p5().rounded_xl()
                                .bg(pal.accent_emerald).text_color(rgb(0xffffff)).text_size(px(13.5)).font_semibold().cursor_pointer()
                                .hover(|s| s.opacity(0.88))
                                .on_click(cx.listener(|this, _, _, cx| this.run_one_click_setup(cx)))
                                .child(Icon::new(IconName::Sparkles).size(px(15.)))
                                .child(if view.wizard_busy {
                                    "正在自动写入配置..."
                                } else if all_ready {
                                    "一键更新配置与运行时间"
                                } else {
                                    "一键自动配置（连接 + 选品方案 + 定时任务）"
                                }),
                        )
                        .when_some(cfg_dir.clone(), |el, dir| {
                            el.child(
                                h_flex().id("wiz-open-dir").gap_1p5().items_center().px_3p5().py_2p5().rounded_xl()
                                    .bg(pal.pill_bg).border_1().border_color(pal.border_subtle).text_size(px(12.5)).text_color(pal.text_secondary).cursor_pointer()
                                    .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                                    .on_click(move |_, _, _| { let _ = open_local_path(&dir); })
                                    .child(Icon::new(IconName::FolderOpen).size(px(14.)))
                                    .child("打开配置目录"),
                            )
                        }),
                ),
        )
        // Plain-Language Final Step Reminder
        .when(view.setup_just_completed || all_ready, |el| {
            el.child(
                h_flex().rounded_2xl().p_4().gap_3().items_start()
                    .bg(pal.soft_tint(pal.accent_emerald, 0.10)).border_1().border_color(pal.soft_tint(pal.accent_emerald, 0.28))
                    .child(Icon::new(IconName::CircleCheck).size(px(18.)).text_color(pal.accent_emerald))
                    .child(
                        v_flex().flex_1().min_w_0().gap_1p5().text_size(px(12.5))
                            .child(div().font_semibold().child(if view.setup_just_completed {
                                "全部自动配置已写入成功！只需最后 2 个小动作即可开始每天自动选品："
                            } else {
                                "本地自动配置已就绪，请确认已在 Antigravity 中开启任务开关："
                            }))
                            .child(div().text_color(pal.text_secondary).child("1. 若 Antigravity 当前正在运行，请刷新或重启一次，以加载最新的数据连接。"))
                            .child(div().text_color(pal.text_secondary).child("2. 打开 Antigravity 左侧的 定时任务（Automations），找到「Ozon 每日选品」和「Ozon 深度调研轮询」，将右侧开关拨至开启状态即可。")),
                    ),
            )
        })
        // Collapsible Advanced Details
        .child(
            pal.card().overflow_hidden()
                .child(
                    h_flex().id("wiz-toggle-adv").px_4().py_3().justify_between().items_center().text_size(px(12.5)).font_medium().text_color(pal.text_secondary).cursor_pointer()
                        .hover({ let h = pal.pill_hover; move |s| s.bg(h) })
                        .on_click(cx.listener(|this, _, _, cx| { this.show_advanced_details = !this.show_advanced_details; cx.notify(); }))
                        .child("高级 · 分项操作与技术详情（普通运营无需关注）")
                        .child(Icon::new(if view.show_advanced_details { IconName::ChevronDown } else { IconName::ChevronRight }).size(px(15.))),
                )
                .when(view.show_advanced_details, |el| {
                    el.child(
                        v_flex().px_4().pb_4().pt_3().border_t_1().border_color(pal.border_subtle).gap_3().text_xs()
                            .child(
                                h_flex().gap_2().flex_wrap()
                                    .child(adv_btn("ag-write-mcp", "仅写入 MCP 连接", pal, cx.listener(|this, _, _, cx| this.apply_mcp_only(cx))))
                                    .child(adv_btn("ag-export-skills", "仅同步 2 套内置 Skill", pal, cx.listener(|this, _, _, cx| this.export_skills_only(cx))))
                                    .child(adv_btn("ag-write-auto", "仅写入定时任务", pal, cx.listener(|this, _, _, cx| this.write_automations_only(cx))))
                                    .child(adv_btn("copy-mcp-json", "复制 MCP 片段", pal, cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(copy_json.clone()));
                                        this.store.update(cx, |s, cx| { s.show_toast("已复制 MCP 配置片段", false, false); cx.notify(); });
                                    }))),
                            )
                            .child(
                                v_flex().gap_1().text_color(pal.text_muted)
                                    .child(format!("配置目录：{}", cfg_dir.as_deref().unwrap_or("~/.gemini/config")))
                                    .child(format!("当前程序桥接路径：{}", status.map(|s| s.expected_bridge_path.as_str()).unwrap_or("—"))),
                            )
                            .child(div().rounded_xl().p_3().bg(pal.solid_bg).border_1().border_color(pal.border_subtle).text_size(px(11.)).child(mcp_json)),
                    )
                }),
        )
}

pub fn render_audit_section(
    view: &SettingsView,
    pal: &Palette,
    cx: &mut Context<SettingsView>,
) -> Div {
    v_flex()
        .w_full()
        .max_w(px(740.))
        .mx_auto()
        .gap_4()
        .child(
            h_flex().justify_between().items_center().flex_wrap().gap_2()
                .child(div().text_size(px(18.)).font_semibold().child("高级 · 自动化调用记录"))
                .child(h_flex().gap_1p5().flex_wrap().children(AUDIT_FILTERS.into_iter().map(|(val, lbl)| {
                    let active = view.audit_filter == val;
                    let val_s = val.to_string();
                    div()
                        .id(SharedString::from(format!("aud-f-{val}")))
                        .px_2p5().py_1().rounded_lg().text_xs().cursor_pointer()
                        .bg(if active { pal.pill_active } else { pal.pill_bg })
                        .text_color(if active { pal.text_primary } else { pal.text_secondary })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.audit_filter = val_s.clone();
                            this.load_audit_logs(cx);
                        }))
                        .child(lbl)
                }))),
        )
        .child(
            pal.card().p_3().gap_1p5().children(if view.audit_logs.is_empty() {
                vec![div().py_8().flex().justify_center().text_size(px(13.)).text_color(pal.text_muted).child("暂无审计记录。").into_any_element()]
            } else {
                view.audit_logs.iter().take(100).map(|a| {
                    let res_col = match a.result.as_str() {
                        "ok" => pal.accent_emerald,
                        "denied" => pal.accent_red,
                        _ => pal.accent_amber,
                    };
                    let detail = format!(
                        "{}{}",
                        a.target.as_deref().map(|t| format!("[{t}] ")).unwrap_or_default(),
                        a.detail.as_deref().unwrap_or(&a.caller)
                    );
                    h_flex().gap_2().items_center().px_3().py_2().rounded_lg().bg(pal.pill_bg).text_xs()
                        .child(div().w(px(136.)).text_color(pal.text_muted).child(a.ts.chars().take(19).collect::<String>().replace('T', " ")))
                        .child(div().w(px(145.)).font_medium().truncate().child(a.tool_name.clone()))
                        .child(div().w(px(64.)).font_medium().text_color(res_col).child(a.result.clone()))
                        .child(div().flex_1().min_w_0().text_color(pal.text_secondary).truncate().child(detail))
                        .into_any_element()
                }).collect()
            }),
        )
}

fn wiz_card(card: &(&'static str, bool, String, String), pal: &Palette) -> Div {
    let (title, ok, badge, desc) = card;
    let col = if *ok { pal.accent_emerald } else { pal.accent_amber };
    pal.card()
        .flex_1()
        .min_w_0()
        .p_4()
        .gap_1p5()
        .border_color(if *ok { pal.soft_tint(pal.accent_emerald, 0.28) } else { pal.border_subtle })
        .child(
            h_flex().justify_between().items_center().gap_2()
                .child(div().text_size(px(13.)).font_semibold().child(*title))
                .child(pal.badge(col, format!("{}{badge}", if *ok { "✓ " } else { "• " }))),
        )
        .child(div().text_size(px(11.5)).text_color(pal.text_secondary).child(desc.clone()))
}

fn cred_chip(label: &'static str, ok: bool, pal: &Palette) -> Div {
    div()
        .px_2().py_0p5().rounded_full().text_size(px(11.5)).font_medium()
        .bg(if ok { pal.soft_tint(pal.accent_emerald, 0.12) } else { pal.pill_bg })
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
        .px_3().py_1p5().rounded_lg().bg(pal.pill_bg).border_1().border_color(pal.border_subtle)
        .text_xs().cursor_pointer().hover(move |s| s.bg(h))
        .on_click(on_click)
        .child(label)
}
