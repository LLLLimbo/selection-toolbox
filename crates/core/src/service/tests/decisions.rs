use super::setup_service;
use crate::models::{DecisionInput, SelectionCandidate};
use crate::service::eligibility::Reason;

fn action(value: &str) -> DecisionInput {
    DecisionInput {
        product_key: "ozon:1".into(),
        action: value.into(),
        reason_code: (value == "pass").then(|| "competition".into()),
        reason_note: None,
    }
}

#[tokio::test]
async fn find_and_restore_oldest_of_201_without_overriding_a_later_decision() {
    let svc = setup_service().await;
    sqlx::raw_sql(
        "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<201)
         INSERT INTO products(product_key,sku,title_ru,first_seen_at,updated_at)
             SELECT 'ozon:'||x,x,'title','now','now' FROM n;
         INSERT INTO decisions(decision_id,product_key,action,reason_code,decided_at)
             SELECT sku,product_key,'pass','competition','2020-01-01' FROM products ORDER BY CAST(sku AS INTEGER);
         INSERT INTO rec_runs(run_id,run_date,requested,actual_count,skill_version,created_at,updated_at)
             VALUES ('a','2020-01-01',1,1,'2','now','now'),('b','2020-02-01',1,1,'2','now','now');
         INSERT INTO recommendations(run_id,run_date,product_key,rank,tier,total_score,scores_json,created_at,sales_30d_at_selection)
             VALUES ('a','2020-01-01','ozon:1',1,'main',4,'{}','now',1000),
                    ('b','2020-02-01','ozon:1',1,'main',4,'{}','now',1000);"
    ).execute(svc.db().pool()).await.unwrap();
    let page = svc.passed_page("", 4, 50).await.unwrap();
    assert_eq!(
        (page.total, page.items.len(), page.items[0].sku.as_str()),
        (201, 1, "1")
    );
    let found = svc.passed_page("ozon:201", 0, 50).await.unwrap();
    assert_eq!((found.total, found.items[0].sku.as_str()), (1, "201"));
    let ctx = svc.daily_context("test", None, &[]).await.unwrap();
    let candidate = SelectionCandidate {
        product_key: "ozon:1".into(),
        sku: "1".into(),
        sales_30d: Some(2000),
        category_id: Some("clothing".into()),
        ..Default::default()
    };
    let preview = svc
        .daily_context("test", Some(&ctx.attempt_id), &[candidate])
        .await
        .unwrap();
    assert_eq!(preview.item_results[0].reason, Reason::Passed);
    for name in ["watch", "candidate", "research"] {
        assert!(svc.submit_decision(action(name)).await.is_err());
    }
    assert!(svc.enqueue_research_task("ozon:1", 0, None).await.is_err());
    svc.restore_passed_item("ozon:1").await.unwrap();
    let page = svc.passed_page("", 4, 50).await.unwrap();
    assert_eq!((page.total, page.page, page.items.len()), (200, 3, 50));
    let (_, archive) = svc.selection_snapshot().await.unwrap();
    assert_eq!(archive.pending, 1);
    assert_eq!(svc.list_rec_runs(10).await.unwrap().len(), 2);
}

#[tokio::test]
async fn restoring_a_pass_resumes_the_watch_and_undo_removes_duplicate_legacy_passes() {
    let svc = setup_service().await;
    sqlx::query(
        "INSERT INTO products(product_key,sku,title_ru,first_seen_at,updated_at)
        VALUES ('ozon:1','1','title','now','now')",
    )
    .execute(svc.db().pool())
    .await
    .unwrap();
    svc.submit_decision(action("watch")).await.unwrap();
    let first = svc.submit_decision(action("pass")).await.unwrap();
    let next = svc.submit_decision(action("pass")).await.unwrap();
    assert_eq!(first.decision_id, next.decision_id);
    let late_snapshot = serde_json::from_value(
        serde_json::json!({"product_key":"ozon:1","sku":"1","sales_30d":9999}),
    )
    .unwrap();
    assert_eq!(
        svc.save_snapshots("2026-12-30", vec![late_snapshot], "test")
            .await
            .unwrap(),
        0
    );
    assert!(svc.list_watch_pool().await.unwrap().is_empty());
    assert_eq!(
        svc.get_feedback_summary().await.unwrap().pass_reasons_30d[0].n,
        1
    );
    sqlx::query(
        "INSERT INTO decisions(decision_id,product_key,action,decided_at)
        VALUES ('duplicate','ozon:1','pass',?)",
    )
    .bind(&first.decided_at)
    .execute(svc.db().pool())
    .await
    .unwrap();
    svc.restore_passed_item("ozon:1").await.unwrap();
    assert!(svc.list_passed_pool(10).await.unwrap().is_empty());
    assert_eq!(svc.list_watch_pool().await.unwrap().len(), 1);
    assert!(svc
        .get_feedback_summary()
        .await
        .unwrap()
        .pass_reasons_30d
        .is_empty());
    svc.submit_decision(action("pass")).await.unwrap();
    svc.undo_last_decision().await.unwrap();
    assert_eq!(
        svc.get_run_context("daily", "test")
            .await
            .unwrap()
            .watchlist
            .len(),
        1
    );
    sqlx::query(
        "INSERT INTO decisions(decision_id,product_key,action,decided_at)
        VALUES ('ancient','ozon:1','pass','2020-01-01')",
    )
    .execute(svc.db().pool())
    .await
    .unwrap();
    svc.restore_passed_item("ozon:1").await.unwrap();
    let undone: i64 =
        sqlx::query_scalar("SELECT undone FROM decisions WHERE decision_id='ancient'")
            .fetch_one(svc.db().pool())
            .await
            .unwrap();
    assert_eq!(undone, 0);
    assert_eq!(svc.list_watch_pool().await.unwrap().len(), 1);
}
