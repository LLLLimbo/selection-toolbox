use super::SettingsView;
use crate::runtime::assistants::{
    configure, inspect_assistants, open_workbuddy, AssistantOverview,
};
use crate::runtime::background::GlobalRuntime;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::store::refresh_store;
use gpui_kit::*;
use ozon_sel_core::error::{CoreError, CoreResult};
use ozon_sel_core::integrations::{
    bound_task_instructions, Assistant, AutomationScheduleConfig, InstallPart,
};

fn setup_error(error: CoreError) -> String {
    match error {
        CoreError::Validation(message)
        | CoreError::Conflict(message)
        | CoreError::NotFound(message) => message,
        CoreError::ReadOnly(_) => "当前为只读模式，请切换到本机操作后再配置。".into(),
        CoreError::Io(_) => "无法读写助手配置。请在「高级选项」中检查配置目录及文件权限。".into(),
        CoreError::Database(_) | CoreError::Serde(_) => {
            "无法读写选品助手设置，请检查本地数据后重新检测。".into()
        }
        _ => "配置未完成，请重新检测后重试。".into(),
    }
}

impl SettingsView {
    pub fn open_wizard(&mut self, status: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll.set_offset(Point::default());
        self.store.update(cx, |s, cx| {
            s.open_wizard();
            cx.notify();
        });
        if status {
            if let Some(active) = self.store.read(cx).assistants.as_ref().map(|a| a.active) {
                self.select_assistant(active, cx);
            }
            self.status_anchor.scroll_to(window, cx);
        }
        self.refresh_wizard_status(cx);
    }

    pub fn select_assistant(&mut self, assistant: Assistant, cx: &mut Context<Self>) {
        if self.wizard_busy || self.wizard_selection == Some(assistant) {
            return;
        }
        self.wizard_selection = Some(assistant);
        self.wizard_message = None;
        self.show_advanced_details = false;
        cx.notify();
    }

    pub(super) fn sync_wizard_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(all) = &self.store.read(cx).assistants else {
            return;
        };
        let selected = *self.wizard_selection.get_or_insert(all.active);
        let cfg = all.profiles[&selected].schedule.clone();
        if self
            .wizard_loaded
            .as_ref()
            .is_some_and(|(a, old)| *a == selected && *old == cfg)
        {
            return;
        }
        self.daily_hour_in.update(cx, |i, cx| {
            i.set_value(format!("{:02}", cfg.daily_hour), window, cx)
        });
        self.daily_min_in.update(cx, |i, cx| {
            i.set_value(format!("{:02}", cfg.daily_minute), window, cx)
        });
        self.research_interval_in.update(cx, |i, cx| {
            i.set_value(cfg.research_interval_minutes.to_string(), window, cx)
        });
        self.wizard_loaded = Some((selected, cfg));
    }

    fn schedule_cfg(&self, assistant: Assistant, cx: &App) -> CoreResult<AutomationScheduleConfig> {
        let number = |value: &str, field: &str| {
            value
                .trim()
                .parse::<u8>()
                .map_err(|_| CoreError::Validation(format!("请填写有效的{field}")))
        };
        let cfg = AutomationScheduleConfig {
            daily_hour: number(&self.daily_hour_in.read(cx).value(), "选品小时")?,
            daily_minute: number(&self.daily_min_in.read(cx).value(), "选品分钟")?,
            research_interval_minutes: if assistant.is_workbuddy() {
                60
            } else {
                number(&self.research_interval_in.read(cx).value(), "调研间隔")?
            },
            timezone: self
                .wizard_loaded
                .as_ref()
                .map(|(_, cfg)| cfg.timezone.clone())
                .unwrap_or_else(|| self.draft.timezone.clone()),
        };
        assistant.schedule(cfg)
    }

    pub fn refresh_wizard_status(&mut self, cx: &mut Context<Self>) {
        if self.wizard_busy {
            return;
        }
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        self.wizard_busy = true;
        self.store.update(cx, |s, cx| {
            s.checking_assistants = true;
            cx.notify();
        });
        let rx = cx
            .global::<TokioBridge>()
            .spawn_for_ui(inspect_assistants(rt));
        cx.spawn(async move |this, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err(CoreError::Internal("检测中断".into())));
            let _ = this.update(cx, |view, cx| view.finish_setup(result, None, cx));
        })
        .detach();
        cx.notify();
    }

    pub fn run_setup(&mut self, part: InstallPart, cx: &mut Context<Self>) {
        if self.wizard_busy {
            return;
        }
        let Some(assistant) = self.wizard_selection else {
            return;
        };
        let cfg = match part {
            InstallPart::Skills | InstallPart::Connection => AutomationScheduleConfig::default(),
            _ => match self.schedule_cfg(assistant, cx) {
                Ok(cfg) => cfg,
                Err(e) => {
                    self.wizard_message = Some((true, setup_error(e)));
                    cx.notify();
                    return;
                }
            },
        };
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        self.wizard_busy = true;
        self.wizard_message = None;
        self.store.update(cx, |s, cx| {
            s.checking_assistants = true;
            cx.notify();
        });
        let rx = cx
            .global::<TokioBridge>()
            .spawn_for_ui(configure(rt, assistant, cfg, part));
        cx.spawn(async move |this, cx| {
            let result = rx
                .await
                .unwrap_or_else(|_| Err(CoreError::Internal("配置中断".into())));
            let _ = this.update(cx, |view, cx| view.finish_setup(result, Some(part), cx));
        })
        .detach();
        cx.notify();
    }

    fn finish_setup(
        &mut self,
        result: CoreResult<AssistantOverview>,
        part: Option<InstallPart>,
        cx: &mut Context<Self>,
    ) {
        self.wizard_busy = false;
        match result {
            Ok(mut all) => {
                let active = all.active;
                let previous = self.store.read(cx).assistants.as_ref().map(|a| a.active);
                self.store.update(cx, |s, cx| {
                    s.checking_assistants = false;
                    if matches!(part, Some(InstallPart::All | InstallPart::Connection | InstallPart::AntigravityTasks)) {
                        s.can_import = false;
                    }
                    if previous != Some(active) {
                        s.setup_banner_dismissed = false;
                        if previous.is_some() {
                            s.health = None;
                        }
                    } else if let Some(old) = &s.assistants {
                        all.last_contact = all.last_contact.max(old.last_contact.clone());
                    }
                    s.assistants = Some(all);
                    cx.notify();
                });
                self.wizard_message = match part {
                    Some(InstallPart::All) if active.is_workbuddy() => None,
                    Some(InstallPart::All | InstallPart::AntigravityTasks) => Some((
                        false,
                        "已写入 Antigravity 定时任务，请确认两项任务均已开启。".into(),
                    )),
                    Some(InstallPart::Connection) => Some((false, "MCP 连接配置已写入。".into())),
                    Some(InstallPart::Skills) => Some((false, "两套技能已同步。".into())),
                    None => None,
                };
                if part == Some(InstallPart::All) && active.is_workbuddy() {
                    self.copy_instructions(true, cx);
                }
                if part.is_some() || previous.is_some_and(|p| p != active) {
                    refresh_store(self.store.clone(), cx);
                }
            }
            Err(e) => {
                self.store.update(cx, |s, cx| {
                    s.checking_assistants = false;
                    if part.is_none() {
                        s.assistants = None;
                    }
                    cx.notify();
                });
                self.wizard_message = Some((true, setup_error(e)));
            }
        }
        cx.notify();
    }

    pub fn copy_mcp(&mut self, assistant: Assistant, snippet: String, cx: &mut Context<Self>) {
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        if self.wizard_busy || !snippet.contains(&rt.connectors.id(assistant).name()) {
            return;
        }
        self.wizard_busy = true;
        let rx = cx.global::<TokioBridge>().spawn_for_ui(async move {
            rt.service.ensure_writable()?;
            let links = rt.connectors.clone();
            rt.service
                .session()
                .blocking(move || links.enable(assistant))
                .await
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.wizard_busy = false;
                view.wizard_message = Some(match result {
                    Ok(()) => {
                        view.store.update(cx, |s, cx| {
                            s.can_import = false;
                            cx.notify();
                        });
                        cx.write_to_clipboard(ClipboardItem::new_string(snippet));
                        (false, "已复制当前账号的 MCP 配置片段。".into())
                    }
                    Err(err) => (true, setup_error(err)),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn copy_instructions(&mut self, launch: bool, cx: &mut Context<Self>) {
        if self.wizard_busy {
            return;
        }
        let Some(all) = &self.store.read(cx).assistants else {
            return;
        };
        let profile = all.current();
        let assistant = all.active;
        if self.wizard_selection != Some(assistant) || !assistant.is_workbuddy() {
            return;
        }
        if self.schedule_cfg(assistant, cx).ok().as_ref() != Some(&profile.schedule) {
            self.wizard_message = Some((true, "运行时间已编辑，请先点击「更新配置」。".into()));
            cx.notify();
            return;
        }
        let Some(rt) = GlobalRuntime::active(cx) else {
            return;
        };
        let link = rt.connectors.id(assistant);
        if !profile.mcp_matches
            || !rt.connectors.enabled(assistant)
            || profile.connection_name != link.name()
        {
            self.wizard_message = Some((true, "请先配置当前账号的助手连接。".into()));
            cx.notify();
            return;
        }
        match bound_task_instructions(assistant, &profile.schedule, link) {
            Ok(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                let label = assistant.label();
                self.wizard_message = Some((
                    false,
                    format!("任务指令已复制。请在 {label} 的新对话中粘贴并发送一次。"),
                ));
                if launch && profile.detected {
                    let rx = cx
                        .global::<TokioBridge>()
                        .spawn_for_ui(async move { open_workbuddy(assistant) });
                    cx.spawn(async move |this, cx| {
                        if !matches!(rx.await, Ok(Ok(()))) {
                            let _ = this.update(cx, |v, cx| {
                                if v.wizard_selection == Some(assistant) {
                                    v.wizard_message = Some((
                                        true,
                                        format!("指令已复制，请手动打开 {label}，粘贴并发送。"),
                                    ));
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            Err(e) => self.wizard_message = Some((true, setup_error(e))),
        }
        cx.notify();
    }
}
