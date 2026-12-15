use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_TARGET_CATEGORIES: usize = 30;
pub const MIN_CATEGORY_QUOTA: i64 = 1;
pub const MAX_CATEGORY_QUOTA: i64 = 50;
pub const MAX_TOTAL_CATEGORY_QUOTA: i64 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetCategoryRule {
    pub id: String,
    pub name_zh: String,
    #[serde(default)]
    pub path_zh: String,
    #[serde(default)]
    pub name_en: String,
    #[serde(default)]
    pub name_ru: String,
    pub quota: i64,
}

/// Sanitizes whitelist category rules:
/// - trims all strings and drops entries missing `id` or `name_zh`
/// - fills `path_zh` with `name_zh` when blank
/// - deduplicates case-insensitively by `id`
/// - clamps each rule's `quota` to `1..=50`
/// - caps count to `MAX_TARGET_CATEGORIES` (30) and total quota sum to `MAX_TOTAL_CATEGORY_QUOTA` (100)
pub fn sanitize_target_categories(rules: Vec<TargetCategoryRule>) -> Vec<TargetCategoryRule> {
    let mut seen_ids = HashSet::new();
    let mut cleaned = Vec::new();
    let mut total_quota: i64 = 0;

    for rule in rules {
        if cleaned.len() >= MAX_TARGET_CATEGORIES || total_quota >= MAX_TOTAL_CATEGORY_QUOTA {
            break;
        }
        let id = rule.id.trim().to_string();
        let name_zh = rule.name_zh.trim().to_string();
        if id.is_empty() || name_zh.is_empty() {
            continue;
        }
        if !seen_ids.insert(id.to_lowercase()) {
            continue;
        }
        let path_zh = {
            let trimmed = rule.path_zh.trim();
            if trimmed.is_empty() {
                name_zh.clone()
            } else {
                trimmed.to_string()
            }
        };
        let remaining = MAX_TOTAL_CATEGORY_QUOTA - total_quota;
        let clamped_quota = rule
            .quota
            .clamp(MIN_CATEGORY_QUOTA, MAX_CATEGORY_QUOTA)
            .min(remaining);
        if clamped_quota <= 0 {
            break;
        }
        total_quota += clamped_quota;
        cleaned.push(TargetCategoryRule {
            id,
            name_zh,
            path_zh,
            name_en: rule.name_en.trim().to_string(),
            name_ru: rule.name_ru.trim().to_string(),
            quota: clamped_quota,
        });
    }

    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::MemorySecretStore;
    use crate::db::Database;
    use crate::models::AppSettings;
    use crate::service::AppService;
    use std::sync::Arc;

    fn sample_rule(id: &str, name_zh: &str, quota: i64) -> TargetCategoryRule {
        TargetCategoryRule {
            id: id.to_string(),
            name_zh: name_zh.to_string(),
            path_zh: format!("测试 / {name_zh}"),
            name_en: id.to_string(),
            name_ru: String::new(),
            quota,
        }
    }

    #[test]
    fn sanitizes_dedups_clamps_and_caps_total_quota() {
        let input = vec![
            sample_rule("  ", "无效", 5),
            sample_rule("auto/car-electronics", " 汽车电子产品 ", 0),
            sample_rule("AUTO/CAR-ELECTRONICS", "重复项", 10),
            sample_rule("house/lighting", "家用照明", 80),
            sample_rule("electronics/smart-home", "智能家居", 50),
            sample_rule("pets/toys", "宠物玩具", 10),
        ];

        let out = sanitize_target_categories(input);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].id, "auto/car-electronics");
        assert_eq!(out[0].name_zh, "汽车电子产品");
        assert_eq!(out[0].quota, 1);
        assert_eq!(out[1].id, "house/lighting");
        assert_eq!(out[1].quota, 50);
        assert_eq!(out[2].id, "electronics/smart-home");
        assert_eq!(out[2].quota, 49);
        assert_eq!(out.iter().map(|r| r.quota).sum::<i64>(), 100);
    }

    #[test]
    fn legacy_settings_json_deserializes_with_scope_disabled() {
        let legacy = serde_json::json!({
            "rec_count": 25,
            "pass_cooldown_days": 90,
            "resurface_sales_growth_pct": 50.0,
            "watch_remind_days": 14,
            "max_running": 1,
            "timezone": "Asia/Shanghai",
            "confirm_credential_dispatch": false,
            "theme": "dark",
            "reduced_transparency": false,
            "reduced_motion": false,
            "autostart": true,
            "economics": AppSettings::default().economics
        });
        let parsed: AppSettings = serde_json::from_value(legacy).expect("legacy settings");
        assert!(!parsed.category_scope_enabled);
        assert!(parsed.target_categories.is_empty());
        assert_eq!(parsed.rec_count, 25);
        assert_eq!(parsed.insight_interval_days, 7);
    }

    #[tokio::test]
    async fn settings_category_scope_roundtrips_into_run_context() {
        let db = Database::open_in_memory().await.expect("db");
        let svc = AppService::new(db, Arc::new(MemorySecretStore::default()), None);
        let settings = AppSettings {
            category_scope_enabled: true,
            target_categories: vec![
                TargetCategoryRule {
                    id: "construction-and-renovation/household-lighting".to_string(),
                    name_zh: "家用照明".to_string(),
                    path_zh: "建筑和装修 / 家用照明".to_string(),
                    name_en: "Household Lighting".to_string(),
                    name_ru: "".to_string(),
                    quota: 3,
                },
                TargetCategoryRule {
                    id: "car-products/car-electronics".to_string(),
                    name_zh: "汽车电子产品".to_string(),
                    path_zh: "汽车用品 / 汽车电子产品".to_string(),
                    name_en: "Car Electronics".to_string(),
                    name_ru: "".to_string(),
                    quota: 2,
                },
            ],
            ..AppSettings::default()
        };

        let saved = svc.update_settings(settings).await.expect("save settings");
        assert!(saved.category_scope_enabled);
        assert_eq!(saved.target_categories.len(), 2);

        let ctx = svc
            .get_run_context("daily", "test")
            .await
            .expect("run context");
        assert!(ctx.settings.category_scope_enabled);
        assert_eq!(ctx.settings.target_categories.len(), 2);
        assert_eq!(ctx.settings.target_categories[0].quota, 3);
        assert_eq!(ctx.settings.target_categories[1].name_en, "Car Electronics");
    }
}
