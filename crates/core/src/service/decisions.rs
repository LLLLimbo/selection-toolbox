use super::*;
use sqlx::SqliteConnection;

#[derive(Clone, Debug, Default)]
pub struct PassedPage {
    pub items: Vec<PassedPoolItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

fn restore_required() -> CoreError {
    CoreError::Conflict("商品已淘汰，请先在「已淘汰」中恢复选品".into())
}

async fn active_pass(conn: &mut SqliteConnection, key: &str) -> CoreResult<Option<DecisionRecord>> {
    let row = sqlx::query(
        "SELECT decision_id,action,reason_code,reason_note,decided_at
         FROM decisions WHERE product_key=? AND undone=0 ORDER BY decided_at DESC,rowid DESC LIMIT 1",
    )
    .bind(key)
    .fetch_optional(conn)
    .await?;
    Ok(row
        .filter(|r| r.get::<&str, _>("action") == "pass")
        .map(|r| DecisionRecord {
            decision_id: r.get("decision_id"),
            product_key: key.into(),
            action: "pass".into(),
            reason_code: r.get("reason_code"),
            reason_note: r.get("reason_note"),
            decided_at: r.get("decided_at"),
        }))
}

// Only the trailing sequence of active passes is undone. A preceding watch,
// candidate or research decision becomes current again.
async fn restore_passes(conn: &mut SqliteConnection, key: &str) -> CoreResult<()> {
    sqlx::query(
        "WITH ordered AS (
          SELECT rowid AS id, SUM(action <> 'pass') OVER (
              ORDER BY decided_at DESC,rowid DESC ROWS UNBOUNDED PRECEDING
          ) AS other_actions
          FROM decisions WHERE product_key=? AND undone=0
        )
        UPDATE decisions SET undone=1,undone_at=? WHERE rowid IN (
            SELECT id FROM ordered WHERE other_actions=0
        )",
    )
    .bind(key)
    .bind(Utc::now().to_rfc3339())
    .execute(conn)
    .await?;
    Ok(())
}

impl AppService {
    pub async fn list_passed_pool(&self, limit: i64) -> CoreResult<Vec<PassedPoolItem>> {
        Ok(self.passed_page("", 0, limit).await?.items)
    }

    /// Zero-based pages over all current passes, including pre-upgrade rows.
    pub async fn passed_page(
        &self,
        sku: &str,
        page: i64,
        page_size: i64,
    ) -> CoreResult<PassedPage> {
        self.session.check()?;
        let page_size = page_size.clamp(1, 500);
        let sku = sku.trim().strip_prefix("ozon:").unwrap_or(sku.trim());
        const FILTER: &str = " FROM decisions d
             LEFT JOIN products p ON p.product_key=d.product_key
             WHERE d.action='pass' AND d.undone=0
               AND instr(COALESCE(p.sku,substr(d.product_key,6)),?)>0
               AND d.rowid=(SELECT rowid FROM decisions WHERE product_key=d.product_key
                 AND undone=0 ORDER BY decided_at DESC,rowid DESC LIMIT 1)";
        let mut tx = self.db.pool().begin().await?;
        let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {FILTER}"))
            .bind(sku)
            .fetch_one(&mut *tx)
            .await?;
        let page = page.clamp(0, (total - 1).max(0) / page_size);
        let rows = sqlx::query(&format!(
            "SELECT d.product_key,d.reason_code,d.reason_note,d.decided_at,
                    d.price_rub_at_decision,d.sales_30d_at_decision,
                    COALESCE(p.sku,substr(d.product_key,6)) AS sku,p.title_zh,
                    COALESCE(p.title_ru,d.product_key) AS title_ru,p.category
             {FILTER} ORDER BY d.decided_at DESC,d.rowid DESC LIMIT ? OFFSET ?"
        ))
        .bind(sku)
        .bind(page_size)
        .bind(page * page_size)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let items = rows
            .into_iter()
            .map(|r| {
                let code: Option<String> = r.get("reason_code");
                let label = pass_reason_label(code.as_deref());
                PassedPoolItem {
                    product_key: r.get("product_key"),
                    sku: r.get("sku"),
                    title_zh: r.get("title_zh"),
                    title_ru: r.get("title_ru"),
                    category: r.get("category"),
                    price_rub: r.get("price_rub_at_decision"),
                    sales_30d: r.get("sales_30d_at_decision"),
                    reason_code: code,
                    reason_label: label,
                    reason_note: r.get("reason_note"),
                    decided_at: r.get("decided_at"),
                }
            })
            .collect();
        Ok(PassedPage {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn restore_passed_item(&self, product_key: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        restore_passes(&mut tx, product_key).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn submit_decision(&self, mut input: DecisionInput) -> CoreResult<DecisionRecord> {
        self.ensure_writable()?;
        if !matches!(
            input.action.as_str(),
            "pass" | "candidate" | "watch" | "research"
        ) {
            return Err(CoreError::Validation(
                "action must be pass, candidate, watch, or research".to_string(),
            ));
        }

        if input.action == "pass" {
            let code = input.reason_code.as_deref().unwrap_or("").trim();
            if code.is_empty() || !PASS_REASON_CODES.iter().any(|(c, _)| *c == code) {
                return Err(CoreError::Validation(
                    "选择「不感兴趣」时必须提供一个有效理由".to_string(),
                ));
            }
            if code == "other" && input.reason_note.as_deref().unwrap_or("").trim().is_empty() {
                return Err(CoreError::Validation(
                    "选择「其他」理由时必须填写补充说明".to_string(),
                ));
            }
            input.reason_code = Some(code.to_owned());
        }

        let ip_expiry = if input.action == "pass" && input.reason_code.as_deref() == Some("ip_risk")
        {
            let settings = self.get_settings().await?;
            let prefs = self.assistant_preferences().await?;
            let date = selection_date(Utc::now(), prefs.selection_timezone(&settings.timezone))?;
            Some((date + Duration::days(settings.pass_cooldown_days.clamp(1, 365))).to_string())
        } else {
            None
        };
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        if let Some(current) = active_pass(&mut tx, &input.product_key).await? {
            return if input.action == "pass" {
                Ok(current)
            } else {
                Err(restore_required())
            };
        }
        let mut queued = None;

        // Snapshot latest metrics at decision time
        let snap = sqlx::query(
            "SELECT price_rub, sales_30d, gross_margin_pct FROM product_snapshots WHERE product_key = ? ORDER BY snapshot_date DESC LIMIT 1",
        )
        .bind(&input.product_key)
        .fetch_optional(&mut *tx)
        .await?;
        let price_at = snap
            .as_ref()
            .and_then(|r| r.get::<Option<f64>, _>("price_rub"));
        let sales_at = snap
            .as_ref()
            .and_then(|r| r.get::<Option<i64>, _>("sales_30d"));
        let margin_at = snap
            .as_ref()
            .and_then(|r| r.get::<Option<f64>, _>("gross_margin_pct"));

        let decision_id = format!("dec_{}", Uuid::now_v7().simple());
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"INSERT INTO decisions (
                decision_id, product_key, action, reason_code, reason_note,
                price_rub_at_decision, sales_30d_at_decision, gross_margin_at_decision, decided_at
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&decision_id)
        .bind(&input.product_key)
        .bind(&input.action)
        .bind(&input.reason_code)
        .bind(&input.reason_note)
        .bind(price_at)
        .bind(sales_at)
        .bind(margin_at)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        // Side-effects per action
        match input.action.as_str() {
            "pass" => {
                // If IP risk, add core keyword to exclude_keywords for cooldown window
                if let Some(until) = ip_expiry {
                    if let Some((Some(kw_json),)) = sqlx::query_as::<_, (Option<String>,)>(
                        "SELECT core_keyword_json FROM recommendations
                         WHERE product_key=? AND core_keyword_json IS NOT NULL ORDER BY run_date DESC LIMIT 1",
                    )
                    .bind(&input.product_key)
                    .fetch_optional(&mut *tx)
                    .await?
                    {
                        if let Ok(ck) = serde_json::from_str::<CoreKeyword>(&kw_json) {
                            sqlx::query(
                                "INSERT OR REPLACE INTO exclude_keywords (keyword_ru, reason, until_date, created_at) VALUES (?, 'ip_risk', ?, ?)",
                            )
                            .bind(&ck.ru)
                            .bind(&until)
                            .bind(&now)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }
            }
            "candidate" => {
                let prod_cat: Option<(Option<String>,)> =
                    sqlx::query_as("SELECT category FROM products WHERE product_key = ?")
                        .bind(&input.product_key)
                        .fetch_optional(&mut *tx)
                        .await?;
                let rec_meta = sqlx::query(
                    "SELECT tier, purchase_ceiling_cny FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1",
                )
                .bind(&input.product_key)
                .fetch_optional(&mut *tx)
                .await?;
                let tier = rec_meta
                    .as_ref()
                    .and_then(|r| r.get::<Option<String>, _>("tier"));
                let ceiling = rec_meta
                    .as_ref()
                    .and_then(|r| r.get::<Option<f64>, _>("purchase_ceiling_cny"));

                sqlx::query(
                    r#"INSERT INTO developed_products (
                        product_key, stage, predicted_sales_30d, predicted_margin_pct,
                        predicted_price_rub, purchase_ceiling_cny, category, tier, created_at, updated_at
                       ) VALUES (?, 'candidate', ?, ?, ?, ?, ?, ?, ?, ?)
                       ON CONFLICT(product_key) DO UPDATE SET
                        stage = CASE WHEN developed_products.stage = 'developed' THEN 'developed' ELSE 'candidate' END,
                        updated_at = excluded.updated_at"#,
                )
                .bind(&input.product_key)
                .bind(sales_at)
                .bind(margin_at)
                .bind(price_at)
                .bind(ceiling)
                .bind(prod_cat.and_then(|r| r.0))
                .bind(tier)
                .bind(&now)
                .bind(&now)
                .execute(&mut *tx)
                .await?;
            }
            "research" => match Self::enqueue_on(&mut tx, &input.product_key, 0, None).await {
                Ok(task) => queued = Some(task),
                Err(CoreError::Conflict(_)) => {}
                Err(err) => return Err(err),
            },
            _ => {}
        }

        tx.commit().await?;
        if let Some(task) = queued {
            self.queued(&task);
        }
        Ok(DecisionRecord {
            decision_id,
            product_key: input.product_key,
            action: input.action,
            reason_code: input.reason_code,
            reason_note: input.reason_note,
            decided_at: now,
        })
    }

    pub async fn undo_last_decision(&self) -> CoreResult<Option<DecisionRecord>> {
        self.ensure_writable()?;
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        let row = sqlx::query(
            "SELECT decision_id, product_key, action, reason_code, reason_note, decided_at FROM decisions WHERE undone = 0 ORDER BY decided_at DESC,rowid DESC LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;

        let Some(r) = row else {
            return Ok(None);
        };
        let decision_id: String = r.get("decision_id");
        let product_key: String = r.get("product_key");
        let action: String = r.get("action");
        let now = Utc::now().to_rfc3339();

        if action == "pass" {
            restore_passes(&mut tx, &product_key).await?;
        } else {
            sqlx::query("UPDATE decisions SET undone = 1, undone_at = ? WHERE decision_id = ?")
                .bind(&now)
                .bind(&decision_id)
                .execute(&mut *tx)
                .await?;
        }

        if action == "research" {
            sqlx::query(
                "UPDATE research_tasks SET status = 'canceled', updated_at = ? WHERE product_key = ? AND status = 'queued'",
            )
            .bind(&now)
            .bind(&product_key)
            .execute(&mut *tx)
            .await?;
        } else if action == "candidate" {
            sqlx::query(
                "DELETE FROM developed_products WHERE product_key = ? AND stage = 'candidate' AND dxm_sku_code IS NULL AND ozon_product_id IS NULL",
            )
            .bind(&product_key)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(Some(DecisionRecord {
            decision_id,
            product_key,
            action,
            reason_code: r.get("reason_code"),
            reason_note: r.get("reason_note"),
            decided_at: r.get("decided_at"),
        }))
    }

    pub async fn retry_research_task(&self, task_id: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        let key: Option<String> =
            sqlx::query_scalar("SELECT product_key FROM research_tasks WHERE task_id=?")
                .bind(task_id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(key) = key {
            if active_pass(&mut tx, &key).await?.is_some() {
                return Err(restore_required());
            }
        }
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "UPDATE research_tasks SET status = 'queued', attempts = 0, last_error = NULL, last_error_code = NULL, step = NULL, progress_pct = 0, updated_at = ? WHERE task_id = ? AND status IN ('failed', 'canceled')",
        )
        .bind(&now)
        .bind(task_id)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(
                "Failed or canceled research task not found".to_string(),
            ));
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn enqueue_research_task(
        &self,
        product_key: &str,
        priority: i64,
        user_note: Option<String>,
    ) -> CoreResult<ResearchTaskView> {
        self.ensure_writable()?;
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        if active_pass(&mut tx, product_key).await?.is_some() {
            return Err(restore_required());
        }
        let task = Self::enqueue_on(&mut tx, product_key, priority, user_note).await?;
        tx.commit().await?;
        self.queued(&task);
        Ok(task)
    }

    fn queued(&self, task: &ResearchTaskView) {
        self.emit(AppEvent::ResearchTaskUpdated {
            task_id: task.task_id.clone(),
            product_key: task.product_key.clone(),
            status: "queued".into(),
            progress_pct: 0,
        });
    }

    async fn enqueue_on(
        conn: &mut SqliteConnection,
        product_key: &str,
        priority: i64,
        user_note: Option<String>,
    ) -> CoreResult<ResearchTaskView> {
        let prod =
            sqlx::query("SELECT sku, title_ru, title_zh FROM products WHERE product_key = ?")
                .bind(product_key)
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(|| CoreError::NotFound(format!("Product {product_key} not found")))?;

        let sku: String = prod.get("sku");
        let title_ru: String = prod.get("title_ru");
        let title_zh: Option<String> = prod.get("title_zh");

        // Extract core keyword from latest recommendation if available
        let core_kw_json: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT core_keyword_json FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1",
        )
        .bind(product_key)
        .fetch_optional(&mut *conn)
        .await?;
        let core_keyword_ru = core_kw_json
            .and_then(|r| r.0)
            .and_then(|s| serde_json::from_str::<CoreKeyword>(&s).ok())
            .map(|k| k.ru);

        let prev_version: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT MAX(version) FROM research_reports WHERE product_key = ? AND is_orphan_draft = 0",
        )
        .bind(product_key)
        .fetch_optional(&mut *conn)
        .await?;
        let previous_report_version = prev_version.and_then(|r| r.0);

        let task_id = format!("t_{}", Uuid::now_v7().simple());
        let now = Utc::now().to_rfc3339();

        let res = sqlx::query(
            r#"INSERT INTO research_tasks (
                task_id, product_key, sku, title_ru, core_keyword_ru, status, priority,
                user_note, previous_report_version, created_at, updated_at
               ) VALUES (?, ?, ?, ?, ?, 'queued', ?, ?, ?, ?, ?)"#,
        )
        .bind(&task_id)
        .bind(product_key)
        .bind(&sku)
        .bind(&title_ru)
        .bind(&core_keyword_ru)
        .bind(priority)
        .bind(&user_note)
        .bind(previous_report_version)
        .bind(&now)
        .bind(&now)
        .execute(&mut *conn)
        .await;

        match res {
            Ok(_) => Ok(ResearchTaskView {
                task_id,
                product_key: product_key.to_string(),
                sku,
                title_ru,
                title_zh,
                core_keyword_ru,
                status: "queued".to_string(),
                priority,
                step: None,
                progress_pct: 0,
                attempts: 0,
                last_error: None,
                created_at: now.clone(),
                updated_at: now,
                latest_version: previous_report_version,
                latest_verdict: None,
                latest_verdict_label: None,
            }),
            Err(sqlx::Error::Database(db_err)) if db_err.message().contains("UNIQUE") => Err(
                CoreError::Conflict("该商品已在深度调研队列中，无需重复提交".to_string()),
            ),
            Err(e) => Err(CoreError::Database(e)),
        }
    }
}
