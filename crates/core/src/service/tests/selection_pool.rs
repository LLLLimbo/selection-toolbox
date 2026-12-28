use super::{sample_rec_item, setup_service};
use crate::models::{DecisionInput, SaveRecommendationsRequest};
use chrono::{Days, NaiveDate};

fn batch(date: &str, skus: &[&str]) -> SaveRecommendationsRequest {
    SaveRecommendationsRequest {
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
