use super::connection::prepare_connection;
use super::files::FilePlan;
use super::{
    inspect_connection, inspect_skills_against_source, server_entry, Assistant, AutomationScheduleConfig,
    BundledSkillsSource,
};
use crate::antigravity::{inspect_antigravity_setup_with_source, prepare_automations};
use crate::antigravity_skills::prepare_skills;
use crate::error::{CoreError, CoreResult};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallPart {
    All,
    Connection,
    Skills,
    AntigravityTasks,
}

/// A file inspection cannot prove that an external scheduler is enabled.
#[derive(Debug, Clone)]
pub struct SetupStatus {
    pub assistant: Assistant,
    pub config_dir: PathBuf,
    pub detected: bool,
    pub bridge_available: bool,
    pub snippet: Value,
    pub mcp_configured: bool,
    pub mcp_matches: bool,
    pub skills_installed: bool,
    pub skills_up_to_date: bool,
    pub schedule: AutomationScheduleConfig,
    pub task_files: Option<u8>,
}

impl SetupStatus {
    pub fn attention(&self) -> Option<&'static str> {
        if !self.bridge_available {
            Some("未找到 MCP 桥接程序，请检查安装目录")
        } else if !self.mcp_matches {
            Some("需要配置 AI 助手连接")
        } else if !self.skills_up_to_date {
            Some("需要同步选品与深度调研技能")
        } else if self.task_files.is_some_and(|n| n < 2) {
            Some("需要生成定时任务")
        } else {
            None
        }
    }
}

pub fn inspect(
    assistant: Assistant,
    dir: &Path,
    bridge: &Path,
    source: BundledSkillsSource<'_>,
    mut schedule: AutomationScheduleConfig,
) -> SetupStatus {
    let detected = if assistant.is_workbuddy() {
        dir.join("last-launch.json").is_file() || dir.join("app").is_dir()
    } else {
        dir.is_dir()
    };
    let (mcp_configured, mcp_matches, skills_installed, skills_up_to_date, task_files) =
        if assistant.is_workbuddy() {
            schedule.research_interval_minutes = 60;
            let (command, matches) = inspect_connection(&dir.join(assistant.mcp_file()), assistant, bridge);
            let (_, installed, current) = inspect_skills_against_source(&dir.join("skills"), source);
            (command.is_some(), matches, installed, current, None)
        } else {
            let ag = inspect_antigravity_setup_with_source(dir, bridge, source);
            if ag.daily_automation_installed {
                schedule.daily_hour = ag.daily_hour;
                schedule.daily_minute = ag.daily_minute;
                schedule.timezone = ag.timezone;
            }
            if ag.research_automation_installed {
                schedule.research_interval_minutes = ag.research_interval_minutes;
            }
            let count = u8::from(ag.daily_automation_installed) + u8::from(ag.research_automation_installed);
            (
                ag.mcp_configured,
                ag.mcp_path_matches,
                ag.skills_installed,
                ag.skills_up_to_date,
                Some(count),
            )
        };
    SetupStatus {
        assistant,
        config_dir: dir.to_owned(),
        detected,
        bridge_available: bridge.is_file(),
        snippet: json!({"mcpServers": {"ozon-selection": server_entry(assistant, bridge)}}),
        mcp_configured,
        mcp_matches,
        skills_installed,
        skills_up_to_date,
        schedule,
        task_files,
    }
}

/// Only Antigravity uses sidecar files. WorkBuddy receives its schedule via the conversation UI.
pub fn install(
    assistant: Assistant,
    dir: &Path,
    bridge: &Path,
    source: BundledSkillsSource<'_>,
    schedule: AutomationScheduleConfig,
    part: InstallPart,
) -> CoreResult<SetupStatus> {
    let schedule = assistant.schedule(schedule)?;
    if dir.is_symlink() {
        return Err(CoreError::Conflict(format!(
            "{} 是符号链接，请核对助手目录并手动配置",
            dir.display()
        )));
    }
    if assistant.is_workbuddy() && part == InstallPart::AntigravityTasks {
        return Err(CoreError::Validation("请在 WorkBuddy 中发送任务配置指令".into()));
    }
    let mut plan = FilePlan::default();
    if matches!(part, InstallPart::All | InstallPart::Connection) {
        if !bridge.is_file() || !bridge.is_absolute() {
            return Err(CoreError::NotFound(format!(
                "找不到 MCP 桥接程序 {}",
                bridge.display()
            )));
        }
        prepare_connection(&mut plan, &dir.join(assistant.mcp_file()), assistant, bridge)?;
    }
    if matches!(part, InstallPart::All | InstallPart::Skills) {
        prepare_skills(&mut plan, source, &dir.join("skills"))?;
    }
    if !assistant.is_workbuddy() && matches!(part, InstallPart::All | InstallPart::AntigravityTasks) {
        prepare_automations(&mut plan, &dir.join("sidecars"), &schedule)?;
    }
    plan.commit()?;
    let status = inspect(assistant, dir, bridge, source, schedule);
    if part == InstallPart::All {
        if let Some(reason) = status.attention() {
            return Err(CoreError::Conflict(reason.into()));
        }
    }
    Ok(status)
}
