use super::{sample_rec_item, setup_service};
use crate::models::{DecisionInput, SaveRecommendationsRequest};
use chrono::{Days, NaiveDate};

fn batch(date: &str, skus: &[&str]) -> SaveRecommendationsRequest {
    SaveRecommendationsRequest {
        attempt_id: None,
        batch_id: None,
        run_date: date.to_owned(),
        skill_version: "2.1".into(),
        requested: skus.len() as i64,
        items: skus.iter().map(|sku| sample_rec_item(sku, sku)).collect(),
        rejected_hot: vec![],
        notes: vec![date.into()],
        funnel: Some(serde_json::from_value(serde_json::json!({"selected":skus.len()})).unwrap()),
        insight: None,
    }
}

#[tokio::test]
async fn selection_dates_keep_per_run_metrics_and_current_decisions() {
    let svc = setup_service().await;
    let mut first = batch("2026-12-31", &["1", "2"]);
    first.items[0].price_rub = Some(1000.);
    first.items[0].sales_30d = Some(750);
    first.items[0].total_score = 2.;
    svc.save_recommendations(first, "test").await.unwrap();
    svc.save_recommendations(batch("2027-01-01", &["1", "3"]), "test")
        .await
        .unwrap();
    let (latest, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(archive.timezone, "Asia/Shanghai");
    assert_eq!(archive.pending, 3);
    assert_eq!(archive.dates.len(), 2);
    assert_eq!(latest.all_items[0].delta_sales_pct, Some(100.));
    assert_eq!(latest.all_items[0].delta_price_rub, Some(290.));
    let earlier: NaiveDate = "2026-12-31".parse().unwrap();
    assert_eq!(archive.cards.len(), 2);
    assert_eq!(archive.newest_older_cards().count(), 1);
    assert_eq!(
        archive.newest_older_cards().next().unwrap().product_key,
        "ozon:2"
    );
    assert_eq!(archive.cards_between(earlier, earlier).len(), 2);
    assert!(archive
        .cards_between(earlier.succ_opt().unwrap(), earlier)
        .is_empty());
    assert_eq!(archive.cards[0].run_date, Some(earlier));
    assert_eq!(archive.cards[0].product_key, "ozon:1");
    assert_eq!(archive.cards[0].sales_30d, Some(750));
    assert_eq!(archive.cards[0].price_rub, Some(1000.));
    assert_eq!(archive.cards[0].total_score, 2.);
    let report = svc.get_rec_run_detail("2026-12-31").await.unwrap();
    assert_eq!(report.items[0].price_rub, Some(1000.));
    assert_eq!(report.items[0].sales_30d, Some(750));
    assert_eq!(report.items[0].delta_sales_pct, None);
    assert_eq!(
        archive.batches[&earlier].funnel.as_ref().unwrap().selected,
        Some(2)
    );
    assert_eq!(archive.batches[&earlier].notes, ["2026-12-31"]);
    assert_eq!(archive.batches[&earlier].count, 2);
    svc.submit_decision(DecisionInput {
        product_key: "ozon:1".into(),
        action: "watch".into(),
        reason_code: None,
        reason_note: None,
    })
    .await
    .unwrap();
    let (latest, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(archive.pending, 2);
    assert_eq!(latest.items.len(), 2);
    assert!(latest.items[0].is_watchlisted);
    assert_eq!(latest.items[0].run_date, earlier.succ_opt());
    assert_eq!(latest.items[0].price_rub, Some(1290.));
    assert_eq!(archive.cards[0].current_decision.as_deref(), Some("watch"));
    assert_eq!(archive.cards[0].watch_days, Some(0));
    svc.save_recommendations(batch("2027-01-02", &[]), "test")
        .await
        .unwrap();
    let (empty, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(empty.items.len(), 1);
    assert!(empty.all_items.is_empty());
    assert_eq!(archive.pending, 2);
    assert_eq!(archive.dates.len(), 2);
    assert_eq!(archive.cards[0].run_date, earlier.succ_opt());
    assert_eq!(archive.cards.len(), 4);
    assert_eq!(archive.newest_older_cards().count(), 3);
    assert_eq!(
        archive.cards_between(earlier, earlier)[0].price_rub,
        Some(1000.)
    );
    assert_eq!(
        archive
            .cards_between(earlier, earlier.succ_opt().unwrap())
            .len(),
        4
    );
    svc.undo_last_decision().await.unwrap();
    let (_, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(archive.pending, 3);
    assert!(archive.cards.iter().all(|p| p.current_decision.is_none()));
}

#[tokio::test]
async fn a_watch_without_a_recommendation_does_not_create_a_candidate_date() {
    let svc = setup_service().await;
    svc.save_recommendations(batch("2026-12-24", &["1"]), "test")
        .await
        .unwrap();
    svc.submit_decision(DecisionInput {
        product_key: "ozon:1".into(),
        action: "watch".into(),
        reason_code: None,
        reason_note: None,
    })
    .await
    .unwrap();
    sqlx::query("DELETE FROM recommendations WHERE product_key = 'ozon:1'")
        .execute(svc.db().pool())
        .await
        .unwrap();
    let (queue, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(queue.items.len(), 1);
    assert!(queue.items[0].is_watchlisted);
    assert_eq!(queue.items[0].run_date, None);
    assert_eq!(queue.items[0].price_rub, Some(1290.));
    assert!(queue.all_items.is_empty());
    assert_eq!(archive.pending, 0);
    assert!(archive.dates.is_empty());
}

#[tokio::test]
async fn a_selection_day_is_accessible_beyond_the_history_page_limit() {
    let svc = setup_service().await;
    let first = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
    svc.save_recommendations(batch(&first.to_string(), &["1"]), "test")
        .await
        .unwrap();
    for i in 1..=201 {
        let date = (first + Days::new(i)).to_string();
        sqlx::query("INSERT INTO rec_runs (run_id,run_date,requested,actual_count,skill_version,created_at,updated_at) VALUES (?1,?1,1,0,'test',?1,?1)")
            .bind(date).execute(svc.db().pool()).await.unwrap();
    }
    let (latest, archive) = svc.selection_snapshot().await.unwrap();
    assert!(latest.all_items.is_empty());
    assert_eq!(archive.dates.into_iter().collect::<Vec<_>>(), [first]);
    assert_eq!(archive.cards[0].run_date, Some(first));
    assert_eq!(archive.pending, 1);
}

fn current_batch(
    ctx: &crate::models::DailyContext,
    id: &str,
    category: &str,
    skus: std::ops::RangeInclusive<i64>,
) -> SaveRecommendationsRequest {
    let mut request = batch(&ctx.daily_plan.run_date, &[]);
    request.requested = ctx.daily_plan.requested;
    request.attempt_id = Some(ctx.attempt_id.clone());
    request.batch_id = Some(id.into());
    request.skill_version = "2.4".into();
    request.funnel = None;
    request.items = skus
        .map(|sku| {
            let mut item = sample_rec_item(&sku.to_string(), "商品");
            item.category_id = Some(category.into());
            item.category = None;
            item
        })
        .collect();
    request
}

#[tokio::test]
async fn thirty_slots_are_shared_by_new_and_reentering_products_at_the_same_score_weight() {
    use crate::models::WriteAction;
    use crate::service::eligibility::Reason;
    let svc = setup_service().await;
    let ctx = svc.daily_context("test", None, &[]).await.unwrap();
    let today: NaiveDate = ctx.daily_plan.run_date.parse().unwrap();
    let mut old = batch(
        &(today - Days::new(10)).to_string(),
        &["31", "32", "33", "34"],
    );
    for item in &mut old.items {
        item.sales_30d = Some(1000);
    }
    svc.save_recommendations(old, "test").await.unwrap();
    let mut req = current_batch(&ctx, "mixed", "pet-products", 1..=34);
    // All four previous products meet the growth threshold. Only three
    // beat the new candidates, regardless of their supplied total_score.
    for item in &mut req.items[30..33] {
        item.scores.demand = 5.;
        item.total_score = 3.;
    }
    req.items[33].scores.demand = 3.;
    req.items[33].total_score = 5.;
    let saved = svc.save_recommendations(req, "test").await.unwrap();
    assert_eq!((saved.added_count, saved.daily_plan.remaining), (30, 0));
    let count = |reason| {
        saved
            .item_results
            .iter()
            .filter(|r| r.action == WriteAction::Added && r.check.reason == reason)
            .count()
    };
    assert_eq!((count(Reason::New), count(Reason::SalesGrowth)), (27, 3));
    assert_eq!(saved.item_results[33].action, WriteAction::Skipped);
    let detail = svc
        .get_rec_run_detail(&ctx.daily_plan.run_date)
        .await
        .unwrap();
    assert_eq!(
        detail
            .items
            .iter()
            .take(4)
            .map(|x| x.sku.as_str())
            .collect::<Vec<_>>(),
        ["31", "32", "33", "1"]
    );
    let mut next = batch(&(today + Days::new(1)).to_string(), &["31", "32", "34"]);
    next.items[0].sales_30d = Some(2249);
    next.items[1].sales_30d = Some(2250);
    let next = svc.save_recommendations(next, "test").await.unwrap();
    assert_eq!(next.item_results[0].check.reason, Reason::Recent);
    assert_eq!(next.item_results[1].check.previous_sales_30d, Some(1500));
    assert_eq!(next.item_results[2].check.previous_sales_30d, Some(1000));
    assert_eq!(next.added_count, 2);
}

#[tokio::test]
async fn remaining_daily_slots_go_to_the_top_scores_and_the_report_explains_the_gap() {
    let svc = setup_service().await;
    let mut settings = svc.get_settings().await.unwrap();
    settings.rec_count = 98;
    svc.update_settings(settings.clone()).await.unwrap();
    let a = svc.daily_context("test", None, &[]).await.unwrap();
    let req = current_batch(&a, "morning", "clothing", 1..=98);
    assert_eq!(
        svc.save_recommendations(req, "test")
            .await
            .unwrap()
            .added_count,
        98
    );
    settings.category_scope_enabled = true;
    settings.target_categories = serde_json::from_value(serde_json::json!([
        {"id":"pet-products","name_zh":"宠物用品","quota":5}
    ]))
    .unwrap();
    svc.update_settings(settings).await.unwrap();
    let b = svc.daily_context("test", None, &[]).await.unwrap();
    assert_eq!(
        (b.daily_plan.remaining, b.daily_plan.limited_by_daily_cap),
        (2, 3)
    );
    let mut req = current_batch(&b, "afternoon", "pet-products", 99..=103);
    for (item, demand) in req.items.iter_mut().zip([3., 3.1, 3.2, 4., 5.]) {
        item.scores.demand = demand;
    }
    let saved = svc.save_recommendations(req, "test").await.unwrap();
    assert_eq!((saved.added_count, saved.daily_plan.day_total), (2, 100));
    assert!(saved.daily_plan.selected_keys.contains("ozon:103"));
    assert!(saved.daily_plan.selected_keys.contains("ozon:102"));
    svc.report_attempt_status(
        "daily",
        &b.daily_plan.run_date,
        "ok",
        None,
        Some(&b.attempt_id),
        "test",
    )
    .await
    .unwrap();
    let report = svc
        .get_rec_run_detail(&b.daily_plan.run_date)
        .await
        .unwrap();
    assert_eq!(report.status, "partial");
    assert_eq!(
        report
            .outcome
            .as_ref()
            .unwrap()
            .summary(report.actual_count, report.requested),
        "今日累计 100 款 · 宠物用品 2/5 款 · 本轮新增 2 款 · 受每日上限影响，未补足 3 款"
    );
}
