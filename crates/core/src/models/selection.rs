use super::{
    default_insight_interval_days, CoreKeyword, DimensionScores, EconomicsConfig,
    EconomicsEstimate, LongTailKeyword, PrecedentItem, RunContextResponse, TargetCategoryRule,
    DEFAULT_INSIGHT_INTERVAL_DAYS,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const fn default_recommendation_days() -> i64 {
    30
}
pub const fn default_recommendation_growth() -> i64 {
    50
}

// Malformed new preferences must not discard the rest of an existing account.
fn read_days<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(Value::deserialize(d)?
        .as_i64()
        .filter(|n| (1..=365).contains(n))
        .unwrap_or_else(default_recommendation_days))
}

fn read_growth<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(Value::deserialize(d)?
        .as_i64()
        .filter(|n| (1..=500).contains(n))
        .unwrap_or_else(default_recommendation_growth))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub rec_count: i64,
    #[serde(default, deserialize_with = "crate::scoring::read_setting")]
    pub scoring: crate::scoring::ScoringConfig,
    #[serde(
        default = "default_recommendation_days",
        deserialize_with = "read_days"
    )]
    pub recommendation_cooldown_days: i64,
    #[serde(
        default = "default_recommendation_growth",
        deserialize_with = "read_growth"
    )]
    pub recommendation_growth_pct: i64,
    /// Duration of IP keyword exclusions only. Passing a SKU is permanent.
    pub pass_cooldown_days: i64,
    /// Retained for older clients. Never authorizes a passed product.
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
            recommendation_cooldown_days: default_recommendation_days(),
            recommendation_growth_pct: default_recommendation_growth(),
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
pub struct ContextSettings {
    pub rec_count: i64,
    #[serde(default)]
    pub scoring: crate::scoring::ScoringConfig,
    #[serde(
        default = "default_recommendation_days",
        deserialize_with = "read_days"
    )]
    pub recommendation_cooldown_days: i64,
    #[serde(
        default = "default_recommendation_growth",
        deserialize_with = "read_growth"
    )]
    pub recommendation_growth_pct: i64,
    /// Duration of IP keyword exclusions only. Passing a SKU is permanent.
    pub pass_cooldown_days: i64,
    /// Retained for older clients. Never authorizes a passed product.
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
pub struct RecItemInput {
    pub product_key: String,
    pub sku: String,
    pub ozon_url: Option<String>,
    pub title_ru: String,
    pub title_zh: Option<String>,
    pub category: Option<String>,
    pub category_id: Option<String>,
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
    pub attempt_id: Option<String>,
    pub batch_id: Option<String>,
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
    pub added_count: usize,
    pub updated_count: usize,
    pub item_results: Vec<RecommendationResult>,
    pub daily_plan: crate::service::quota::DailyPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SelectionCandidate {
    pub product_key: String,
    pub sku: String,
    pub sales_30d: Option<i64>,
    pub category_id: Option<String>,
    pub category: Option<String>,
    pub core_keyword_ru: Option<String>,
}

impl From<&RecItemInput> for SelectionCandidate {
    fn from(item: &RecItemInput) -> Self {
        Self {
            product_key: item.product_key.clone(),
            sku: item.sku.clone(),
            sales_30d: item.sales_30d,
            category_id: item.category_id.clone(),
            category: item.category.clone(),
            core_keyword_ru: item.core_keyword.as_ref().map(|k| k.ru.clone()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CandidateCheck {
    pub index: usize,
    pub product_key: String,
    pub eligible: bool,
    pub reason: crate::service::eligibility::Reason,
    pub category_id: Option<String>,
    pub target_rule_id: Option<String>,
    pub previous_run_date: Option<String>,
    pub previous_sales_30d: Option<i64>,
    #[serde(default)]
    pub previous_from_snapshot: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct DailyContext {
    pub dedup_version: u8,
    pub attempt_id: String,
    pub daily_plan: crate::service::quota::DailyPlan,
    #[serde(flatten)]
    pub context: Option<RunContextResponse>,
    pub item_results: Vec<CandidateCheck>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteAction {
    Added,
    Updated,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecommendationResult {
    #[serde(flatten)]
    pub check: CandidateCheck,
    pub action: WriteAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategoryOutcome {
    pub id: String,
    pub name_zh: String,
    pub selected: i64,
    pub requested: i64,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunOutcome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub scope_selected: i64,
    pub added_count: i64,
    pub categories: Vec<CategoryOutcome>,
    pub limited_by_daily_cap: i64,
}
