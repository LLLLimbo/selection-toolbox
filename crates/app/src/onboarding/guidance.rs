use crate::state::store::AppStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Import,
    Today,
    Funnel,
    Report,
    RetryQueue,
    RetryAssistant,
    Seerfar,
    Configure,
    Status,
}

impl Target {
    pub fn label(self) -> &'static str {
        match self {
            Self::Import => "查看旧版数据选项",
            Self::Today => "查看今日选品",
            Self::Funnel => "查看筛选过程",
            Self::Report => "查看历史报告",
            Self::RetryQueue | Self::RetryAssistant => "重新检测",
            Self::Seerfar => "连接 Seerfar",
            Self::Configure => "配置自动选品任务",
            Self::Status => "查看任务状态",
        }
    }
}

pub struct Guidance {
    pub title: &'static str,
    pub message: String,
    pub target: Option<Target>,
}

fn tip(title: &'static str, message: impl Into<String>, target: Option<Target>) -> Guidance {
    Guidance {
        title,
        message: message.into(),
        target,
    }
}

// Read the latest snapshot on every render. A recommendation may arrive mid-tutorial.
pub fn guidance(store: &AppStore) -> Guidance {
    use Target::*;
    if !store.writable() {
        return tip(
            "等待今日选品推荐",
            "请先查看顶部的云盘提示。你可以随时查看新手教程。",
            None,
        );
    }
    if store.can_import {
        return tip(
            "本机有未导入的旧版数据",
            "如需导入旧数据，请先导入，再保存平台账号或配置助手。",
            Some(Import),
        );
    }
    if !store.all_today_products().is_empty() {
        return tip(
            "今日选品",
            "今日推荐已到，可以查看自己的商品了。",
            Some(Today),
        );
    }
    if let Some(q) = &store.queue {
        if let Some(date) = &q.run_date {
            let target = if q.funnel.is_some() { Funnel } else { Report };
            return tip(
                "本轮暂无入选商品",
                format!("{date} 的选品批次没有入选商品，可查看本轮筛选结果。"),
                Some(target),
            );
        }
    }
    let checking = || tip("正在检查…", "正在读取今日推荐和自动选品任务状态。", None);
    if store.loading {
        return checking();
    }
    if store.queue.is_none() {
        return tip(
            "暂时无法读取今日选品",
            "未能读取今日选品，请重新检测。",
            Some(RetryQueue),
        );
    }
    match store
        .credentials
        .iter()
        .find(|item| item.system == "seerfar")
    {
        None => {
            return tip(
                "暂时无法读取平台状态",
                "未能确认 Seerfar 连接状态，请重新检测。",
                Some(RetryQueue),
            )
        }
        Some(item) if !item.configured => {
            return tip(
                "接收你的第一批推荐",
                "先连接 Seerfar 专用子账号，再配置自动选品任务。",
                Some(Seerfar),
            )
        }
        _ => {}
    }
    if store.checking_assistants {
        return checking();
    }
    let Some(all) = &store.assistants else {
        return tip(
            "暂时无法读取助手状态",
            "未能确认助手配置，请重新检测。",
            Some(RetryAssistant),
        );
    };
    if !all.configured() {
        let text = if all.profiles.values().any(|profile| profile.detected) {
            "选择已登录的助手，核对版本和每日选品时间，完成自动选品配置。"
        } else {
            "未检测到助手。请安装并登录 Antigravity 或 WorkBuddy，再到自动选品任务中重新检测。"
        };
        return tip("设置每日选品时间", text, Some(Configure));
    }
    let schedule = format!(
        "{} · 每日 {}（{}）",
        all.active.label(),
        all.daily_time(),
        all.current().schedule.timezone
    );
    let Some(health) = &store.health else {
        return tip(
            "暂时无法读取任务状态",
            format!("{schedule}。未能读取最近运行状态，请重新检测。"),
            Some(RetryQueue),
        );
    };
    let daily = health.crons.iter().find(|cron| cron.job_type == "daily");
    let status = daily.and_then(|job| {
        if job.overdue {
            Some("每日选品已超时")
        } else {
            match job.last_status.as_str() {
                "failed" => Some("每日选品上次运行失败"),
                "partial" => Some("每日选品上次仅部分完成"),
                _ => None,
            }
        }
    });
    let hint = if all.active.is_workbuddy() {
        "核对并信任当前账号的完整连接器名称，在新对话发送指令，再核对两项本机定时任务。"
    } else {
        "重启 Antigravity，在 Automations 中按连接尾号启用每日选品和深度调研。"
    };
    let message = match status {
        Some(issue) => format!("{issue}。{schedule}。请检查助手的定时任务和登录状态。"),
        None if all.last_contact.is_none() => format!("{schedule}。尚未收到助手调用。{hint}"),
        None => format!("{schedule}。请保持电脑开机联网，工具箱和助手均已登录并运行。"),
    };
    tip(
        if status.is_some() {
            "请检查自动选品任务"
        } else {
            "等待今日选品推荐"
        },
        message,
        Some(Status),
    )
}
