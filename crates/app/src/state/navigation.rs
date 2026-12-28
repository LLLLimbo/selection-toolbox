use gpui_kit::assets::IconName;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum NavTab {
    Market,
    #[default]
    Explore,
    Research,
    History,
    Pools,
    Settings,
}

impl NavTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Market => "市场大盘",
            Self::Explore => "选品候选池",
            Self::Research => "深度调研",
            Self::History => "历史报告",
            Self::Pools => "选品池",
            Self::Settings => "系统设置",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Economics,
    Credentials,
    Wizard,
    Cloud,
    Audit,
}

impl SettingsSection {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Economics,
        Self::Credentials,
        Self::Wizard,
        Self::Cloud,
        Self::Audit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "常规与推荐",
            Self::Economics => "费率与测算",
            Self::Credentials => "平台账号连接",
            Self::Wizard => "自动选品任务",
            Self::Cloud => "云端备份与恢复",
            Self::Audit => "高级 · 自动化记录",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::General => IconName::SlidersHorizontal,
            Self::Economics => IconName::Calculator,
            Self::Credentials => IconName::KeyRound,
            Self::Wizard => IconName::WandSparkles,
            Self::Cloud => IconName::Cloud,
            Self::Audit => IconName::ScrollText,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PoolTab {
    #[default]
    Candidate,
    Watch,
    Developed,
    Passed,
}
