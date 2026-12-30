use ozon_sel_core::models::AppSettings;
use ozon_sel_core::scoring::ScoreWeights;

pub const SCORE_LABELS: [&str; 7] = [
    "需求规模", "增长趋势", "竞争空间", "先例验证", "售后风险", "时间窗口", "物流合规",
];

pub fn scoring_reference() -> String {
    let proportions = SCORE_LABELS
        .iter()
        .zip(ScoreWeights::default().values())
        .map(|(name, weight)| format!("{name} {weight}%"))
        .collect::<Vec<_>>()
        .join("、");
    format!("默认权重仅供参考（满分 5 分）\n{proportions}。本期评分以选品时的设置和校准结果为准。")
}

/// The selection list survives an explicit opt-out. Only active rules override the daily count.
pub fn scope_label(settings: &AppSettings) -> String {
    let categories = &settings.target_categories;
    let count = categories.len();
    let default = settings.rec_count;
    match (settings.category_scope_enabled, count) {
        (true, 0) => format!("全类目 {default} 款 · 待选择类目"),
        (false, 0) => format!("全类目 · 每日 {default} 款"),
        (false, _) => format!("全类目 {default} 款 · {count} 个类目未启用"),
        (true, _) => {
            let total: i64 = categories.iter().map(|category| category.quota).sum();
            format!("已限定 {count} 个类目 · 目标共 {total} 款")
        }
    }
}
