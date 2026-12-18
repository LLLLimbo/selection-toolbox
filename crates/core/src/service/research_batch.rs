use super::{AppEvent, AppService};
use crate::error::{CoreError, CoreResult};
use crate::integrations::{Assistant, WORKBUDDY_BATCH_LIMIT};
use crate::models::ClaimedResearchTask;
use chrono::Utc;
use sqlx::Row;
use uuid::Uuid;

impl AppService {
    /// Teardown is the only write after revocation. Drop all work first, then
    /// return only this runtime's live leases to the queue without a failed attempt.
    pub async fn pause_workspace(&self) -> CoreResult<()> {
        self.session.drain().await;
        if self.get_read_only_lock().is_some_and(|lock| lock.is_other_device) {
            return Ok(());
        }
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query(
            r#"UPDATE research_tasks
               SET status = 'queued', desktop_run = NULL, lease_token = NULL,
                   lease_owner = NULL, lease_until = NULL, step = NULL, progress_pct = 0,
                   attempts = MAX(0, attempts - 1), updated_at = ?
               WHERE status = 'running' AND desktop_run = ?"#,
        )
        .bind(Utc::now().to_rfc3339())
        .bind(&self.desktop_run)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM session_locks WHERE desktop_run = ?")
            .bind(&self.desktop_run)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Check the session budget, claim one task and debit the budget atomically.
    pub async fn claim_research_task(
        &self,
        worker_id: &str,
        lease_seconds: i64,
        caller: &str,
    ) -> CoreResult<Option<ClaimedResearchTask>> {
        self.ensure_writable()?;
        if worker_id.trim().is_empty() {
            return Err(CoreError::Validation("worker_id is required".to_string()));
        }
        let settings = self.get_settings().await?;
        let lease_sec = lease_seconds.clamp(120, 3600);
        let now_epoch = Utc::now().timestamp();
        let lease_until_epoch = now_epoch + lease_sec;
        let now_str = Utc::now().to_rfc3339();
        let new_token = format!("lt_{}", Uuid::new_v4().simple());

        let workbuddy = Assistant::from_caller(caller).is_some_and(Assistant::is_workbuddy);
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        if workbuddy {
            let claims: Option<u8> = sqlx::query_scalar(
                "SELECT research_claims FROM session_locks WHERE system = 'seerfar' AND holder = ? AND until_epoch >= ?",
            )
            .bind(worker_id)
            .bind(now_epoch)
            .fetch_optional(&mut *tx)
            .await?;
            match claims {
                None => {
                    return Err(CoreError::LockHeld(
                        "请先用相同 worker_id 取得 Seerfar 会话锁".into(),
                    ))
                }
                Some(n) if n >= WORKBUDDY_BATCH_LIMIT => return Ok(None),
                _ => {}
            }
        }

        let claimed_row = sqlx::query(
            r#"UPDATE research_tasks
               SET status = 'running',
                   desktop_run = ?,
                   lease_owner = ?,
                   lease_token = ?,
                   lease_until = ?,
                   attempts = attempts + 1,
                   started_at = COALESCE(started_at, ?),
                   updated_at = ?
               WHERE task_id = (
                 SELECT task_id FROM research_tasks
                 WHERE (status = 'queued' OR (status = 'running' AND lease_until < ?))
                   AND attempts < 3
                   AND (SELECT COUNT(*) FROM research_tasks
                        WHERE status = 'running' AND lease_until >= ?) < ?
                 ORDER BY priority DESC, created_at ASC
                 LIMIT 1
               )
               RETURNING task_id, product_key, sku, title_ru, core_keyword_ru,
                         lease_token, lease_until, attempts, priority, created_at,
                         user_note, previous_report_version"#,
        )
        .bind(&self.desktop_run)
        .bind(worker_id)
        .bind(&new_token)
        .bind(lease_until_epoch)
        .bind(now_epoch)
        .bind(&now_str)
        .bind(now_epoch)
        .bind(now_epoch)
        .bind(if workbuddy { 1 } else { settings.max_running })
        .fetch_optional(&mut *tx)
        .await?;
        if workbuddy && claimed_row.is_some() {
            sqlx::query(
                "UPDATE session_locks SET research_claims = research_claims + 1 WHERE system = 'seerfar'",
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        if let Some(r) = claimed_row {
            let task_id: String = r.get("task_id");
            let product_key: String = r.get("product_key");
            let lease_until_ts: i64 = r.get("lease_until");
            let lease_until_iso = chrono::DateTime::from_timestamp(lease_until_ts, 0)
                .unwrap_or_else(Utc::now)
                .to_rfc3339();

            self.record_cron_heartbeat(
                caller,
                "research",
                "claim_research_task",
                "ok",
                Some(&format!("claimed {task_id}")),
            )
            .await?;
            let _ = self
                .log_audit(
                    caller,
                    "claim_research_task",
                    Some(&task_id),
                    "ok",
                    Some(worker_id),
                )
                .await;

            self.emit(AppEvent::ResearchTaskUpdated {
                task_id: task_id.clone(),
                product_key: product_key.clone(),
                status: "running".to_string(),
                progress_pct: 5,
            });

            Ok(Some(ClaimedResearchTask {
                task_id,
                lease_token: r.get("lease_token"),
                lease_until: lease_until_iso,
                product_key,
                sku: r.get("sku"),
                title_ru: r.get("title_ru"),
                core_keyword_ru: r.get("core_keyword_ru"),
                attempt: r.get("attempts"),
                priority: r.get("priority"),
                requested_at: r.get("created_at"),
                user_note: r.get("user_note"),
                previous_report_version: r.get("previous_report_version"),
            }))
        } else {
            self.record_cron_heartbeat(caller, "research", "claim_research_task", "ok", Some("无任务"))
                .await?;
            let _ = self
                .log_audit(caller, "claim_research_task", None, "ok", Some("无任务"))
                .await;
            Ok(None)
        }
    }
}
