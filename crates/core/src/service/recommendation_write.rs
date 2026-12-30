use super::eligibility::{valid_key, Reason};
use super::selection_check::{Attempt, LiveCheck};
use super::*;
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

struct Batch<'a> {
    date: &'a str,
    attempt_id: &'a str,
    batch_id: &'a str,
    digest: String,
}

impl<'a> Batch<'a> {
    fn from_request(req: &'a SaveRecommendationsRequest) -> CoreResult<Option<Self>> {
        match (req.attempt_id.as_deref(), req.batch_id.as_deref()) {
            (None, None) => Ok(None),
            (Some(attempt_id), Some(batch_id))
                if !batch_id.is_empty()
                    && batch_id.len() <= 128
                    && batch_id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
            {
                let digest = hex::encode(Sha256::digest(serde_json::to_vec(req)?));
                Ok(Some(Self {
                    date: &req.run_date,
                    attempt_id,
                    batch_id,
                    digest,
                }))
            }
            _ => Err(CoreError::Validation(
                "请同时提供 attempt_id 和有效的 batch_id（1 至 128 位字母数字或 -_.）".into(),
            )),
        }
    }

    async fn receipt(
        &self,
        conn: &mut SqliteConnection,
    ) -> CoreResult<Option<SaveRecommendationsResponse>> {
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT content_digest,receipt_json FROM recommendation_batches
             WHERE run_date=? AND attempt_id=? AND batch_id=?",
        )
        .bind(self.date)
        .bind(self.attempt_id)
        .bind(self.batch_id)
        .fetch_optional(conn)
        .await?;
        match row {
            None => Ok(None),
            Some((digest, json)) if digest == self.digest => Ok(Some(serde_json::from_str(&json)?)),
            Some(_) => Err(CoreError::Conflict(
                "该批次已提交不同内容，补选请使用新 batch_id".into(),
            )),
        }
    }

    async fn record(
        &self,
        conn: &mut SqliteConnection,
        result: &SaveRecommendationsResponse,
    ) -> CoreResult<()> {
        sqlx::query(
            "INSERT INTO recommendation_batches(
                 run_date,attempt_id,batch_id,content_digest,added_count,receipt_json
             ) VALUES (?,?,?,?,?,?)",
        )
        .bind(self.date)
        .bind(self.attempt_id)
        .bind(self.batch_id)
        .bind(&self.digest)
        .bind(result.added_count as i64)
        .bind(serde_json::to_string(result)?)
        .execute(conn)
        .await?;
        Ok(())
    }
}

fn priority(tier: &str) -> u8 {
    match tier {
        "main" => 0,
        "early" => 1,
        "secondary" => 2,
        "watch" => 3,
        _ => 4,
    }
}

fn ordered_items(req: &SaveRecommendationsRequest, attempt: &Attempt) -> Vec<(usize, f64)> {
    let mut items: Vec<_> = req
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let s = &item.scores;
            let score = if let Some(w) = attempt.weights {
                [
                    s.demand, s.trend, s.comp, s.proof, s.after, s.window, s.ship,
                ]
                .into_iter()
                .zip(w.values())
                .map(|(s, w)| s * f64::from(w))
                .sum::<f64>()
                    / 100.
            } else {
                item.total_score
            };
            (i, score)
        })
        .collect();
    // Legacy submissions are already ranked and have no frozen weight snapshot.
    if attempt.weights.is_none() {
        return items;
    }
    items.sort_by(|(i, a), (j, b)| {
        priority(&req.items[*i].tier)
            .cmp(&priority(&req.items[*j].tier))
            .then_with(|| b.total_cmp(a))
    });
    items
}

impl AppService {
    pub async fn save_recommendations(
        &self,
        req: SaveRecommendationsRequest,
        caller: &str,
    ) -> CoreResult<SaveRecommendationsResponse> {
        self.ensure_writable()?;
        let batch = Batch::from_request(&req)?;
        let attempt = if let Some(b) = &batch {
            let frozen = self.attempt(b.attempt_id, caller)?;
            if frozen.policy.date.to_string() != req.run_date
                || frozen.scope.requested != req.requested
            {
                return Err(CoreError::Conflict(
                    "请按本轮 daily_plan 的日期和目标数量提交".into(),
                ));
            }
            let mut conn = self.db.pool().acquire().await?;
            if let Some(saved) = b.receipt(&mut conn).await? {
                return Ok(saved);
            }
            frozen
        } else {
            Arc::new(Attempt::legacy(self, &req).await?)
        };
        let candidates: Vec<_> = req.items.iter().map(SelectionCandidate::from).collect();
        let ordered = ordered_items(&req, &attempt);
        let mut images = HashMap::new();
        if let Some(cache) = &self.images {
            // No SQLite write lock or open transaction while fetching images.
            let mut seen = HashSet::new();
            for &(i, _) in &ordered {
                let item = &req.items[i];
                if valid_key(&item.product_key, &item.sku)
                    && seen.insert(&item.product_key)
                    && !item.image_urls.is_empty()
                {
                    images.insert(i, cache.cache_product_images(&item.image_urls, 6).await);
                }
            }
        }

        self.ensure_writable()?;
        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        if let Some(b) = &batch {
            if let Some(saved) = b.receipt(&mut tx).await? {
                tx.rollback().await?;
                return Ok(saved);
            }
        }
        let latest = sqlx::query("SELECT run_id,latest_attempt_id FROM rec_runs WHERE run_date=?")
            .bind(&req.run_date)
            .fetch_optional(&mut *tx)
            .await?;
        let run_id = if let Some(row) = latest {
            let id: Option<&str> = row.get("latest_attempt_id");
            if id > req.attempt_id.as_deref() {
                return Err(CoreError::Conflict(
                    "已有更新的选品结果，请重新读取每日配置".into(),
                ));
            }
            row.get("run_id")
        } else {
            format!("run_{}", req.run_date.replace('-', ""))
        };

        let mut check = LiveCheck::load(&mut tx, &attempt, &candidates).await?;
        let now = Utc::now().to_rfc3339();
        let mut rank: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(rank),0) FROM recommendations WHERE run_date=?",
        )
        .bind(&req.run_date)
        .fetch_one(&mut *tx)
        .await?;
        let mut warnings = Vec::new();
        let mut added_count = 0;
        let mut updated_count = 0;
        let mut item_results = Vec::with_capacity(candidates.len());
        let writer = RowWriter {
            attempt: &attempt,
            run_id: &run_id,
            date: &req.run_date,
            now: &now,
        };
        for (i, score) in ordered {
            let verdict = check.evaluate(i, &candidates[i]);
            let item = &req.items[i];
            let action = if verdict.eligible {
                rank += 1;
                check.quota.record(
                    &item.product_key,
                    verdict
                        .category_id
                        .as_deref()
                        .or(verdict.target_rule_id.as_deref()),
                );
                added_count += 1;
                WriteAction::Added
            } else if verdict.reason == Reason::AlreadySelected {
                updated_count += 1;
                WriteAction::Updated
            } else {
                WriteAction::Skipped
            };
            if action != WriteAction::Skipped {
                if item.image_urls.is_empty() {
                    warnings.push(format!("{} missing image_urls", item.product_key));
                }
                let data = RowInput {
                    item,
                    rank,
                    score,
                    verdict: &verdict,
                    cached_images: images.get(&i).map_or(&[][..], Vec::as_slice),
                };
                writer.upsert(&mut tx, data).await?;
            } else if batch.is_none() {
                warnings.push(format!("Item #{i} skipped ({:?})", verdict.reason));
            }
            item_results.push(RecommendationResult {
                check: verdict,
                action,
            });
        }
        item_results.sort_unstable_by_key(|r| r.check.index);
        let result = SaveRecommendationsResponse {
            ok: true,
            run_id,
            saved_count: added_count + updated_count,
            added_count,
            updated_count,
            warnings,
            item_results,
            daily_plan: check.quota.plan().clone(),
        };
        let status =
            selection_outcome::store_report(&mut tx, &req, &attempt.scope, &result, &now).await?;
        if let Some(b) = batch {
            b.record(&mut tx, &result).await?;
        }
        Self::heartbeat_on(
            &mut tx,
            caller,
            "daily",
            "save_recommendations",
            status,
            None,
        )
        .await?;
        self.ensure_writable()?;
        tx.commit().await?;
        let _ = self
            .log_audit(
                caller,
                "save_recommendations",
                Some(&req.run_date),
                "ok",
                Some(&format!("saved {}", result.saved_count)),
            )
            .await;
        self.emit(AppEvent::RecommendationsUpdated {
            run_date: req.run_date,
            count: result.daily_plan.day_total as usize,
        });
        Ok(result)
    }
}

struct RowWriter<'a> {
    attempt: &'a Attempt,
    run_id: &'a str,
    date: &'a str,
    now: &'a str,
}

struct RowInput<'a> {
    item: &'a RecItemInput,
    rank: i64,
    score: f64,
    verdict: &'a CandidateCheck,
    cached_images: &'a [String],
}

fn number(n: i64) -> String {
    let raw = n.to_string();
    let mut result = String::new();
    for (index, c) in raw.chars().enumerate() {
        if index > 0 && (raw.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

fn reentry(verdict: &CandidateCheck, sales: Option<i64>) -> Option<String> {
    if verdict.reason != Reason::SalesGrowth {
        return None;
    }
    let date = verdict.previous_run_date.as_deref()?;
    let source = if verdict.previous_from_snapshot {
        "（历史快照）"
    } else {
        ""
    };
    let (a, b) = verdict.previous_sales_30d.zip(sales)?;
    let pct = format!("{:.2}", (b - a) as f64 * 100. / a as f64);
    let pct = pct.trim_end_matches('0').trim_end_matches('.');
    Some(format!(
        "复推 · 上次 {date}{source} · 月销 {} → {} 件（+{pct}%）",
        number(a),
        number(b)
    ))
}

impl RowWriter<'_> {
    async fn upsert(&self, conn: &mut SqliteConnection, data: RowInput<'_>) -> CoreResult<()> {
        let RowInput {
            item,
            rank,
            score,
            verdict,
            cached_images,
        } = data;
        let ozon_url = item
            .ozon_url
            .clone()
            .unwrap_or_else(|| format!("https://www.ozon.ru/product/{}/", item.sku));

        sqlx::query(
            r#"INSERT INTO products (
                product_key, sku, title_ru, title_zh, category, ozon_url,
                image_urls, cached_images, weight_g, launch_date, seller_type,
                fulfillment, first_seen_at, updated_at
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT(product_key) DO UPDATE SET
                title_ru = excluded.title_ru,
                title_zh = COALESCE(excluded.title_zh, products.title_zh),
                category = COALESCE(excluded.category, products.category),
                ozon_url = excluded.ozon_url,
                image_urls = CASE WHEN excluded.image_urls != '[]' THEN excluded.image_urls ELSE products.image_urls END,
                cached_images = CASE WHEN excluded.cached_images != '[]' THEN excluded.cached_images ELSE products.cached_images END,
                weight_g = COALESCE(excluded.weight_g, products.weight_g),
                launch_date = COALESCE(excluded.launch_date, products.launch_date),
                seller_type = COALESCE(excluded.seller_type, products.seller_type),
                fulfillment = COALESCE(excluded.fulfillment, products.fulfillment),
                updated_at = excluded.updated_at"#,
        )
        .bind(&item.product_key)
        .bind(&item.sku)
        .bind(&item.title_ru)
        .bind(&item.title_zh)
        .bind(&item.category)
        .bind(&ozon_url)
        .bind(serde_json::to_string(&item.image_urls)?)
        .bind(serde_json::to_string(cached_images)?)
        .bind(item.weight_g)
        .bind(&item.launch_date)
        .bind(&item.seller_type)
        .bind(&item.fulfillment)
        .bind(self.date)
        .bind(self.now)
        .execute(&mut *conn)
        .await?;

        // Save today's snapshot
        sqlx::query(
            r#"INSERT INTO product_snapshots (
                product_key, snapshot_date, price_rub, sales_30d, sales_growth_pct,
                revenue_30d_rub, rating, reviews, gross_margin_pct, source, created_at
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'seerfar', ?)
               ON CONFLICT(product_key, snapshot_date) DO UPDATE SET
                price_rub = COALESCE(excluded.price_rub,product_snapshots.price_rub),
                sales_30d = COALESCE(excluded.sales_30d,product_snapshots.sales_30d),
                sales_growth_pct = COALESCE(excluded.sales_growth_pct,product_snapshots.sales_growth_pct),
                revenue_30d_rub = COALESCE(excluded.revenue_30d_rub,product_snapshots.revenue_30d_rub),
                rating = COALESCE(excluded.rating,product_snapshots.rating),
                reviews = COALESCE(excluded.reviews,product_snapshots.reviews),
                gross_margin_pct = COALESCE(excluded.gross_margin_pct,product_snapshots.gross_margin_pct)"#,
        )
        .bind(&item.product_key)
        .bind(self.date)
        .bind(item.price_rub)
        .bind(item.sales_30d)
        .bind(item.sales_growth_pct)
        .bind(item.revenue_30d_rub)
        .bind(item.rating)
        .bind(item.reviews)
        .bind(item.gross_margin_pct)
        .bind(self.now)
        .execute(&mut *conn)
        .await?;

        // Compute purchase ceiling if Skill omitted est
        let est = item.est.clone().or_else(|| {
            let price = item.price_rub?;
            let weight = item.weight_g.unwrap_or(350.0);
            let ret = item
                .core_keyword
                .as_ref()
                .and_then(|k| k.return_rate_pct)
                .unwrap_or(12.0);
            let calc = calculate_purchase_ceiling(
                &self.attempt.economics,
                Some(&self.attempt.calibration),
                item.category.as_deref(),
                price,
                weight,
                ret,
            );
            Some(EconomicsEstimate {
                logistics_group: calc.logistics_group,
                logistics_cny: calc.logistics_cny,
                purchase_ceiling_cny: calc.purchase_ceiling_cny,
                assumptions_note: Some(calc.assumptions_note),
            })
        });
        let ceiling = est.as_ref().map(|e| e.purchase_ceiling_cny);

        sqlx::query(
            r#"INSERT INTO recommendations (
                    run_id, run_date, product_key, rank, tier, total_score, scores_json,
                    core_keyword_json, long_tail_json, reasons_json, risks_json, precedents_json,
                    est_json, purchase_ceiling_cny, resurfaced_reason, feedback_adjustments_json,
                    tags_json, warn_tags_json, created_at, sales_30d_at_selection,category_id,
                    target_rule_id,previous_run_date,previous_sales_30d,category_at_selection
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(run_date, product_key) DO UPDATE SET
                    tier = excluded.tier,
                    total_score = excluded.total_score,
                    scores_json = excluded.scores_json,
                    core_keyword_json = COALESCE(excluded.core_keyword_json, recommendations.core_keyword_json),
                    long_tail_json = excluded.long_tail_json,
                    reasons_json = excluded.reasons_json,
                    risks_json = excluded.risks_json,
                    precedents_json = excluded.precedents_json,
                    est_json = excluded.est_json,
                    purchase_ceiling_cny = excluded.purchase_ceiling_cny,
                    feedback_adjustments_json = excluded.feedback_adjustments_json,
                    tags_json = excluded.tags_json,
                    warn_tags_json = excluded.warn_tags_json"#,
        )
        .bind(self.run_id)
        .bind(self.date)
        .bind(&item.product_key)
        .bind(rank)
        .bind(&item.tier)
        .bind(score)
        .bind(serde_json::to_string(&item.scores)?)
        .bind(
            item.core_keyword
                .as_ref()
                .filter(|keyword| !keyword.ru.trim().is_empty())
                .map(serde_json::to_string)
                .transpose()?,
        )
        .bind(serde_json::to_string(&item.long_tail)?)
        .bind(serde_json::to_string(&item.reasons)?)
        .bind(serde_json::to_string(&item.risks)?)
        .bind(serde_json::to_string(&item.precedents)?)
        .bind(est.as_ref().map(serde_json::to_string).transpose()?)
        .bind(ceiling)
        .bind(reentry(verdict, item.sales_30d))
        .bind(serde_json::to_string(&item.feedback_adjustments)?)
        .bind(serde_json::to_string(&item.tags)?)
        .bind(serde_json::to_string(&item.warn_tags)?)
        .bind(self.now)
        .bind(item.sales_30d)
        .bind(&verdict.category_id)
        .bind(&verdict.target_rule_id)
        .bind(&verdict.previous_run_date)
        .bind(verdict.previous_sales_30d)
        .bind(&item.category)
        .execute(&mut *conn)
        .await?;

        Ok(())
    }
}
