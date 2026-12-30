pub use crate::category_scope::{SelectionPreferencesResponse, TargetCategoryRule};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Allowed pass reason codes matching section 4.3 & mcp-contract.md
pub const PASS_REASON_CODES: &[(&str, &str)] = &[
    ("low_margin", "利润不够"),
    ("logistics", "物流不划算（超重 / 超价格档）"),
    ("ip_risk", "侵权或品牌风险"),
    ("certification", "需要认证或资质"),
    ("competition", "竞争太激烈"),
    ("season", "季节不对"),
    ("duplicate", "和已有货盘或在售商品重复"),
    ("other", "其他（必须填写说明）"),
];

pub const DEFAULT_INSIGHT_INTERVAL_DAYS: i64 = 7;

fn default_insight_interval_days() -> i64 {
    DEFAULT_INSIGHT_INTERVAL_DAYS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub rec_count: i64,
    #[serde(default, deserialize_with = "crate::scoring::read_setting")]
    pub scoring: crate::scoring::ScoringConfig,
    pub pass_cooldown_days: i64,
    pub resurface_sales_growth_pct: f64,
    pub watch_remind_days: i64,
    #[serde(default = "default_insight_interval_days")]
    pub insight_interval_days: i64,
    pub max_running: i64,
    pub timezone: String,
    pub confirm_credential_dispatch: bool,
    pub autostart: bool,
    #[serde(default)]
    pub category_scope_enabled: bool,
    #[serde(default)]
    pub target_categories: Vec<TargetCategoryRule>,
    #[serde(default)]
    pub custom_preferences: String,
    pub economics: EconomicsConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            rec_count: 30,
            scoring: Default::default(),
            pass_cooldown_days: 90,
            resurface_sales_growth_pct: 50.0,
            watch_remind_days: 14,
            insight_interval_days: DEFAULT_INSIGHT_INTERVAL_DAYS,
            max_running: 1,
            timezone: "Asia/Shanghai".to_string(),
            confirm_credential_dispatch: false,
            autostart: true,
            category_scope_enabled: false,
            target_categories: Vec::new(),
            custom_preferences: String::new(),
            economics: EconomicsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommissionRule {
    pub category_match: String,
    pub price_max_rub: Option<f64>,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogisticsGroup {
    pub name: String,
    pub max_weight_g: f64,
    pub max_price_rub: Option<f64>,
    pub base_cny: f64,
    pub per_g_cny: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformLogisticsFee {
    pub pct: f64,
    pub min_rub: f64,
    pub max_rub: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomicsConfig {
    pub fx_rub_per_cny: f64,
    pub commission_table: Vec<CommissionRule>,
    pub logistics_groups: Vec<LogisticsGroup>,
    pub platform_logistics_fee: PlatformLogisticsFee,
    pub ads_pct: f64,
    pub payout_fx_pct: f64,
    pub target_margin_pct: f64,
    pub return_loss_factor: f64,
    pub updated_at: String,
}

impl Default for EconomicsConfig {
    fn default() -> Self {
        Self {
            fx_rub_per_cny: 12.44,
            commission_table: vec![
                CommissionRule {
                    category_match: "*".to_string(),
                    price_max_rub: Some(1500.0),
                    pct: 12.0,
                },
                CommissionRule {
                    category_match: "*".to_string(),
                    price_max_rub: None,
                    pct: 15.0,
                },
            ],
            logistics_groups: vec![
                LogisticsGroup {
                    name: "Extra Small".to_string(),
                    max_weight_g: 500.0,
                    max_price_rub: Some(1500.0),
                    base_cny: 3.37,
                    per_g_cny: 0.0281,
                },
                LogisticsGroup {
                    name: "Budget".to_string(),
                    max_weight_g: 2000.0,
                    max_price_rub: Some(1500.0),
                    base_cny: 25.83,
                    per_g_cny: 0.0191,
                },
                LogisticsGroup {
                    name: "Small".to_string(),
                    max_weight_g: 2000.0,
                    max_price_rub: Some(7000.0),
                    base_cny: 17.97,
                    per_g_cny: 0.0281,
                },
                LogisticsGroup {
                    name: "Big".to_string(),
                    max_weight_g: 25000.0,
                    max_price_rub: None,
                    base_cny: 40.44,
                    per_g_cny: 0.0191,
                },
            ],
            platform_logistics_fee: PlatformLogisticsFee {
                pct: 2.0,
                min_rub: 15.0,
                max_rub: 200.0,
            },
            ads_pct: 8.0,
            payout_fx_pct: 2.0,
            target_margin_pct: 15.0,
            return_loss_factor: 0.1,
            updated_at: "2026-12-14".to_string(),
        }
    }
}

// ============================================================
// MCP Contract DTOs (exact match to references/mcp-contract.md)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResponse {
    pub ok: bool,
    pub client_version: String,
    pub db: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSettings {
    pub rec_count: i64,
    #[serde(default)]
    pub scoring: crate::scoring::ScoringConfig,
    pub pass_cooldown_days: i64,
    pub resurface_sales_growth_pct: f64,
    pub watch_remind_days: i64,
    #[serde(default = "default_insight_interval_days")]
    pub insight_interval_days: i64,
    pub max_running: i64,
    #[serde(default)]
    pub category_scope_enabled: bool,
    #[serde(default)]
    pub target_categories: Vec<TargetCategoryRule>,
    #[serde(default)]
    pub custom_preferences: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcludeEntry {
    pub product_key: String,
    pub reason: String,
    pub reason_code: Option<String>,
    pub decided_at: String,
    pub sales_30d_at_decision: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcludeKeywordEntry {
    pub ru: String,
    pub reason: String,
    pub until: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotBrief {
    pub date: String,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub rating: Option<f64>,
    pub reviews: Option<i64>,
    pub sellers: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistContextItem {
    pub product_key: String,
    pub sku: String,
    pub title_ru: String,
    pub added_at: String,
    pub last_snapshot: Option<SnapshotBrief>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlreadySellingItem {
    pub ozon_product_id: String,
    pub sku: Option<String>,
    pub name: String,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryCalibration {
    pub category: String,
    pub ads_pct: f64,
    pub commission_pct: f64,
    pub logistics_vs_table_pct: f64,
    pub orders: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalibrationData {
    pub by_category: Vec<CategoryCalibration>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierFeedback {
    pub tier: String,
    pub developed: i64,
    pub hit: i64,
    pub hit_rate_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryFeedback {
    pub category: String,
    pub developed: i64,
    pub hit_rate_pct: f64,
    pub margin_gap_pct: Option<f64>,
    pub first_order_days_median: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceBandFeedback {
    pub from_rub: f64,
    pub to_rub: f64,
    pub developed: i64,
    pub hit_rate_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassReasonStat {
    pub code: String,
    pub n: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FeedbackSummary {
    pub by_tier: Vec<TierFeedback>,
    pub by_category: Vec<CategoryFeedback>,
    pub by_price_band: Vec<PriceBandFeedback>,
    pub pass_reasons_30d: Vec<PassReasonStat>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunContextResponse {
    pub run_date: String,
    pub timezone: String,
    pub settings: ContextSettings,
    #[serde(default)]
    pub effective_scoring_weights: crate::scoring::ScoreWeights,
    pub exclude: Vec<ExcludeEntry>,
    pub exclude_keywords: Vec<ExcludeKeywordEntry>,
    pub watchlist: Vec<WatchlistContextItem>,
    pub already_selling: Vec<AlreadySellingItem>,
    pub economics: EconomicsConfig,
    pub calibration: CalibrationData,
    pub feedback: FeedbackSummary,
    pub insight_due: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionLockResponse {
    pub acquired: bool,
    pub holder: String,
    pub until: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialResponse {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotInputItem {
    pub product_key: String,
    pub sku: String,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub sales_growth_pct: Option<f64>,
    pub revenue_30d_rub: Option<f64>,
    pub rating: Option<f64>,
    pub reviews: Option<i64>,
    pub sellers: Option<i64>,
    pub gross_margin_pct: Option<f64>,
    #[serde(default)]
    pub image_urls: Vec<String>,
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "seerfar".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreKeyword {
    pub ru: String,
    pub zh: Option<String>,
    pub monthly_searches: Option<i64>,
    pub search_growth_pct: Option<f64>,
    pub market_space: Option<f64>,
    pub concentration_pct: Option<f64>,
    pub return_rate_pct: Option<f64>,
    pub avg_price_rub: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LongTailKeyword {
    pub ru: String,
    pub zh: Option<String>,
    pub monthly_searches: Option<i64>,
    pub growth_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimensionScores {
    pub demand: f64,
    pub trend: f64,
    pub comp: f64,
    pub proof: f64,
    pub after: f64,
    pub window: f64,
    pub ship: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrecedentItem {
    pub sku: String,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub growth_pct: Option<f64>,
    pub reviews: Option<i64>,
    pub gross_margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomicsEstimate {
    pub logistics_group: String,
    pub logistics_cny: f64,
    pub purchase_ceiling_cny: f64,
    pub assumptions_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecItemInput {
    pub product_key: String,
    pub sku: String,
    pub ozon_url: Option<String>,
    pub title_ru: String,
    pub title_zh: Option<String>,
    pub category: Option<String>,
    #[serde(default)]
    pub image_urls: Vec<String>,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub sales_growth_pct: Option<f64>,
    pub revenue_30d_rub: Option<f64>,
    pub rating: Option<f64>,
    pub reviews: Option<i64>,
    pub launch_date: Option<String>,
    pub weight_g: Option<f64>,
    pub seller_type: Option<String>,
    pub fulfillment: Option<String>,
    pub gross_margin_pct: Option<f64>,
    pub core_keyword: Option<CoreKeyword>,
    #[serde(default)]
    pub long_tail: Vec<LongTailKeyword>,
    pub scores: DimensionScores,
    pub total_score: f64,
    pub tier: String,
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub precedents: Vec<PrecedentItem>,
    pub est: Option<EconomicsEstimate>,
    pub resurfaced_reason: Option<String>,
    #[serde(default)]
    pub feedback_adjustments: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub warn_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedHotItem {
    pub category: String,
    pub evidence: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionFunnel {
    pub categories: Option<i64>,
    pub products: Option<i64>,
    pub reviewed: Option<i64>,
    pub candidates: Option<i64>,
    pub keywords_checked: Option<i64>,
    pub selected: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRecommendationsRequest {
    pub run_date: String,
    pub skill_version: String,
    pub requested: i64,
    pub items: Vec<RecItemInput>,
    #[serde(default)]
    pub rejected_hot: Vec<RejectedHotItem>,
    pub funnel: Option<SelectionFunnel>,
    #[serde(default)]
    pub notes: Vec<String>,
    pub insight: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRecommendationsResponse {
    pub ok: bool,
    pub run_id: String,
    pub saved_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimedResearchTask {
    pub task_id: String,
    pub lease_token: String,
    pub lease_until: String,
    pub product_key: String,
    pub sku: String,
    pub title_ru: String,
    pub core_keyword_ru: Option<String>,
    pub attempt: i64,
    pub priority: i64,
    pub requested_at: String,
    pub user_note: Option<String>,
    pub previous_report_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeartbeatResponse {
    pub ok: bool,
    pub lease_until: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmitReportResponse {
    pub ok: bool,
    pub report_id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryMatchResult {
    pub sku_code: String,
    pub name_cn: String,
    pub name_en: Option<String>,
    pub category: Option<String>,
    pub image_url: Option<String>,
    pub available_stock: i64,
    pub in_transit: i64,
    pub reference_price_cny: Option<f64>,
    pub weight_g: Option<f64>,
    pub dims_cm: Option<[f64; 3]>,
    pub sku_status: String,
    pub dangerous_type: String,
    pub similarity: f64,
    pub match_on: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductHistoryResponse {
    pub snapshots: Vec<SnapshotBrief>,
    pub recommendations: Vec<ProductRecHistoryEntry>,
    pub decisions: Vec<ProductDecisionHistoryEntry>,
    pub reports: Vec<ProductReportHistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductRecHistoryEntry {
    pub date: String,
    pub tier: String,
    pub total_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductDecisionHistoryEntry {
    pub at: String,
    pub action: String,
    pub reason_code: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductReportHistoryEntry {
    pub version: i64,
    pub verdict: String,
    pub at: String,
}

// ============================================================
// UI View Models (used by Tauri IPC commands)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExploreCardItem {
    /// The recommendation's selection day, independent of any later user decision.
    #[serde(default)]
    pub run_date: Option<chrono::NaiveDate>,
    pub product_key: String,
    pub sku: String,
    pub ozon_url: Option<String>,
    pub title_ru: String,
    pub title_zh: Option<String>,
    pub category: Option<String>,
    pub image_urls: Vec<String>,
    pub cached_images: Vec<String>,
    pub is_watchlisted: bool,
    pub watch_days: Option<i64>,
    pub watch_overdue: bool,
    pub delta_sales_pct: Option<f64>,
    pub delta_price_rub: Option<f64>,
    pub delta_sellers: Option<i64>,
    pub delta_rating: Option<f64>,
    pub price_rub: Option<f64>,
    pub price_cny: Option<f64>,
    pub sales_30d: Option<i64>,
    pub sales_growth_pct: Option<f64>,
    pub revenue_30d_rub: Option<f64>,
    pub rating: Option<f64>,
    pub reviews: Option<i64>,
    pub launch_date: Option<String>,
    pub weight_g: Option<f64>,
    pub seller_type: Option<String>,
    pub fulfillment: Option<String>,
    pub gross_margin_pct: Option<f64>,
    pub purchase_ceiling_cny: Option<f64>,
    pub tier: String,
    pub total_score: f64,
    pub scores: Option<DimensionScores>,
    pub core_keyword: Option<CoreKeyword>,
    pub long_tail: Vec<LongTailKeyword>,
    pub reasons: Vec<String>,
    pub risks: Vec<String>,
    pub precedents: Vec<PrecedentItem>,
    pub est: Option<EconomicsEstimate>,
    pub resurfaced_reason: Option<String>,
    pub feedback_adjustments: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub warn_tags: Vec<String>,
    #[serde(default)]
    pub current_decision: Option<String>,
    #[serde(default)]
    pub current_decision_reason: Option<String>,
    #[serde(default)]
    pub has_research_report: bool,
    #[serde(default)]
    pub latest_verdict: Option<String>,
    #[serde(default)]
    pub latest_verdict_label: Option<String>,
    pub data_incomplete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodayQueueResponse {
    pub run_date: Option<String>,
    pub requested: i64,
    pub total_in_queue: usize,
    pub decided_today: usize,
    pub image_display_rate_pct: f64,
    pub items: Vec<ExploreCardItem>,
    #[serde(default)]
    pub all_items: Vec<ExploreCardItem>,
    pub funnel: Option<SelectionFunnel>,
    pub rejected_hot: Vec<RejectedHotItem>,
    pub notes: Vec<String>,
    pub insight: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionInput {
    pub product_key: String,
    pub action: String,
    pub reason_code: Option<String>,
    pub reason_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub decision_id: String,
    pub product_key: String,
    pub action: String,
    pub reason_code: Option<String>,
    pub reason_note: Option<String>,
    pub decided_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchTaskView {
    pub task_id: String,
    pub product_key: String,
    pub sku: String,
    pub title_ru: String,
    pub title_zh: Option<String>,
    pub core_keyword_ru: Option<String>,
    pub status: String,
    pub priority: i64,
    pub step: Option<String>,
    pub progress_pct: i64,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub latest_version: Option<i64>,
    pub latest_verdict: Option<String>,
    pub latest_verdict_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchReportView {
    pub report_id: String,
    pub task_id: String,
    pub product_key: String,
    pub version: i64,
    pub verdict: String,
    pub verdict_label: String,
    pub one_liner: String,
    pub report: Value,
    pub markdown: String,
    pub is_orphan_draft: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchPoolItem {
    pub product_key: String,
    pub sku: String,
    pub title_zh: Option<String>,
    pub title_ru: String,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub delta_sales_pct: Option<f64>,
    pub delta_price_rub: Option<f64>,
    pub watch_days: i64,
    pub overdue: bool,
    pub rating: Option<f64>,
    pub reviews: Option<i64>,
    pub sellers: Option<i64>,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidatePoolItem {
    pub product_key: String,
    pub sku: String,
    pub title_zh: Option<String>,
    pub title_ru: String,
    pub stage: String,
    pub purchase_ceiling_cny: Option<f64>,
    pub reference_cost_cny: Option<f64>,
    pub predicted_margin_pct: Option<f64>,
    pub predicted_sales_30d: Option<i64>,
    pub dxm_sku_code: Option<String>,
    pub ozon_product_id: Option<String>,
    pub notes: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevelopedPoolItem {
    pub product_key: String,
    pub sku: String,
    pub title_zh: Option<String>,
    pub title_ru: String,
    pub stage: String,
    pub dxm_sku_code: Option<String>,
    pub ozon_product_id: Option<String>,
    pub is_paired: bool,
    pub predicted_sales_30d: Option<i64>,
    pub actual_sales_30d: Option<i64>,
    pub predicted_margin_pct: Option<f64>,
    pub actual_margin_pct: Option<f64>,
    pub first_order_days: Option<i64>,
    pub refund_rate_pct: Option<f64>,
    pub actual_ad_drr_pct: Option<f64>,
    pub available_stock: Option<i64>,
    pub hit_status: String,
    pub daily_sales: Vec<DailySalePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailySalePoint {
    pub date: String,
    pub sales_count: i64,
    pub sales_amount: f64,
    pub refund_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevelopedPoolSummary {
    pub tracking_count: usize,
    pub avg_actual_margin_pct: Option<f64>,
    pub avg_predicted_margin_pct: Option<f64>,
    pub unpaired_count: usize,
    pub items: Vec<DevelopedPoolItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub ts: String,
    pub caller: String,
    pub tool_name: String,
    pub target: Option<String>,
    pub result: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialStatusItem {
    pub system: String,
    pub configured: bool,
    pub masked_hint: Option<String>,
    pub token_expires_at: Option<String>,
    pub refresh_token_expires_at: Option<String>,
    pub password_updated_at: Option<String>,
    pub password_rotation_due: bool,
    pub token_expiring_soon: bool,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronStatusItem {
    pub job_type: String,
    pub last_seen_at: Option<String>,
    pub last_tool: Option<String>,
    pub last_status: String,
    pub last_message: Option<String>,
    pub overdue: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealthStatus {
    pub overall: String, // "ok" | "warn"
    pub warnings: Vec<String>,
    pub crons: Vec<CronStatusItem>,
    pub dxm_last_sync: Option<String>,
    pub dxm_item_count: i64,
    pub drive_last_backup: Option<String>,
    pub drive_consecutive_failures: i64,
    pub read_only_lock: Option<DeviceLockInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceLockInfo {
    pub device_id: String,
    pub hostname: String,
    pub heartbeat_at: String,
    pub is_other_device: bool,
}

// ============================================================
// v2.1 History Reports, Market Insight Archive, Passed Pool & HTML Export DTOs
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecRunSummary {
    pub run_id: String,
    pub run_date: String,
    pub requested: i64,
    pub actual_count: i64,
    pub skill_version: String,
    pub status: String,
    pub has_insight: bool,
    pub insight_headline: Option<String>,
    pub tier_counts: HashMap<String, usize>,
    pub decided_count: usize,
    pub researched_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecRunDetailResponse {
    pub run_id: String,
    pub run_date: String,
    pub requested: i64,
    pub actual_count: i64,
    pub skill_version: String,
    pub status: String,
    pub items: Vec<ExploreCardItem>,
    pub funnel: Option<SelectionFunnel>,
    pub rejected_hot: Vec<RejectedHotItem>,
    pub notes: Vec<String>,
    pub insight: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightHistoryEntry {
    pub run_id: String,
    pub run_date: String,
    pub headline: Option<String>,
    pub subline: Option<String>,
    pub insight: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassedPoolItem {
    pub product_key: String,
    pub sku: String,
    pub title_zh: Option<String>,
    pub title_ru: String,
    pub category: Option<String>,
    pub price_rub: Option<f64>,
    pub sales_30d: Option<i64>,
    pub reason_code: Option<String>,
    pub reason_label: String,
    pub reason_note: Option<String>,
    pub decided_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HtmlExportResult {
    pub file_path: String,
    pub file_name: String,
    pub dir_path: String,
    pub size_bytes: u64,
    pub item_count: usize,
    pub report_count: usize,
}

pub fn pass_reason_label(code: Option<&str>) -> String {
    match code {
        Some(c) => PASS_REASON_CODES
            .iter()
            .find(|(k, _)| *k == c)
            .map(|(_, v)| (*v).to_string())
            .unwrap_or_else(|| c.to_string()),
        None => "未填写理由".to_string(),
    }
}
