use super::{dispatch_tool, setup_service, AppService, Database, MemorySecretStore, CALLER};
use ozon_sel_core::antigravity_skills::{
    export_skills_from_source, inspect_skills_against_source, BundledSkillsSource,
};
use ozon_sel_core::models::AppSettings;
use ozon_sel_core::scoring::{ScoreWeights, ScoringConfig, ScoringMode};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

fn custom() -> ScoringConfig {
    ScoringConfig {
        mode: ScoringMode::Custom,
        weights: ScoreWeights::default().adjusted(2, 30).unwrap(),
    }
}

async fn start(service: &AppService) -> Value {
    let ctx = dispatch_tool(
        service,
        "get_run_context",
        json!({"purpose":"daily"}),
        CALLER,
    )
    .await;
    let prefs = dispatch_tool(service, "get_selection_preferences", json!({}), CALLER).await;
    assert!(ctx["settings"]["scoring"].is_object(), "{ctx}");
    assert_eq!(ctx["settings"]["scoring"], prefs["scoring"]);
    ctx
}

// Stand in for the daily assistant on fixed, pre-screened, non-seasonal samples.
// Compute from the wire fields and submit the selected items through the real dispatcher.
fn sample(ctx: &Value, sku: &str, points: [u64; 7]) -> Value {
    let keys = [
        "demand", "trend", "comp", "proof", "after", "window", "ship",
    ];
    let weights = &ctx["effective_scoring_weights"];
    let mut scores = json!({});
    let mut hundredths = 0;
    for (key, score) in keys.into_iter().zip(points) {
        scores[key] = json!(score);
        hundredths += score * weights[key].as_u64().unwrap();
    }
    let tier = if points[3] >= 4 {
        "main"
    } else if hundredths >= 350 {
        "secondary"
    } else {
        "watch"
    };
    json!({
        "product_key":format!("ozon:{sku}"), "sku":sku, "title_ru":"Товар",
        "scores":scores, "total_score":hundredths as f64 / 100., "tier":tier
    })
}

async fn submit(service: &AppService, ctx: &Value, items: &[Value]) {
    let payload = json!({
        "run_date":ctx["run_date"], "skill_version":"2.3", "requested":items.len(), "items":items
    });
    let response = dispatch_tool(service, "save_recommendations", payload, CALLER).await;
    assert_eq!(response["saved_count"], items.len(), "{response}");
}

#[tokio::test]
async fn legacy_settings_survive_restart_and_invalid_updates_do_not_overwrite_them() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.db");
    let open = |db| {
        AppService::new(
            db,
            Arc::new(MemorySecretStore::new()),
            None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
        )
    };
    let service = open(Database::open(&path).await.unwrap());
    let mut legacy = json!(AppSettings::default());
    legacy.as_object_mut().unwrap().remove("scoring");
    legacy["rec_count"] = json!(37);
    legacy["custom_preferences"] = json!("优先轻小件");
    legacy["economics"]["ads_pct"] = json!(8.0);
    legacy["category_scope_enabled"] = json!(true);
    legacy["target_categories"] = json!([{"id":"pet-products","name_zh":"宠物用品","quota":7}]);
    sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES ('app_settings', ?, '2026-12-01')")
        .bind(legacy.to_string()).execute(service.db().pool()).await.unwrap();
    let mut settings = service.get_settings().await.unwrap();
    assert_eq!(settings.scoring, ScoringConfig::default());
    assert_eq!(settings.rec_count, 37);
    assert_eq!(settings.economics.ads_pct, 8.);
    assert_eq!(settings.target_categories[0].quota, 7);
    assert!(settings.category_scope_enabled);
    assert_eq!(settings.custom_preferences, "优先轻小件");
    settings.scoring = custom();
    let saved = service.update_settings(settings).await.unwrap();
    let mut invalid = saved.clone();
    invalid.scoring.weights.comp = 31;
    assert!(service.update_settings(invalid).await.is_err());
    service.db().close().await;
    let reopened = open(Database::open(&path).await.unwrap());
    assert_eq!(json!(reopened.get_settings().await.unwrap()), json!(saved));
    assert_eq!(
        start(&reopened).await["settings"]["scoring"],
        json!(custom())
    );
    reopened.db().close().await;
}

#[tokio::test]
async fn changing_settings_mid_run_preserves_scores_tiers_and_ranks() {
    let service = setup_service().await;
    let original = start(&service).await;
    let mut settings = service.get_settings().await.unwrap();
    settings.scoring = custom();
    service.update_settings(settings.clone()).await.unwrap();

    let a = [3, 3, 5, 3, 3, 3, 3];
    let old = sample(&original, "101", a);
    assert_eq!(old["total_score"], 3.4);
    assert_eq!(old["tier"], "watch");
    submit(
        &service,
        &original,
        &[sample(&original, "102", [4; 7]), old],
    )
    .await;
    let next = start(&service).await;
    let new = sample(&next, "101", a);
    assert_eq!(new["total_score"], 3.6);
    assert_eq!(new["tier"], "secondary");
    let day = original["run_date"].as_str().unwrap();
    let before = service.get_rec_run_detail(day).await.unwrap();
    assert_eq!(before.items[1].sku, "101");
    assert_eq!(before.items[1].tier, "watch");
    assert_eq!(before.items[1].total_score, 3.4);
    assert_eq!(before.items[1].scores.as_ref().unwrap().comp, 5.);
    settings.scoring.mode = ScoringMode::Default;
    service.update_settings(settings).await.unwrap();
    let reset = start(&service).await;
    assert_eq!(
        reset["settings"]["scoring"],
        original["settings"]["scoring"]
    );
    assert_eq!(
        reset["effective_scoring_weights"],
        original["effective_scoring_weights"]
    );
    assert_eq!(
        service.get_settings().await.unwrap().scoring.weights,
        custom().weights
    );
    let after = service.get_rec_run_detail(day).await.unwrap();
    assert_eq!(json!(before.items), json!(after.items));
    let rank: i64 =
        sqlx::query_scalar("SELECT rank FROM recommendations WHERE product_key = 'ozon:101'")
            .fetch_one(service.db().pool())
            .await
            .unwrap();
    assert_eq!(rank, 2);
}

#[tokio::test]
async fn identical_base_percentages_respect_mode_with_live_feedback() {
    let service = setup_service().await;
    for i in 0..20 {
        sqlx::query("INSERT INTO decisions (decision_id, product_key, action, reason_code, decided_at) VALUES (?, ?, 'pass', ?, ?)")
            .bind(i.to_string()).bind(format!("ozon:{i}"))
            .bind(if i < 12 { "competition" } else if i < 16 { "other" } else { "duplicate" })
            .bind(chrono::Utc::now().to_rfc3339())
            .execute(service.db().pool()).await.unwrap();
    }
    let mut settings = service.get_settings().await.unwrap();
    for (mode, comp, window, total, tier) in [
        (ScoringMode::Default, 25, 5, 3.5, "secondary"),
        (ScoringMode::Custom, 20, 10, 3.4, "watch"),
    ] {
        settings.scoring.mode = mode;
        service.update_settings(settings.clone()).await.unwrap();
        let ctx = start(&service).await;
        assert_eq!(ctx["settings"]["scoring"]["weights"]["comp"], 20);
        assert_eq!(ctx["effective_scoring_weights"]["comp"], comp);
        assert_eq!(ctx["effective_scoring_weights"]["window"], window);
        let a = sample(&ctx, "101", [3, 3, 5, 3, 3, 3, 3]);
        assert_eq!(a["total_score"], total);
        assert_eq!(a["tier"], tier);
    }
}

#[tokio::test]
async fn synchronized_daily_skill_and_single_category_quota_use_run_weights() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/skills");
    let bundled = BundledSkillsSource::Directory(&root);
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("skills");
    export_skills_from_source(bundled, &target).unwrap();
    let daily = target.join("seerfar-ozon-product-selection/SKILL.md");
    std::fs::write(&daily, "# 每日 Ozon 选品（v2.2）").unwrap();
    assert!(!inspect_skills_against_source(&target, bundled).2);
    export_skills_from_source(bundled, &target).unwrap();
    assert!(inspect_skills_against_source(&target, bundled).2);
    assert!(std::fs::read_to_string(daily)
        .unwrap()
        .contains("effective_scoring_weights"));

    for (scoring, b_total, c_total, expected) in [
        (ScoringConfig::default(), 3.80_f64, 3.95_f64, "103"),
        (custom(), 3.96, 3.83, "102"),
    ] {
        let service = setup_service().await;
        let prefs = AppSettings {
            scoring,
            category_scope_enabled: true,
            target_categories: serde_json::from_value(
                json!([{"id":"pet-products","name_zh":"宠物用品","quota":1}]),
            )
            .unwrap(),
            ..AppSettings::default()
        };
        service.update_settings(prefs).await.unwrap();
        let ctx = start(&service).await;
        let quota = ctx["settings"]["target_categories"][0]["quota"]
            .as_u64()
            .unwrap();
        assert_eq!(quota, 1);
        let b = sample(&ctx, "102", [3, 3, 5, 5, 3, 3, 3]);
        let c = sample(&ctx, "103", [4, 4, 3, 5, 4, 3, 5]);
        assert_eq!(b["total_score"], b_total);
        assert_eq!(c["total_score"], c_total);
        let mut items = [b, c];
        assert!(items.iter().all(|item| item["tier"] == "main"));
        items.sort_by(|x, y| {
            y["total_score"]
                .as_f64()
                .unwrap()
                .total_cmp(&x["total_score"].as_f64().unwrap())
        });
        submit(&service, &ctx, &items[..quota as usize]).await;
        let rows: Vec<(String, String, f64, i64)> = sqlx::query_as(
            "SELECT product_key, tier, total_score, rank FROM recommendations ORDER BY rank",
        )
        .fetch_all(service.db().pool())
        .await
        .unwrap();
        assert_eq!(
            rows,
            vec![(
                format!("ozon:{expected}"),
                "main".to_owned(),
                b_total.max(c_total),
                1
            )]
        );
    }
}
