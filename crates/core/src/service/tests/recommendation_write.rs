use super::super::{eligibility::Reason, AppService};
use super::{sample_rec_item, setup_service};
use crate::models::*;
use crate::{credentials::MemorySecretStore, db::Database};
use serde_json::json;
use std::sync::Arc;

const PET: &str = "pet-products";
const LIGHT: &str = "construction-and-renovation/household-lighting";

fn list(
    ctx: &DailyContext,
    batch: &str,
    category: &str,
    skus: &[i64],
) -> SaveRecommendationsRequest {
    SaveRecommendationsRequest {
        attempt_id: Some(ctx.attempt_id.clone()),
        batch_id: Some(batch.into()),
        requested: ctx.daily_plan.requested,
        run_date: ctx.daily_plan.run_date.clone(),
        skill_version: "2.4".into(),
        items: skus
            .iter()
            .map(|i| {
                let mut item = sample_rec_item(&i.to_string(), "测试");
                item.category_id = Some(category.into());
                item.category = Some(category.into());
                item
            })
            .collect(),
        rejected_hot: vec![],
        funnel: None,
        notes: vec![],
        insight: None,
    }
}

async fn scope(svc: &AppService, id: &str, n: i64) -> DailyContext {
    let mut settings = svc.get_settings().await.unwrap();
    settings.category_scope_enabled = true;
    settings.target_categories = serde_json::from_value(json!([{
        "id":id,"name_zh":if id==PET{"宠物用品"}else{"照明"},"quota":n
    }]))
    .unwrap();
    svc.update_settings(settings).await.unwrap();
    svc.daily_context("test", None, &[]).await.unwrap()
}

async fn outcome(svc: &AppService) -> RunOutcome {
    let raw: String =
        sqlx::query_scalar("SELECT outcome_json FROM rec_runs ORDER BY run_date DESC LIMIT 1")
            .fetch_one(svc.db().pool())
            .await
            .unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn switch_scope_charge_only_matching_products_and_reject_late_saves_and_reports() {
    let svc = setup_service().await;
    let a = scope(&svc, LIGHT, 8).await;
    let b = scope(&svc, PET, 5).await;
    let lights = list(&a, "lights", LIGHT, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let first = svc
        .save_recommendations(lights.clone(), "test")
        .await
        .unwrap();
    assert_eq!(first.added_count, 8);
    let pets = list(&b, "pets", PET, &[9, 10, 11, 12, 13, 14]);
    let second = svc
        .save_recommendations(pets.clone(), "test")
        .await
        .unwrap();
    assert_eq!((second.added_count, second.daily_plan.day_total), (5, 13));
    assert_eq!(second.item_results[5].check.reason, Reason::CategoryFull);
    assert_eq!(
        outcome(&svc).await.summary(13, 5),
        "今日累计 13 款 · 宠物用品 5/5 款 · 本轮新增 5 款"
    );
    let expected = outcome(&svc).await;
    let (queue, _) = svc.selection_snapshot().await.unwrap();
    let detail = svc
        .get_rec_run_detail(&b.daily_plan.run_date)
        .await
        .unwrap();
    assert_eq!(queue.outcome.as_ref(), Some(&expected));
    assert_eq!(
        svc.list_rec_runs(1).await.unwrap()[0].outcome.as_ref(),
        Some(&expected)
    );
    assert_eq!(detail.outcome.as_ref(), Some(&expected));
    let html =
        crate::html_export::render_run_html_report(&detail, None, &[], &EconomicsConfig::default())
            .unwrap();
    assert!(html.contains("今日累计 13 款 · 宠物用品 5/5 款 · 本轮新增 5 款"));
    assert!(svc
        .save_recommendations(list(&a, "late", LIGHT, &[15]), "test")
        .await
        .is_err());
    assert!(svc
        .report_attempt_status(
            "daily",
            &a.daily_plan.run_date,
            "failed",
            Some("late"),
            Some(&a.attempt_id),
            "test"
        )
        .await
        .is_err());
    assert!(svc
        .report_run_status("daily", &a.daily_plan.run_date, "failed", None, "test")
        .await
        .is_err());
    let report = svc.list_rec_runs(1).await.unwrap().remove(0);
    assert_eq!(
        (
            report.actual_count,
            report.requested,
            report.status.as_str()
        ),
        (13, 5, "ok")
    );
    let retry = svc
        .save_recommendations(pets.clone(), "test")
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&retry).unwrap(),
        serde_json::to_value(&second).unwrap()
    );
    let mut conflict = pets;
    conflict.items.pop();
    assert!(svc.save_recommendations(conflict, "test").await.is_err());
    let c = scope(&svc, PET, 5).await;
    assert_eq!((c.daily_plan.remaining, c.daily_plan.day_total), (0, 13));
    svc.save_recommendations(list(&c, "finish", PET, &[]), "test")
        .await
        .unwrap();
    assert_eq!(outcome(&svc).await.added_count, 0);
}

#[tokio::test]
async fn rollback_includes_updates_new_rows_summary_heartbeat_receipt_and_notifications() {
    let svc = setup_service().await;
    let ctx = scope(&svc, PET, 5).await;
    let mut first = list(&ctx, "one", PET, &[1, 2, 3, 4]);
    first.notes = vec!["备注".into()];
    first.insight = Some(json!({"title":"洞察"}));
    first.funnel = Some(serde_json::from_value(json!({"products":170})).unwrap());
    first.rejected_hot =
        serde_json::from_value(json!([{"category":"a","evidence":"b","reason":"c"}])).unwrap();
    svc.save_recommendations(first, "test").await.unwrap();
    sqlx::query(
        "CREATE TRIGGER abort_save BEFORE INSERT ON recommendation_batches
        WHEN NEW.batch_id='two' BEGIN SELECT RAISE(ABORT,'test'); END",
    )
    .execute(svc.db().pool())
    .await
    .unwrap();
    let mut events = svc.subscribe();
    let mut next = list(&ctx, "two", PET, &[4, 5]);
    next.items[0].sales_30d = Some(1700);
    next.items[0].category_id = Some(LIGHT.into());
    next.notes = vec!["   ".into()];
    assert!(svc
        .save_recommendations(next.clone(), "test")
        .await
        .is_err());
    assert!(events.try_recv().is_err());
    let row:(i64,i64,i64,i64,i64)=sqlx::query_as(
        "SELECT actual_count,(SELECT COUNT(*) FROM products),(SELECT COUNT(*) FROM recommendations),
                (SELECT sales_30d FROM product_snapshots WHERE product_key='ozon:4'),
                (SELECT COUNT(*) FROM recommendation_batches) FROM rec_runs"
    ).fetch_one(svc.db().pool()).await.unwrap();
    assert_eq!(row, (4, 4, 4, 1500, 1));
    sqlx::query("DROP TRIGGER abort_save")
        .execute(svc.db().pool())
        .await
        .unwrap();
    let saved = svc.save_recommendations(next, "test").await.unwrap();
    assert_eq!(
        (
            saved.saved_count,
            saved.updated_count,
            saved.added_count,
            saved.daily_plan.day_total
        ),
        (2, 1, 1, 5)
    );
    assert_eq!(outcome(&svc).await.added_count, 5);
    let row:(i64,i64,String,i64,i64,String,String,String)=sqlx::query_as(
        "SELECT r.rank,r.sales_30d_at_selection,r.category_id,s.sales_30d,
             json_extract(funnel_json,'$.products'),json_extract(notes_json,'$[0]'),
             json_extract(insight_json,'$.title'),json_extract(rejected_hot_json,'$[0].category')
         FROM recommendations r JOIN rec_runs USING(run_date) JOIN product_snapshots s USING(product_key)
         WHERE r.product_key='ozon:4'"
    ).fetch_one(svc.db().pool()).await.unwrap();
    assert_eq!(
        row,
        (
            4,
            1500,
            PET.into(),
            1700,
            170,
            "备注".into(),
            "洞察".into(),
            "a".into()
        )
    );
}

#[tokio::test]
async fn file_backed_concurrent_writers_claim_the_last_slot_only_once() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open(tmp.path().join("wal.db")).await.unwrap();
    let svc = AppService::new(
        db,
        Arc::new(MemorySecretStore::default()),
        None,
        crate::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
    );
    let ctx = scope(&svc, PET, 1).await;
    let (one, two) = tokio::join!(
        svc.save_recommendations(list(&ctx, "a", PET, &[1]), "test"),
        svc.save_recommendations(list(&ctx, "b", PET, &[2]), "test")
    );
    assert_eq!(one.unwrap().added_count + two.unwrap().added_count, 1);
    let row: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM recommendations),
        (SELECT COUNT(*) FROM recommendation_batches),actual_count FROM rec_runs",
    )
    .fetch_one(svc.db().pool())
    .await
    .unwrap();
    assert_eq!(row, (1, 2, 1));
    assert_eq!(outcome(&svc).await.added_count, 1);
    svc.db().close().await;
}

#[tokio::test]
async fn live_pass_does_not_use_a_slot_and_ranked_reserves_replace_rejections() {
    let svc = setup_service().await;
    let ctx = scope(&svc, PET, 3).await;
    let mut req = list(&ctx, "a", PET, &[5, 4, 3, 2, 1, 1]);
    for (item, demand) in req.items.iter_mut().zip([3.0, 3.001, 3.002, 4., 5., 5.]) {
        item.scores.demand = demand;
    }
    let candidates = req
        .items
        .iter()
        .map(SelectionCandidate::from)
        .collect::<Vec<_>>();
    let checked = svc
        .daily_context("test", Some(&ctx.attempt_id), &candidates)
        .await
        .unwrap();
    assert!(checked.item_results[3].eligible);
    sqlx::query(
        "INSERT INTO decisions(decision_id,product_key,action,decided_at)
        VALUES ('d','ozon:2','pass','2020-01-01')",
    )
    .execute(svc.db().pool())
    .await
    .unwrap();
    let result = svc.save_recommendations(req, "test").await.unwrap();
    assert_eq!(result.added_count, 3);
    assert_eq!(result.item_results[3].check.reason, Reason::Passed);
    assert_eq!(
        result.item_results[5].check.reason,
        Reason::DuplicateInBatch
    );
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT product_key FROM recommendations ORDER BY rank")
            .fetch_all(svc.db().pool())
            .await
            .unwrap();
    assert_eq!(keys, ["ozon:1", "ozon:3", "ozon:4"]);
}

#[tokio::test]
async fn sales_reentry_uses_first_admission_not_snapshots_or_unselected_candidates() {
    let svc = setup_service().await;
    let ctx = scope(&svc, PET, 1).await;
    let mut req = list(&ctx, "first", PET, &[1]);
    req.attempt_id = None;
    req.batch_id = None;
    req.run_date = "2026-01-01".into();
    req.items[0].sales_30d = Some(950);
    req.items[0].resurfaced_reason = Some("untrusted".into());
    svc.save_recommendations(req.clone(), "test").await.unwrap();
    let snap =
        serde_json::from_value(json!({"product_key":"ozon:1","sku":"1","sales_30d":980})).unwrap();
    svc.save_snapshots("2026-01-01", vec![snap], "test")
        .await
        .unwrap();
    req.run_date = "2026-01-10".into();
    req.items[0].sales_30d = Some(1424);
    req.items[0].sales_growth_pct = Some(300.);
    assert_eq!(
        svc.save_recommendations(req.clone(), "test")
            .await
            .unwrap()
            .saved_count,
        0
    );
    req.run_date = "2026-01-11".into();
    req.items[0].sales_30d = Some(1425);
    assert_eq!(
        svc.save_recommendations(req.clone(), "test")
            .await
            .unwrap()
            .added_count,
        1
    );
    req.run_date = "2026-01-12".into();
    req.items[0].sales_30d = Some(2000);
    assert_eq!(
        svc.save_recommendations(req, "test")
            .await
            .unwrap()
            .saved_count,
        0
    );
    let rows:Vec<(i64,Option<i64>,Option<String>)>=sqlx::query_as(
        "SELECT sales_30d_at_selection,previous_sales_30d,resurfaced_reason FROM recommendations ORDER BY run_date")
        .fetch_all(svc.db().pool()).await.unwrap();
    assert_eq!(
        rows,
        [
            (950, None, None),
            (
                1425,
                Some(950),
                Some("复推 · 上次 2026-01-01 · 月销 950 → 1,425 件（+50%）".into())
            )
        ]
    );
    let detail = svc.get_rec_run_detail("2026-01-01").await.unwrap();
    assert_eq!(detail.items[0].sales_30d, Some(950));
    let detail = svc.get_rec_run_detail("2026-01-11").await.unwrap();
    let html =
        crate::html_export::render_run_html_report(&detail, None, &[], &EconomicsConfig::default())
            .unwrap();
    assert!(html.contains("复推 · 上次 2026-01-01 · 月销 950 → 1,425 件（+50%）"));
    assert!(!html.contains("untrusted"));
}

#[tokio::test]
async fn global_rerun_refills_only_missing_slots_and_never_releases_decided_products() {
    let svc = setup_service().await;
    let ctx = svc.daily_context("test", None, &[]).await.unwrap();
    let initial = list(&ctx, "first", LIGHT, &(1..=25).collect::<Vec<_>>());
    let saved = svc.save_recommendations(initial, "test").await.unwrap();
    assert_eq!((saved.added_count, saved.daily_plan.remaining), (25, 5));
    svc.submit_decision(DecisionInput {
        product_key: "ozon:1".into(),
        action: "pass".into(),
        reason_code: Some("competition".into()),
        reason_note: None,
    })
    .await
    .unwrap();
    let attempt = svc.daily_context("test", None, &[]).await.unwrap();
    assert_eq!(attempt.daily_plan.remaining, 5);
    let replenish = list(
        &attempt,
        "top-up",
        PET,
        &[1, 2, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35],
    );
    let saved = svc.save_recommendations(replenish, "test").await.unwrap();
    assert_eq!(
        (
            saved.added_count,
            saved.updated_count,
            saved.daily_plan.day_total
        ),
        (5, 1, 30)
    );
    assert_eq!(saved.item_results[0].check.reason, Reason::Passed);
    assert_eq!(
        saved.item_results[1].check.category_id.as_deref(),
        Some(LIGHT)
    );
    assert_eq!(saved.item_results[7].check.reason, Reason::TargetFull);
    let current = scope(&svc, PET, 8).await;
    assert_eq!(
        (
            current.daily_plan.scope_selected,
            current.daily_plan.remaining
        ),
        (5, 3)
    );
    let mut settings = svc.get_settings().await.unwrap();
    settings.category_scope_enabled = false;
    for (goal, expected) in [(20, 0), (40, 10)] {
        settings.rec_count = goal;
        svc.update_settings(settings.clone()).await.unwrap();
        let a = svc.daily_context("test", None, &[]).await.unwrap();
        assert_eq!(
            (a.daily_plan.day_total, a.daily_plan.remaining),
            (30, expected)
        );
        let original = svc.list_rec_runs(1).await.unwrap().remove(0);
        assert_eq!(original.requested, 30);
    }
    svc.report_attempt_status(
        "daily",
        &ctx.daily_plan.run_date,
        "partial",
        Some("观察池刷新失败"),
        Some(&attempt.attempt_id),
        "test",
    )
    .await
    .unwrap();
    let detail = svc
        .get_rec_run_detail(&ctx.daily_plan.run_date)
        .await
        .unwrap();
    assert_eq!(detail.status, "partial");
    assert_eq!(
        detail.outcome.unwrap().message.as_deref(),
        Some("观察池刷新失败")
    );
    assert_eq!(detail.items.len(), 30);
}

#[tokio::test]
async fn restart_rebuilds_same_day_quota_and_invalidates_old_attempts() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("workspace.db");
    let open = || async {
        AppService::new(
            Database::open(&path).await.unwrap(),
            Arc::new(MemorySecretStore::default()),
            None,
            crate::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
        )
    };
    let svc = open().await;
    let a = scope(&svc, PET, 5).await;
    let req = list(&a, "first", PET, &[1, 2]);
    svc.save_recommendations(req.clone(), "test").await.unwrap();
    svc.db().close().await;
    let svc = open().await;
    assert!(svc.save_recommendations(req, "test").await.is_err());
    let next = svc.daily_context("test", None, &[]).await.unwrap();
    assert_eq!(next.daily_plan.remaining, 3);
    let saved = svc
        .save_recommendations(list(&next, "first", PET, &[1, 3, 4, 5, 6]), "test")
        .await
        .unwrap();
    assert_eq!(
        (
            saved.updated_count,
            saved.added_count,
            saved.daily_plan.day_total
        ),
        (1, 3, 5)
    );
    assert_eq!(outcome(&svc).await.added_count, 3);
    svc.db().close().await;
}

#[tokio::test]
async fn platform_sku_is_rechecked_on_save_without_matching_the_merchant_code() {
    let svc = setup_service().await;
    let ctx = scope(&svc, PET, 1).await;
    let req = list(&ctx, "listings", PET, &[101, 102]);
    let candidates: Vec<_> = req.items.iter().map(SelectionCandidate::from).collect();
    let preview = svc
        .daily_context("test", Some(&ctx.attempt_id), &candidates)
        .await
        .unwrap();
    assert!(preview.item_results.iter().all(|row| row.eligible));
    sqlx::query(
        "INSERT INTO dxm_ozon_listings(ozon_product_id,sku,offer_id,updated_at)
         VALUES ('pid','101','102','now')",
    )
    .execute(svc.db().pool())
    .await
    .unwrap();
    let result = svc.save_recommendations(req, "test").await.unwrap();
    assert_eq!(result.item_results[0].check.reason, Reason::AlreadySelling);
    assert_eq!(result.item_results[1].action, WriteAction::Added);
    assert_eq!(result.added_count, 1);
}

#[tokio::test]
async fn manual_restore_does_not_clear_keyword_expiry_even_when_a_keyword_is_omitted() {
    let svc = setup_service().await;
    let ctx = scope(&svc, PET, 3).await;
    let mut req = list(&ctx, "first", PET, &[1]);
    svc.save_recommendations(req.clone(), "test").await.unwrap();
    req.items[0].core_keyword = None;
    req.batch_id = Some("refresh".into());
    assert_eq!(
        svc.save_recommendations(req.clone(), "test")
            .await
            .unwrap()
            .updated_count,
        1
    );
    let key = "ozon:1";
    let pass = svc
        .submit_decision(DecisionInput {
            product_key: key.into(),
            action: "pass".into(),
            reason_code: Some(" ip_risk ".into()),
            reason_note: None,
        })
        .await
        .unwrap();
    assert_eq!(pass.reason_code.as_deref(), Some("ip_risk"));
    svc.restore_passed_item(key).await.unwrap();
    let candidate = SelectionCandidate::from(&req.items[0]);
    let preview = svc
        .daily_context("test", Some(&ctx.attempt_id), &[candidate])
        .await
        .unwrap();
    assert_eq!(preview.item_results[0].reason, Reason::KeywordExcluded);
    req.batch_id = Some("retry".into());
    let skipped = svc.save_recommendations(req.clone(), "test").await.unwrap();
    assert_eq!(
        skipped.item_results[0].check.reason,
        Reason::KeywordExcluded
    );
    assert_eq!(skipped.saved_count, 0);
    sqlx::query("UPDATE exclude_keywords SET until_date='2000-01-01'")
        .execute(svc.db().pool())
        .await
        .unwrap();
    req.batch_id = Some("after-expiry".into());
    let restored = svc.save_recommendations(req, "test").await.unwrap();
    assert_eq!((restored.updated_count, restored.added_count), (1, 0));
}
