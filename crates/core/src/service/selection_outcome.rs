use super::quota::{DailyPlan, Scope};
use super::*;
use sqlx::SqliteConnection;

pub(super) fn from_row(row: &sqlx::sqlite::SqliteRow) -> Option<RunOutcome> {
    let mut outcome: RunOutcome =
        serde_json::from_str(row.get::<Option<&str>, _>("outcome_json")?).ok()?;
    outcome.message = row
        .get::<Option<String>, _>("message")
        .filter(|s| !s.trim().is_empty());
    Some(outcome)
}

impl RunOutcome {
    pub(super) fn from_plan(scope: &Scope, plan: &DailyPlan, added_count: i64) -> Self {
        Self {
            message: None,
            scope_selected: plan.scope_selected,
            added_count,
            categories: scope
                .rules
                .iter()
                .map(|r| CategoryOutcome {
                    id: r.id.clone(),
                    name_zh: r.name_zh.clone(),
                    selected: plan.selected_by_category[&r.id],
                    requested: r.quota,
                    blocked: plan.blocked_category_ids.contains(&r.id),
                })
                .collect(),
            limited_by_daily_cap: plan.limited_by_daily_cap,
        }
    }

    pub fn summary(&self, day_total: i64, requested: i64) -> String {
        let mut parts = vec![format!("今日累计 {day_total} 款")];
        if self.categories.is_empty() {
            parts.push(format!("全类目 {}/{} 款", self.scope_selected, requested));
        }
        for c in &self.categories {
            parts.push(format!(
                "{} {}/{} 款{}",
                c.name_zh,
                c.selected,
                c.requested,
                if c.blocked {
                    "（归属待确认）"
                } else {
                    ""
                }
            ));
        }
        parts.push(format!("本轮新增 {} 款", self.added_count));
        if self.limited_by_daily_cap > 0 {
            parts.push(format!(
                "受每日上限影响，未补足 {} 款",
                self.limited_by_daily_cap
            ));
        }
        if self.categories.is_empty() && self.scope_selected < requested {
            parts.push(format!("还缺 {} 款", requested - self.scope_selected));
        }
        parts.join(" · ")
    }

    pub fn requires_partial(&self, requested: i64) -> bool {
        (self.categories.is_empty() && self.scope_selected < requested)
            || self.limited_by_daily_cap > 0
            || self.categories.iter().any(|r| r.blocked)
    }
}

pub(super) async fn store_report(
    conn: &mut SqliteConnection,
    req: &SaveRecommendationsRequest,
    scope: &Scope,
    result: &SaveRecommendationsResponse,
    now: &str,
) -> CoreResult<&'static str> {
    let mut added = result.added_count as i64;
    if let Some(attempt_id) = &req.attempt_id {
        let other: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(added_count),0) FROM recommendation_batches
             WHERE run_date=? AND attempt_id=?",
        )
        .bind(&req.run_date)
        .bind(attempt_id)
        .fetch_one(&mut *conn)
        .await?;
        added += other;
    }
    let outcome = RunOutcome::from_plan(scope, &result.daily_plan, added);
    let status = if outcome.requires_partial(scope.requested) {
        "partial"
    } else {
        "ok"
    };
    let notes: Vec<_> = req.notes.iter().filter(|n| !n.trim().is_empty()).collect();
    let funnel = req.funnel.as_ref().filter(|f| {
        [
            f.categories,
            f.products,
            f.reviewed,
            f.candidates,
            f.keywords_checked,
            f.selected,
        ]
        .iter()
        .any(Option::is_some)
    });
    let insight = req
        .insight
        .as_ref()
        .filter(|v| !v.is_null() && !v.as_object().is_some_and(|o| o.is_empty()));
    sqlx::query(
        "INSERT INTO rec_runs (
            run_id,run_date,requested,actual_count,skill_version,status,
            rejected_hot_json,funnel_json,notes_json,insight_json,created_at,updated_at,
            latest_attempt_id,scope_json,outcome_json
         ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(run_date) DO UPDATE SET
            requested=excluded.requested, actual_count=excluded.actual_count,
            skill_version=excluded.skill_version, status=excluded.status,message=NULL,
            rejected_hot_json=COALESCE(NULLIF(excluded.rejected_hot_json,'[]'),rec_runs.rejected_hot_json),
            funnel_json=COALESCE(excluded.funnel_json,rec_runs.funnel_json),
            notes_json=COALESCE(NULLIF(excluded.notes_json,'[]'),rec_runs.notes_json),
            insight_json=COALESCE(excluded.insight_json,rec_runs.insight_json),
            updated_at=excluded.updated_at,latest_attempt_id=excluded.latest_attempt_id,
            scope_json=excluded.scope_json,outcome_json=excluded.outcome_json"
    )
    .bind(&result.run_id)
    .bind(&req.run_date)
    .bind(scope.requested)
    .bind(result.daily_plan.day_total)
    .bind(&req.skill_version)
    .bind(status)
    .bind(serde_json::to_string(&req.rejected_hot)?)
    .bind(funnel.map(serde_json::to_string).transpose()?)
    .bind(serde_json::to_string(&notes)?)
    .bind(insight.map(serde_json::to_string).transpose()?)
    .bind(now)
    .bind(now)
    .bind(&req.attempt_id)
    .bind(serde_json::to_string(scope)?)
    .bind(serde_json::to_string(&outcome)?)
    .execute(&mut *conn)
    .await?;
    Ok(status)
}

impl AppService {
    pub async fn report_run_status(
        &self,
        run_type: &str,
        run_date: &str,
        status: &str,
        message: Option<&str>,
        caller: &str,
    ) -> CoreResult<()> {
        self.report_attempt_status(run_type, run_date, status, message, None, caller)
            .await
    }

    pub async fn report_attempt_status(
        &self,
        run_type: &str,
        run_date: &str,
        status: &str,
        message: Option<&str>,
        attempt_id: Option<&str>,
        caller: &str,
    ) -> CoreResult<()> {
        self.ensure_writable()?;
        if run_type != "daily" || !matches!(status, "ok" | "partial" | "failed") {
            return Err(CoreError::Validation(
                "仅支持 daily 任务，状态须为 ok、partial 或 failed".into(),
            ));
        }
        let date = selection_check::parse_date(run_date)?;
        if let Some(id) = attempt_id {
            if self.attempt(id, caller)?.policy.date != date {
                return Err(CoreError::Conflict("本轮选品日期不符".into()));
            }
        }
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        let current = sqlx::query(
            "SELECT latest_attempt_id,requested,outcome_json FROM rec_runs WHERE run_date=?",
        )
        .bind(run_date)
        .fetch_optional(&mut *tx)
        .await?;
        let mut status = status;
        if let Some(row) = current {
            let latest: Option<&str> = row.get("latest_attempt_id");
            if latest > attempt_id {
                return Err(CoreError::Conflict("已有更新的选品结果".into()));
            }
            // A failure before the first save of a new attempt is only a heartbeat.
            if latest == attempt_id {
                let outcome: Option<RunOutcome> = row
                    .get::<Option<&str>, _>("outcome_json")
                    .map(serde_json::from_str)
                    .transpose()?;
                if status == "ok"
                    && outcome.is_some_and(|o| o.requires_partial(row.get("requested")))
                {
                    status = "partial";
                }
                sqlx::query(
                    "UPDATE rec_runs SET status=?,message=?,updated_at=?
                     WHERE run_date=? AND latest_attempt_id IS ?",
                )
                .bind(status)
                .bind(message)
                .bind(Utc::now().to_rfc3339())
                .bind(run_date)
                .bind(attempt_id)
                .execute(&mut *tx)
                .await?;
            }
        }
        Self::heartbeat_on(
            &mut tx,
            caller,
            run_type,
            "report_run_status",
            status,
            message,
        )
        .await?;
        tx.commit().await?;
        let _ = self
            .log_audit(caller, "report_run_status", Some(run_date), status, message)
            .await;
        self.emit(AppEvent::RunStatusReported {
            run_type: run_type.into(),
            run_date: run_date.into(),
            status: status.into(),
            message: message.map(str::to_owned),
        });
        Ok(())
    }
}
