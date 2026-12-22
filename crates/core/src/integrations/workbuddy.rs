use super::{Assistant, AutomationScheduleConfig, ConnectorId, WORKBUDDY_BATCH_LIMIT};
use crate::antigravity::{DAILY_DISPLAY_NAME, RESEARCH_DISPLAY_NAME};
use crate::error::{CoreError, CoreResult};

pub fn bound_task_instructions(
    assistant: Assistant,
    schedule: &AutomationScheduleConfig,
    link: &ConnectorId,
) -> CoreResult<String> {
    Ok(task_instructions(assistant, schedule)?
        .replace("ozon-selection", &link.name())
        .replace(DAILY_DISPLAY_NAME, &link.label(DAILY_DISPLAY_NAME))
        .replace(RESEARCH_DISPLAY_NAME, &link.label(RESEARCH_DISPLAY_NAME))
        .replace("运行指令\n", &format!("运行指令\n{}\n", link.task_scope()))
        .replace(
            "保留安全确认。",
            "保留安全确认。无法把每项任务限定为下方唯一连接器时，请停止配置并提示我。",
        ))
}

/// The user sends this once in the selected desktop client. Never include credentials or tokens.
pub fn task_instructions(
    assistant: Assistant,
    schedule: &AutomationScheduleConfig,
) -> CoreResult<String> {
    if !assistant.is_workbuddy() {
        return Err(CoreError::Validation("请选择 WorkBuddy 版本".into()));
    }
    let cfg = assistant.schedule(schedule.clone())?;
    let label = assistant.label();
    let tz = cfg.timezone;
    let hour = cfg.daily_hour;
    let minute = cfg.daily_minute;
    Ok(format!(
        r#"请在当前 {label} 中配置两项长期有效的本机定时任务。本次只配置，不立即执行选品或调研。
先调用 ozon-selection 的 ping 并确认下方两套技能可用。若连接失败、助手未启用、缺少技能或本机时区与 {tz} 不符，请停止并说明原因。
使用内置定时任务功能，先按完整名称查找。已有的更新，缺少的创建，不要重复创建。同名有多条时请提示我处理。不改其他任务，不创建云端任务或系统计划任务。
两项都使用本机工作区、当前可用模型、recurring 和 ACTIVE，保留安全确认。将已安装的 ozon-selection 连接器配置名填入两项的 connectorIds，不依赖当前会话的勾选。将下面各自的运行指令完整保留在对应的 prompt 中。

1.「{DAILY_DISPLAY_NAME}」每天 {hour:02}:{minute:02}（{tz}）
FREQ=DAILY;BYHOUR={hour};BYMINUTE={minute}
运行指令
用内置技能功能加载 seerfar-ozon-product-selection，按该技能完成今日 Ozon 选品。先调用 ozon-selection 的 ping，失败立即结束。任何调用返回 AUTH_REQUIRED 时立即结束，不重试、不代登录、不上报失败。用 get_run_context 和 get_selection_preferences 获取选品日期、类目配额和偏好。取得 Seerfar 会话锁后再登录。用 save_snapshots 和 save_recommendations 写回结果，按技能要求上报运行状态并释放锁。

2.「{RESEARCH_DISPLAY_NAME}」每隔 1 小时，全天每天
FREQ=HOURLY;INTERVAL=1
运行指令
用内置技能功能加载 ozon-deep-research，按该技能的 WorkBuddy 批量模式执行。先调用 ozon-selection 的 ping，失败立即结束。任何调用返回 AUTH_REQUIRED 时立即结束，不重试、不代登录、不上报失败。每轮使用唯一 worker_id，先取得 Seerfar 会话锁，再逐个领取、心跳和提交，最多 {WORKBUDDY_BATCH_LIMIT} 件。队列为空、登录异常或租约失效时立即收尾，不等待下一次。最后释放会话锁。

完成后请核对两条任务的时间、技能名称、连接器和启用状态，列出仍需我确认的权限或开关。"#
    ))
}
