use ozon_sel_core::models::AppSettings;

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
