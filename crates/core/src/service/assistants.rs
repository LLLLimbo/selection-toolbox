use super::AppService;
use crate::error::{CoreError, CoreResult};
use crate::integrations::{Assistant, AssistantPreferences, AutomationScheduleConfig};
use chrono::{DateTime, NaiveDate, Utc};
use tokio::sync::RwLockReadGuard;

impl AppService {
    pub async fn assistant_preferences(&self) -> CoreResult<AssistantPreferences> {
        self.session().check()?;
        let json: Option<String> =
            sqlx::query_scalar("SELECT value_json FROM settings WHERE key = 'automation_assistants'")
                .fetch_optional(self.db.pool())
                .await?;
        // Only a missing setting means a legacy installation. A corrupt value must fail closed.
        Ok(match json {
            Some(json) => serde_json::from_str(&json)?,
            None => AssistantPreferences::default(),
        })
    }

    /// Keep the guard through dispatch, including credential access and all side effects.
    pub async fn authorize_assistant(&self, caller: &str, tool: &str) -> CoreResult<RwLockReadGuard<'_, ()>> {
        self.session().check()?;
        let guard = self.assistant_gate.read().await;
        let assistant = Assistant::from_caller(caller)
            .ok_or_else(|| CoreError::Unauthorized("无法识别自动选品助手".into()))?;
        if self.assistant_preferences().await?.active != assistant {
            let _ = self
                .log_audit(caller, tool, None, "denied", Some("当前未启用此助手"))
                .await;
            return Err(CoreError::InactiveAssistant(
                "当前未启用此助手，请直接结束任务，不要重试。".into(),
            ));
        }
        Ok(guard)
    }

    /// Install first. A failed installation leaves the original assistant in charge.
    pub async fn configure_assistant(
        &self,
        assistant: Assistant,
        schedule: AutomationScheduleConfig,
        install: impl FnOnce() -> CoreResult<()> + Send + 'static,
    ) -> CoreResult<()> {
        let schedule = assistant.schedule(schedule)?;
        let _exclusive = self.assistant_gate.write().await;
        self.ensure_writable()?;
        let mut prefs = self.assistant_preferences().await?;
        if prefs.active != assistant {
            let busy: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM session_locks WHERE until_epoch >= ?1)
                     OR EXISTS(SELECT 1 FROM research_tasks WHERE status = 'running' AND lease_until >= ?1)",
            )
            .bind(Utc::now().timestamp())
            .fetch_one(self.db.pool())
            .await?;
            if busy {
                return Err(CoreError::Conflict(
                    "当前助手有任务正在运行，请等本轮结束后再切换".into(),
                ));
            }
        }
        self.session().blocking(install).await?;
        prefs.active = assistant;
        prefs.schedules.insert(assistant, schedule);
        self.ensure_writable()?;
        sqlx::query(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('automation_assistants', ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        )
        .bind(serde_json::to_string(&prefs)?)
        .bind(Utc::now().to_rfc3339())
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn last_assistant_contact(&self, assistant: Assistant) -> CoreResult<Option<String>> {
        self.session().check()?;
        Ok(sqlx::query_scalar(
            "SELECT ts FROM audit_log WHERE caller IN (?, ?) AND result = 'ok' ORDER BY id DESC LIMIT 1",
        )
        .bind(assistant.stdio_caller())
        .bind((assistant == Assistant::Antigravity).then_some("antigravity-http"))
        .fetch_optional(self.db.pool())
        .await?)
    }
}

pub(super) fn heartbeat_key(assistant: Assistant, job: &str) -> String {
    if assistant.is_workbuddy() {
        format!("{}:{job}", assistant.id())
    } else {
        // Keep all pre-upgrade Antigravity heartbeats.
        job.to_owned()
    }
}

/// A 07:30 run in Shanghai belongs to the next calendar day relative to UTC.
pub(super) fn selection_date(now: DateTime<Utc>, timezone: &str) -> CoreResult<NaiveDate> {
    let local = jiff::Timestamp::from_second(now.timestamp())
        .and_then(|ts| ts.in_tz(timezone))
        .map_err(|_| CoreError::Validation(format!("无效的选品时区 {timezone}")))?;
    NaiveDate::from_ymd_opt(local.year().into(), local.month() as u32, local.day() as u32)
        .ok_or_else(|| CoreError::Internal("无法计算选品日期".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_selection_uses_the_scheduled_calendar_day() {
        let now: DateTime<Utc> = "2026-12-16T23:30:00Z".parse().unwrap();
        assert_eq!(
            selection_date(now, "Asia/Shanghai").unwrap().to_string(),
            "2026-12-17"
        );
        assert_eq!(selection_date(now, "UTC").unwrap().to_string(), "2026-12-16");
        let summer: DateTime<Utc> = "2026-07-06T04:30:00Z".parse().unwrap();
        let winter: DateTime<Utc> = "2026-01-06T04:30:00Z".parse().unwrap();
        assert_eq!(
            selection_date(summer, "America/New_York").unwrap().to_string(),
            "2026-07-06"
        );
        assert_eq!(
            selection_date(winter, "America/New_York").unwrap().to_string(),
            "2026-01-05"
        );
        assert!(selection_date(now, "Mars/Olympus").is_err());
    }
}
