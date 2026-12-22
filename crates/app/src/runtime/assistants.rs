use super::background::AppRuntime;
use super::bundled_skills::skills_source;
use ozon_sel_core::error::{CoreError, CoreResult};
use ozon_sel_core::integrations::{
    inspect_for, install_for, Assistant, AutomationScheduleConfig, InstallPart, SetupStatus,
};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
pub struct AssistantOverview {
    pub active: Assistant,
    pub profiles: BTreeMap<Assistant, SetupStatus>,
    pub last_contact: Option<String>,
    pub has_schedule: bool,
}

impl AssistantOverview {
    pub fn current(&self) -> &SetupStatus {
        &self.profiles[&self.active]
    }

    pub fn configured(&self) -> bool {
        self.current().attention().is_none() && (!self.active.is_workbuddy() || self.has_schedule)
    }

    pub fn setup_reminder(&self) -> Option<&'static str> {
        self.current().attention().or_else(|| {
            (self.active.is_workbuddy() && self.last_contact.is_none())
                .then_some("尚未收到 WorkBuddy 调用，请确认已信任连接器并发送任务指令")
        })
    }

    pub fn daily_time(&self) -> String {
        let cfg = &self.current().schedule;
        format!("{:02}:{:02}", cfg.daily_hour, cfg.daily_minute)
    }

    pub fn research_frequency(&self) -> String {
        match self.current().schedule.research_interval_minutes {
            60 => "每小时".into(),
            n => format!("每 {n} 分钟"),
        }
    }
}

pub async fn inspect_assistants(rt: Arc<AppRuntime>) -> CoreResult<AssistantOverview> {
    let prefs = rt.service.assistant_preferences().await?;
    let active = prefs.active;
    let last_contact = rt.service.last_assistant_contact(active).await?;
    let has_schedule = prefs.schedules.contains_key(&active);
    let timezone = rt.service.get_settings().await?.timezone;
    let session = rt.service.session().clone();
    session
        .blocking(move || {
            let mut profiles = BTreeMap::new();
            for assistant in Assistant::ALL {
                let mut cfg = prefs.schedule_for(assistant);
                if !prefs.schedules.contains_key(&assistant) {
                    cfg.timezone.clone_from(&timezone);
                }
                let mut profile = inspect_for(
                    assistant,
                    &assistant.config_dir()?,
                    &rt.bridge_binary_path,
                    skills_source(&rt.bundled_skills_dir),
                    cfg,
                    Some(rt.connectors.id(assistant)),
                );
                profile.mcp_matches &= rt.connectors.enabled(assistant);
                profiles.insert(assistant, profile);
            }
            Ok(AssistantOverview {
                active,
                profiles,
                last_contact,
                has_schedule,
            })
        })
        .await
}

pub async fn configure(
    rt: Arc<AppRuntime>,
    assistant: Assistant,
    schedule: AutomationScheduleConfig,
    part: InstallPart,
) -> CoreResult<AssistantOverview> {
    let runtime = rt.clone();
    let cfg = schedule.clone();
    let write_files = move || {
        if part == InstallPart::AntigravityTasks && !runtime.connectors.enabled(assistant) {
            return Err(CoreError::Conflict("请先配置当前账号的助手连接".into()));
        }
        install_for(
            assistant,
            &assistant.config_dir()?,
            &runtime.bridge_binary_path,
            skills_source(&runtime.bundled_skills_dir),
            cfg,
            part,
            Some(runtime.connectors.id(assistant)),
        )?;
        if matches!(part, InstallPart::All | InstallPart::Connection) {
            runtime.connectors.enable(assistant)?;
        }
        Ok(())
    };
    if part == InstallPart::All || part == InstallPart::AntigravityTasks {
        if part == InstallPart::AntigravityTasks
            && rt.service.assistant_preferences().await?.active != assistant
        {
            return Err(CoreError::Conflict("请先切换到 Antigravity".into()));
        }
        rt.service
            .configure_assistant(assistant, schedule, write_files)
            .await?;
    } else {
        rt.service.ensure_writable()?;
        rt.service.session().blocking(write_files).await?;
    }
    inspect_assistants(rt).await
}

pub fn open_workbuddy(assistant: Assistant) -> anyhow::Result<()> {
    // The OS resolves the registered desktop launcher even with a custom installation path.
    let url = match assistant {
        Assistant::WorkBuddyCn => "workbuddy://home",
        Assistant::WorkBuddyIntl => "workbuddy-ai://home",
        Assistant::Antigravity => anyhow::bail!("请选择 WorkBuddy 版本"),
    };
    super::platform::open_external_url(url)
}
