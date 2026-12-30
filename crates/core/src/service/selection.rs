use super::{AppService, CoreResult};
use crate::models::{
    pass_reason_label, AppSettings, ExploreCardItem, RejectedHotItem, SelectionFunnel,
    TodayQueueResponse,
};
use chrono::{NaiveDate, Utc};
use serde::de::DeserializeOwned;
use sqlx::{sqlite::SqliteRow, Row};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Older recommendations supplement the latest run. Neither the history page's
/// display limit nor the watchlist is a source of recommendation dates.
#[derive(Default)]
pub struct SelectionArchive {
    pub timezone: String,
    pub cards: Vec<ExploreCardItem>,
    pub batches: BTreeMap<NaiveDate, SelectionBatch>,
    pub dates: BTreeSet<NaiveDate>,
    pub pending: usize,
    newest: Vec<usize>,
}

impl SelectionArchive {
    /// Build the default, all-dates index once at load time. Cards are ordered
    /// by descending run date, then by rank within each run.
    pub fn index_cards(&mut self, latest: &[ExploreCardItem]) {
        self.newest.clear();
        self.dates.clear();
        self.pending = 0;
        for batch in self.batches.values_mut() {
            batch.count = 0;
        }
        let mut seen = HashSet::with_capacity(latest.len() + self.cards.len());
        for (i, card) in latest.iter().chain(&self.cards).enumerate() {
            if let Some(day) = card.run_date {
                self.dates.insert(day);
                if let Some(batch) = self.batches.get_mut(&day) {
                    batch.count += 1;
                }
            }
            if seen.insert(&card.product_key) {
                self.pending += usize::from(card.current_decision.is_none());
                if i >= latest.len() {
                    self.newest.push(i - latest.len());
                }
            }
        }
    }

    pub fn newest_older_cards(&self) -> impl Iterator<Item = &ExploreCardItem> {
        self.newest.iter().map(|&i| &self.cards[i])
    }

    pub fn cards_between(&self, first: NaiveDate, last: NaiveDate) -> &[ExploreCardItem] {
        if first > last {
            return &[];
        }
        let start = self.cards.partition_point(|c| c.run_date > Some(last));
        let end = self.cards.partition_point(|c| c.run_date >= Some(first));
        &self.cards[start..end]
    }
}

pub struct SelectionBatch {
    pub funnel: Option<SelectionFunnel>,
    pub rejected_hot: Vec<RejectedHotItem>,
    pub notes: Vec<String>,
    pub requested: i64,
    pub outcome: Option<crate::models::RunOutcome>,
    pub status: String,
    pub count: usize,
}

impl AppService {
    pub async fn selection_snapshot(&self) -> CoreResult<(TodayQueueResponse, SelectionArchive)> {
        let settings = self.get_settings().await?;
        let prefs = self.assistant_preferences().await?;
        let mut archive = SelectionArchive {
            timezone: prefs.selection_timezone(&settings.timezone).to_owned(),
            ..Default::default()
        };
        let queue = self.latest_queue(&settings).await?;
        let Some(latest) = queue.run_date.as_deref() else {
            return Ok((queue, archive));
        };
        let batches = sqlx::query(
            "SELECT run_date, status, requested, message, outcome_json, funnel_json, rejected_hot_json, notes_json
             FROM rec_runs WHERE run_date < ?",
        )
        .bind(latest)
        .fetch_all(self.db.pool())
        .await?;
        for row in batches {
            let Some(date) = parsed_date(&row) else {
                continue;
            };
            archive.batches.insert(
                date,
                SelectionBatch {
                    funnel: json(&row, "funnel_json"),
                    rejected_hot: json(&row, "rejected_hot_json").unwrap_or_default(),
                    notes: json(&row, "notes_json").unwrap_or_default(),
                    requested: row.get("requested"),
                    outcome: super::selection_outcome::from_row(&row),
                    status: row.get("status"),
                    count: 0,
                },
            );
        }
        if !archive.batches.is_empty() {
            archive.cards = self
                .selection_cards(CardQuery::Before(latest), &settings)
                .await?;
        }
        archive.index_cards(&queue.all_items);
        Ok((queue, archive))
    }
}

pub(super) enum CardQuery<'a> {
    On(&'a str),
    History(&'a str),
    Before(&'a str),
    Watch,
}

impl AppService {
    /// Hydrate a range in one query. Scores and sales are from the same
    /// selection day. Decisions and research reports always belong to the SKU.
    pub(super) async fn selection_cards(
        &self,
        scope: CardQuery<'_>,
        settings: &AppSettings,
    ) -> CoreResult<Vec<ExploreCardItem>> {
        self.session.check()?;
        let (source, snapshot, predicate, param) = match scope {
            // Scan the run-date index once for all watched SKUs. A watch can
            // outlive its original run, so keep a row even with no recommendation.
            CardQuery::Watch => (
                r#"FROM (
                    WITH watched AS (
                        SELECT DISTINCT product_key FROM decisions WHERE undone = 0 AND action = 'watch'
                    )
                    SELECT product_key, MAX(run_date) AS run_date FROM (
                        SELECT product_key, NULL AS run_date FROM watched
                        UNION ALL
                        SELECT product_key, run_date FROM recommendations
                        WHERE product_key IN (SELECT product_key FROM watched)
                    ) GROUP BY product_key
                ) w
                JOIN products p ON p.product_key = w.product_key
                LEFT JOIN recommendations r ON r.product_key = w.product_key AND r.run_date = w.run_date"#,
                "(SELECT MAX(snapshot_date) FROM product_snapshots WHERE product_key = p.product_key)",
                "WHERE d.action = 'watch' ORDER BY d.decided_at, p.product_key",
                None,
            ),
            CardQuery::On(date) | CardQuery::Before(date) | CardQuery::History(date) => (
                "FROM recommendations r JOIN products p ON p.product_key = r.product_key",
                "r.run_date",
                if !matches!(scope, CardQuery::Before(_)) {
                    "WHERE r.run_date = ? ORDER BY r.rank, r.rowid"
                } else {
                    "WHERE r.run_date < ? ORDER BY r.run_date DESC, r.rank, r.rowid"
                },
                Some(date),
            ),
        };
        let sales = match scope {
            CardQuery::History(_) | CardQuery::Before(_) => "r.sales_30d_at_selection",
            CardQuery::On(_) | CardQuery::Watch => "s.sales_30d",
        };
        // All SQL fragments above are constants. The day is bound separately.
        let sql = format!(
            r#"
            SELECT p.product_key, p.sku, p.ozon_url, p.title_ru, p.title_zh,
                   COALESCE(r.category_at_selection, r.category_id, p.category) AS category,
                   p.image_urls, p.cached_images, p.launch_date, p.weight_g, p.seller_type, p.fulfillment,
                   r.run_date, r.purchase_ceiling_cny, r.tier, r.total_score, r.scores_json,
                   r.core_keyword_json, r.long_tail_json, r.reasons_json, r.risks_json,
                   r.precedents_json, r.est_json, r.resurfaced_reason, r.feedback_adjustments_json,
                   r.tags_json, r.warn_tags_json,
                   s.price_rub, {sales} AS sales_30d, s.sales_growth_pct, s.revenue_30d_rub, s.rating,
                   s.reviews, s.sellers, s.gross_margin_pct,
                   prev.sales_30d AS old_sales, prev.price_rub AS old_price,
                   prev.sellers AS old_sellers, prev.rating AS old_rating,
                   d.action, d.reason_code, d.decided_at, report.verdict, report.verdict_label
            {source}
            LEFT JOIN product_snapshots s ON s.product_key = p.product_key AND s.snapshot_date = {snapshot}
            LEFT JOIN product_snapshots prev ON prev.product_key = p.product_key AND prev.snapshot_date = (
                SELECT MAX(snapshot_date) FROM product_snapshots
                WHERE product_key = p.product_key AND snapshot_date < s.snapshot_date
            )
            LEFT JOIN decisions d ON d.rowid = (
                SELECT rowid FROM decisions WHERE product_key = p.product_key AND undone = 0
                ORDER BY decided_at DESC, rowid DESC LIMIT 1
            )
            LEFT JOIN research_reports report ON report.rowid = (
                SELECT rowid FROM research_reports WHERE product_key = p.product_key AND is_orphan_draft = 0
                ORDER BY version DESC LIMIT 1
            )
            {predicate}"#
        );
        let mut query = sqlx::query(&sql);
        if let Some(date) = param {
            query = query.bind(date);
        }
        let today = Utc::now().date_naive();
        Ok(query
            .map(|row| card(&row, settings, today))
            .fetch_all(self.db.pool())
            .await?)
    }
}

fn json<T: DeserializeOwned>(row: &SqliteRow, key: &str) -> Option<T> {
    serde_json::from_str(row.get::<Option<&str>, _>(key)?).ok()
}

fn parsed_date(row: &SqliteRow) -> Option<NaiveDate> {
    row.get::<Option<&str>, _>("run_date")?.parse().ok()
}

fn card(row: &SqliteRow, settings: &AppSettings, today: NaiveDate) -> ExploreCardItem {
    let price_rub: Option<f64> = row.get("price_rub");
    let sales_30d: Option<i64> = row.get("sales_30d");
    let rating: Option<f64> = row.get("rating");
    let sellers: Option<i64> = row.get("sellers");
    let image_urls: Vec<String> = json(row, "image_urls").unwrap_or_default();
    let cached_images: Vec<String> = json(row, "cached_images").unwrap_or_default();
    let data_incomplete = price_rub.is_none()
        || sales_30d.is_none()
        || (image_urls.is_empty() && cached_images.is_empty());
    let current_decision: Option<String> = row.get("action");
    let is_watchlisted = current_decision.as_deref() == Some("watch");
    let watch_days = row
        .get::<Option<&str>, _>("decided_at")
        .filter(|_| is_watchlisted)
        .and_then(|date| date.get(..10)?.parse::<NaiveDate>().ok())
        .map(|date| (today - date).num_days().max(0));
    let latest_verdict = row.get::<Option<String>, _>("verdict");
    let delta_sales_pct = sales_30d
        .zip(row.get::<Option<i64>, _>("old_sales"))
        .filter(|(_, old)| *old > 0)
        .map(|(sales, old)| ((sales - old) as f64 / old as f64 * 1000.).round() / 10.);
    ExploreCardItem {
        run_date: parsed_date(row),
        product_key: row.get("product_key"),
        sku: row.get("sku"),
        ozon_url: row.get("ozon_url"),
        title_ru: row.get("title_ru"),
        title_zh: row.get("title_zh"),
        category: row.get("category"),
        image_urls,
        cached_images,
        is_watchlisted,
        watch_days,
        watch_overdue: watch_days.is_some_and(|days| days >= settings.watch_remind_days),
        delta_sales_pct,
        delta_price_rub: price_rub
            .zip(row.get::<Option<f64>, _>("old_price"))
            .map(|(a, b)| (a - b).round()),
        delta_sellers: sellers
            .zip(row.get::<Option<i64>, _>("old_sellers"))
            .map(|(a, b)| a - b),
        delta_rating: rating
            .zip(row.get::<Option<f64>, _>("old_rating"))
            .map(|(a, b)| ((a - b) * 100.).round() / 100.),
        price_rub,
        price_cny: price_rub
            .map(|price| (price / settings.economics.fx_rub_per_cny.max(0.01)).round()),
        sales_30d,
        sales_growth_pct: row.get("sales_growth_pct"),
        revenue_30d_rub: row.get("revenue_30d_rub"),
        rating,
        reviews: row.get("reviews"),
        launch_date: row.get("launch_date"),
        weight_g: row.get("weight_g"),
        seller_type: row.get("seller_type"),
        fulfillment: row.get("fulfillment"),
        gross_margin_pct: row.get("gross_margin_pct"),
        purchase_ceiling_cny: row.get("purchase_ceiling_cny"),
        tier: row
            .get::<Option<String>, _>("tier")
            .unwrap_or_else(|| "watch".to_string()),
        total_score: row.get::<Option<f64>, _>("total_score").unwrap_or_default(),
        scores: json(row, "scores_json"),
        core_keyword: json(row, "core_keyword_json"),
        long_tail: json(row, "long_tail_json").unwrap_or_default(),
        reasons: json(row, "reasons_json").unwrap_or_default(),
        risks: json(row, "risks_json").unwrap_or_default(),
        precedents: json(row, "precedents_json").unwrap_or_default(),
        est: json(row, "est_json"),
        resurfaced_reason: row.get("resurfaced_reason"),
        feedback_adjustments: json(row, "feedback_adjustments_json").unwrap_or_default(),
        tags: json(row, "tags_json").unwrap_or_default(),
        warn_tags: json(row, "warn_tags_json").unwrap_or_default(),
        current_decision,
        current_decision_reason: row
            .get::<Option<&str>, _>("reason_code")
            .map(|code| pass_reason_label(Some(code))),
        has_research_report: latest_verdict.is_some(),
        latest_verdict,
        latest_verdict_label: row.get("verdict_label"),
        data_incomplete,
    }
}
