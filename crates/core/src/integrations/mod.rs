//! Desktop assistants share the same local MCP server and embedded selection skills.
mod connection;
mod connectors;
pub(crate) mod files;
mod setup;
mod workbuddy;

use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(crate) use connection::{inspect_connection, prepare_connection};
pub use connection::{bound_entry, server_entry, write_connection};
pub use connectors::{ConnectorId, Connectors};
pub use setup::{inspect, inspect_for, install, install_for, InstallPart, SetupStatus};
pub use workbuddy::{bound_task_instructions, task_instructions};

pub use crate::antigravity_skills::{
    export_skills_from_source, inspect_skills_against_source, BundledSkillsSource, EmbeddedSkillFile,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfigWriteResult {
    pub config_path: String,
    pub backup_path: Option<String>,
    pub generated_snippet: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillExportResult {
    pub target_dir: String,
    pub exported_skills: Vec<String>,
    pub files_copied: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationScheduleConfig {
    pub daily_hour: u8,
    pub daily_minute: u8,
    pub research_interval_minutes: u8,
    pub timezone: String,
}

impl Default for AutomationScheduleConfig {
    fn default() -> Self {
        Self {
            daily_hour: 7,
            daily_minute: 30,
            research_interval_minutes: 10,
            timezone: DEFAULT_TIMEZONE.to_string(),
        }
    }
}

pub const DEFAULT_TIMEZONE: &str = "Asia/Shanghai";
pub const SKILL_NAMES: [&str; 2] = ["seerfar-ozon-product-selection", "ozon-deep-research"];

pub(crate) fn validate_schedule_config(
    cfg: &AutomationScheduleConfig,
) -> CoreResult<AutomationScheduleConfig> {
    if cfg.daily_hour > 23 {
        return Err(CoreError::Validation(
            "每日选品小时数必须在 0–23 之间".to_string(),
        ));
    }
    if cfg.daily_minute > 59 {
        return Err(CoreError::Validation(
            "每日选品分钟数必须在 0–59 之间".to_string(),
        ));
    }
    if !matches!(cfg.research_interval_minutes, 5 | 10 | 15 | 20 | 30 | 60) {
        return Err(CoreError::Validation(
            "深度调研轮询间隔仅支持 5 / 10 / 15 / 20 / 30 / 60 分钟".to_string(),
        ));
    }
    let tz = cfg.timezone.trim();
    if tz.is_empty()
        || !tz
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b))
        || jiff::tz::TimeZone::get(tz).is_err()
    {
        return Err(CoreError::Validation(
            "时区格式无效，请使用标准 IANA 时区（例如 Asia/Shanghai）".to_string(),
        ));
    }
    Ok(AutomationScheduleConfig {
        daily_hour: cfg.daily_hour,
        daily_minute: cfg.daily_minute,
        research_interval_minutes: cfg.research_interval_minutes,
        timezone: tz.to_string(),
    })
}

pub const WORKBUDDY_BATCH_LIMIT: u8 = 5;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Assistant {
    #[default]
    #[serde(rename = "antigravity")]
    Antigravity,
    #[serde(rename = "workbuddy-cn")]
    WorkBuddyCn,
    #[serde(rename = "workbuddy-intl")]
    WorkBuddyIntl,
}

impl Assistant {
    pub const ALL: [Self; 3] = [Self::Antigravity, Self::WorkBuddyCn, Self::WorkBuddyIntl];

    pub fn id(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::WorkBuddyCn => "workbuddy-cn",
            Self::WorkBuddyIntl => "workbuddy-intl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Antigravity => "Antigravity",
            Self::WorkBuddyCn => "WorkBuddy 国内版",
            Self::WorkBuddyIntl => "WorkBuddy 国际版",
        }
    }

    pub fn is_workbuddy(self) -> bool {
        self != Self::Antigravity
    }

    pub fn config_dir_in(self, home: &Path) -> PathBuf {
        match self {
            Self::Antigravity => home.join(".gemini").join("config"),
            Self::WorkBuddyCn => home.join(".workbuddy"),
            Self::WorkBuddyIntl => home.join(".workbuddy-ai"),
        }
    }

    pub fn config_dir(self) -> CoreResult<PathBuf> {
        directories::UserDirs::new()
            .map(|dirs| self.config_dir_in(dirs.home_dir()))
            .ok_or_else(|| CoreError::NotFound("无法定位用户主目录".into()))
    }

    pub fn mcp_file(self) -> &'static str {
        if self.is_workbuddy() {
            "mcp.json"
        } else {
            "mcp_config.json"
        }
    }

    pub fn stdio_caller(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity-stdio",
            Self::WorkBuddyCn => "workbuddy-cn-stdio",
            Self::WorkBuddyIntl => "workbuddy-intl-stdio",
        }
    }

    pub fn from_caller(caller: &str) -> Option<Self> {
        match caller {
            "antigravity-http" => Some(Self::Antigravity),
            _ => Self::ALL.into_iter().find(|a| a.stdio_caller() == caller),
        }
    }

    pub fn schedule(self, mut cfg: AutomationScheduleConfig) -> CoreResult<AutomationScheduleConfig> {
        if self.is_workbuddy() {
            cfg.research_interval_minutes = 60;
        }
        validate_schedule_config(&cfg)
    }
}

/// Independent of the settings form so an unsaved draft cannot undo a switch.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct AssistantPreferences {
    pub active: Assistant,
    pub schedules: std::collections::BTreeMap<Assistant, AutomationScheduleConfig>,
}

impl AssistantPreferences {
    pub fn selection_timezone<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.schedules
            .get(&self.active)
            .map(|s| s.timezone.as_str())
            .unwrap_or(fallback)
    }

    pub fn schedule_for(&self, assistant: Assistant) -> AutomationScheduleConfig {
        let mut schedule = self.schedules.get(&assistant).cloned().unwrap_or_default();
        if assistant.is_workbuddy() {
            schedule.research_interval_minutes = 60;
        }
        schedule
    }
}
