use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_TARGET_CATEGORIES: usize = 30;
pub const MIN_CATEGORY_QUOTA: i64 = 1;
pub const MAX_CATEGORY_QUOTA: i64 = 50;
pub const MAX_TOTAL_CATEGORY_QUOTA: i64 = 100;
pub const MAX_CUSTOM_PREFERENCES_CHARS: usize = 2000;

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelectionPreferencesResponse {
    #[serde(default)]
    pub scoring: crate::scoring::ScoringConfig,
    pub category_scope_enabled: bool,
    pub target_categories: Vec<TargetCategoryRule>,
    pub custom_preferences: String,
}

/// Normalizes custom free-text selection preferences:
/// - converts CRLF/CR line endings to LF
/// - trims outer whitespace
/// - caps length to `MAX_CUSTOM_PREFERENCES_CHARS` Unicode scalar values
pub fn sanitize_custom_preferences(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    if trimmed.chars().count() <= MAX_CUSTOM_PREFERENCES_CHARS {
        trimmed.to_string()
    } else {
        trimmed
            .chars()
            .take(MAX_CUSTOM_PREFERENCES_CHARS)
            .collect::<String>()
            .trim_end()
            .to_string()
    }
}

impl crate::service::AppService {
    /// Returns the active scoring, category whitelist and custom preferences
    /// as a single cohesive MCP/domain payload and records an audit entry.
    pub async fn get_selection_preferences(
        &self,
        caller: &str,
    ) -> crate::error::CoreResult<SelectionPreferencesResponse> {
        let settings = self.get_settings().await?;
        let _ = self
            .log_audit(caller, "get_selection_preferences", None, "ok", None)
            .await;
        Ok(SelectionPreferencesResponse {
            scoring: settings.scoring.for_selection(),
            category_scope_enabled: settings.category_scope_enabled,
            target_categories: settings.target_categories,
            custom_preferences: settings.custom_preferences,
        })
    }
}

// Earlier desktop builds prefixed an already qualified child ID with the root.
// Only collapse root/root/child. A legitimate root/root is a two-level ID.
pub(crate) fn canonical_category_id(id: &str) -> &str {
    if let Some((root, rest)) = id.split_once('/') {
        if let Some((parent, child)) = rest.split_once('/') {
            if root == parent && !root.is_empty() && !child.is_empty() && !child.contains('/') {
                return rest;
            }
        }
    }
    id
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
        let id = canonical_category_id(rule.id.trim()).to_string();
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
    fn normalizes_legacy_child_ids_once_before_counting_quotas() {
        let rules = sanitize_target_categories(vec![
            sample_rule("clothing/clothing/underwear", "内衣", 5),
            sample_rule("clothing/underwear", "内衣", 5),
            sample_rule("clothing/clothing", "服装", 3),
            sample_rule("clothing/clothing/clothing", "服装", 3),
        ]);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].id, "clothing/underwear");
        assert_eq!(rules[1].id, "clothing/clothing");
        assert_eq!(sanitize_target_categories(rules.clone()), rules);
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
        assert!(parsed.custom_preferences.is_empty());
        assert_eq!(parsed.rec_count, 25);
        assert_eq!(parsed.scoring, crate::scoring::ScoringConfig::default());
        assert_eq!(parsed.insight_interval_days, 7);
    }

    #[test]
    fn sanitizes_custom_preferences_newlines_whitespace_and_length() {
        assert_eq!(
            sanitize_custom_preferences("  第一条\r\n第二条\r第三条  \n"),
            "第一条\n第二条\n第三条"
        );
        let long = "偏".repeat(MAX_CUSTOM_PREFERENCES_CHARS + 50);
        assert_eq!(
            sanitize_custom_preferences(&long).chars().count(),
            MAX_CUSTOM_PREFERENCES_CHARS
        );
    }

    #[tokio::test]
    async fn settings_category_scope_roundtrips_into_run_context() {
        let db = Database::open_in_memory().await.expect("db");
        let svc = AppService::new(db, Arc::new(MemorySecretStore::default()), None,
            crate::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));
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
            custom_preferences: "  优先轻小件（≤ 500 g）\r\n避开服装鞋靴  ".to_string(),
            ..AppSettings::default()
        };

        let saved = svc.update_settings(settings).await.expect("save settings");
        assert!(saved.category_scope_enabled);
        assert_eq!(saved.target_categories.len(), 2);
        assert_eq!(saved.custom_preferences, "优先轻小件（≤ 500 g）\n避开服装鞋靴");

        let prefs = svc
            .get_selection_preferences("test")
            .await
            .expect("selection preferences");
        assert!(prefs.category_scope_enabled);
        assert_eq!(prefs.target_categories.len(), 2);
        assert_eq!(prefs.custom_preferences, "优先轻小件（≤ 500 g）\n避开服装鞋靴");

        let ctx = svc
            .get_run_context("daily", "test")
            .await
            .expect("run context");
        assert!(ctx.settings.category_scope_enabled);
        assert_eq!(ctx.settings.target_categories.len(), 2);
        assert_eq!(ctx.settings.target_categories[0].quota, 3);
        assert_eq!(ctx.settings.target_categories[1].name_en, "Car Electronics");
        assert_eq!(ctx.settings.custom_preferences, "优先轻小件（≤ 500 g）\n避开服装鞋靴");
    }
}
