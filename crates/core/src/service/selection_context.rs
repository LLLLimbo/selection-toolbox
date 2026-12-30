use super::*;

impl AppService {
    // ============================================================
    // MCP Tool 2: get_run_context
    // ============================================================

    pub async fn get_run_context(
        &self,
        purpose: &str,
        caller: &str,
    ) -> CoreResult<RunContextResponse> {
        self.session.check()?;
        let settings = self.get_settings().await?;
        self.build_context(purpose, caller, settings, false).await
    }

    pub(super) async fn build_context(
        &self,
        purpose: &str,
        caller: &str,
        settings: AppSettings,
        compact: bool,
    ) -> CoreResult<RunContextResponse> {
        if purpose != "daily" && purpose != "research" {
            return Err(CoreError::Validation(
                "purpose must be 'daily' or 'research'".to_string(),
            ));
        }

        let prefs = self.assistant_preferences().await?;
        let timezone = prefs.selection_timezone(&settings.timezone).to_owned();
        let today = assistants::selection_date(Utc::now(), &timezone)?;
        let run_date = today.format("%Y-%m-%d").to_string();

        // Active exclude keywords
        let kw_rows = sqlx::query(
            "SELECT keyword_ru, reason, until_date FROM exclude_keywords WHERE until_date >= ?",
        )
        .bind(&run_date)
        .fetch_all(self.db.pool())
        .await?;
        let exclude_keywords: Vec<ExcludeKeywordEntry> = kw_rows
            .into_iter()
            .map(|r| ExcludeKeywordEntry {
                ru: r.get("keyword_ru"),
                reason: r.get("reason"),
                until: r.get("until_date"),
            })
            .collect();

        let exclude = if compact {
            Vec::new()
        } else {
            self.legacy_exclusions().await?
        };
        let watches = sqlx::query(
            "SELECT d.product_key, d.decided_at, p.sku, p.title_ru, s.snapshot_date,
                    s.price_rub,s.sales_30d,s.rating,s.reviews,s.sellers
             FROM decisions d JOIN products p USING(product_key)
             LEFT JOIN product_snapshots s ON s.product_key=d.product_key AND
               s.snapshot_date=(SELECT MAX(snapshot_date) FROM product_snapshots WHERE product_key=d.product_key)
             WHERE d.action='watch' AND d.undone=0 AND d.rowid=(
               SELECT rowid FROM decisions WHERE product_key=d.product_key AND undone=0
               ORDER BY decided_at DESC,rowid DESC LIMIT 1)
             ORDER BY d.decided_at DESC,d.rowid DESC",
        ).fetch_all(self.db.pool()).await?;
        let watchlist = watches
            .into_iter()
            .map(|r| WatchlistContextItem {
                product_key: r.get("product_key"),
                sku: r.get("sku"),
                title_ru: r.get("title_ru"),
                added_at: r.get("decided_at"),
                last_snapshot: r.get::<Option<String>, _>("snapshot_date").map(|date| {
                    SnapshotBrief {
                        date,
                        price_rub: r.get("price_rub"),
                        sales_30d: r.get("sales_30d"),
                        rating: r.get("rating"),
                        reviews: r.get("reviews"),
                        sellers: r.get("sellers"),
                    }
                }),
            })
            .collect();

        // Already selling on Ozon (from Dianxiaomi mirror)
        let selling_rows = sqlx::query(
            "SELECT ozon_product_id, sku, name, category FROM dxm_ozon_listings LIMIT 2000",
        )
        .fetch_all(self.db.pool())
        .await?;
        let already_selling: Vec<AlreadySellingItem> = selling_rows
            .into_iter()
            .map(|r| AlreadySellingItem {
                ozon_product_id: r.get("ozon_product_id"),
                sku: r.get("sku"),
                name: r.get::<Option<String>, _>("name").unwrap_or_default(),
                category: r.get("category"),
            })
            .collect();

        let calibration = self.get_calibration().await?;
        let feedback = self.get_feedback_summary().await?;

        // Configurable market insight cycle: due if no previous insight exists or
        // elapsed days since last saved insight >= configured insight_interval_days.
        let insight_interval_days = settings.insight_interval_days.clamp(1, 90);
        let last_insight_date: (Option<String>,) = sqlx::query_as(
            "SELECT MAX(run_date) FROM rec_runs WHERE insight_json IS NOT NULL AND run_date <= ?",
        )
        .bind(&run_date)
        .fetch_one(self.db.pool())
        .await?;
        let insight_due = match last_insight_date.0.as_deref() {
            None => true,
            Some(last_str) => match NaiveDate::parse_from_str(last_str, "%Y-%m-%d") {
                Ok(last_date) => (today - last_date).num_days() >= insight_interval_days,
                Err(_) => true,
            },
        };

        let _ = self
            .log_audit(caller, "get_run_context", Some(purpose), "ok", None)
            .await;

        Ok(RunContextResponse {
            run_date,
            timezone,
            effective_scoring_weights: settings
                .scoring
                .effective_weights(&feedback.pass_reasons_30d),
            settings: ContextSettings {
                rec_count: settings.rec_count,
                scoring: settings.scoring.for_selection(),
                recommendation_cooldown_days: settings.recommendation_cooldown_days,
                recommendation_growth_pct: settings.recommendation_growth_pct,
                pass_cooldown_days: settings.pass_cooldown_days,
                resurface_sales_growth_pct: settings.resurface_sales_growth_pct,
                watch_remind_days: settings.watch_remind_days,
                insight_interval_days,
                max_running: settings.max_running,
                category_scope_enabled: settings.category_scope_enabled,
                target_categories: settings.target_categories,
                custom_preferences: settings.custom_preferences,
            },
            exclude,
            exclude_keywords,
            watchlist,
            already_selling,
            economics: settings.economics,
            calibration,
            feedback,
            insight_due,
        })
    }

    async fn legacy_exclusions(&self) -> CoreResult<Vec<ExcludeEntry>> {
        // Build exclude list from latest active decision per product + open research tasks + developed pool
        let mut exclude = Vec::new();
        let latest_decisions = self.fetch_latest_active_decisions().await?;

        for (pkey, action, reason_code, decided_at, sales_at_dec) in &latest_decisions {
            match action.as_str() {
                "pass" => {
                    exclude.push(ExcludeEntry {
                        product_key: pkey.clone(),
                        reason: "passed".to_string(),
                        reason_code: reason_code.clone(),
                        decided_at: decided_at.clone(),
                        sales_30d_at_decision: *sales_at_dec,
                    });
                }
                "candidate" => {
                    exclude.push(ExcludeEntry {
                        product_key: pkey.clone(),
                        reason: "candidate".to_string(),
                        reason_code: None,
                        decided_at: decided_at.clone(),
                        sales_30d_at_decision: *sales_at_dec,
                    });
                }
                "research" => {
                    exclude.push(ExcludeEntry {
                        product_key: pkey.clone(),
                        reason: "in_research".into(),
                        decided_at: decided_at.clone(),
                        reason_code: None,
                        sales_30d_at_decision: None,
                    });
                }
                _ => {}
            }
        }

        // Also add developed_products & open research_tasks
        let dev_rows = sqlx::query("SELECT product_key, stage, updated_at FROM developed_products")
            .fetch_all(self.db.pool())
            .await?;
        let existing_keys: HashSet<String> =
            exclude.iter().map(|e| e.product_key.clone()).collect();
        for r in dev_rows {
            let pkey: String = r.get("product_key");
            if !existing_keys.contains(&pkey) {
                let stage: String = r.get("stage");
                let reason = if stage == "developed" || stage == "listed" {
                    "developed"
                } else {
                    "candidate"
                };
                exclude.push(ExcludeEntry {
                    product_key: pkey,
                    reason: reason.to_string(),
                    reason_code: None,
                    decided_at: r.get("updated_at"),
                    sales_30d_at_decision: None,
                });
            }
        }

        let open_research_rows = sqlx::query(
            "SELECT product_key, created_at FROM research_tasks WHERE status IN ('queued', 'running')",
        )
        .fetch_all(self.db.pool())
        .await?;
        for r in open_research_rows {
            exclude.push(ExcludeEntry {
                product_key: r.get("product_key"),
                reason: "in_research".to_string(),
                reason_code: None,
                decided_at: r.get("created_at"),
                sales_30d_at_decision: None,
            });
        }

        Ok(exclude)
    }

    #[allow(clippy::type_complexity)]
    pub(super) async fn fetch_latest_active_decisions(
        &self,
    ) -> CoreResult<Vec<(String, String, Option<String>, String, Option<i64>)>> {
        let rows = sqlx::query(
            r#"SELECT d.product_key, d.action, d.reason_code, d.decided_at, d.sales_30d_at_decision
               FROM decisions d
               WHERE d.undone = 0 AND d.rowid = (
                 SELECT rowid FROM decisions WHERE product_key=d.product_key AND undone=0
                 ORDER BY decided_at DESC, rowid DESC LIMIT 1
               )"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get("product_key"),
                    r.get("action"),
                    r.get("reason_code"),
                    r.get("decided_at"),
                    r.get("sales_30d_at_decision"),
                )
            })
            .collect())
    }
}
