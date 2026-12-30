use super::setup_service;
use crate::models::{AppSettings, SelectionCandidate};
use crate::service::eligibility::Reason;

fn candidate(sku: &str) -> SelectionCandidate {
    SelectionCandidate {
        product_key: format!("ozon:{sku}"),
        sku: sku.into(),
        category: Some("宠物用品".into()),
        sales_30d: Some(1500),
        ..Default::default()
    }
}

#[tokio::test]
async fn preview_is_read_only_scoped_to_the_assistant_and_keeps_the_first_settings() {
    let svc = setup_service().await;
    let start = svc
        .daily_context("antigravity-stdio", None, &[])
        .await
        .unwrap();
    let json = serde_json::to_value(&start).unwrap();
    assert_eq!(json["settings"]["recommendation_growth_pct"], 50);
    assert_eq!(json["run_date"], json["daily_plan"]["run_date"]);
    let id = Some(start.attempt_id.as_str());
    assert!(svc
        .daily_context("workbuddy-cn-stdio", id, &[])
        .await
        .is_err());
    assert!(setup_service()
        .await
        .daily_context("antigravity-stdio", id, &[])
        .await
        .is_err());
    svc.update_settings(AppSettings {
        rec_count: 5,
        recommendation_growth_pct: 60,
        ..Default::default()
    })
    .await
    .unwrap();
    sqlx::query("INSERT INTO recommendations (run_id,run_date,product_key,rank,tier,total_score,scores_json,created_at,sales_30d_at_selection)
        VALUES ('prev',date(?,'-1 day'),'ozon:1',1,'main',4,'{}','now',1000)")
        .bind(&start.daily_plan.run_date).execute(svc.db().pool()).await.unwrap();
    let check = svc
        .daily_context(
            "antigravity-http",
            id,
            &[candidate("1"), candidate("1"), candidate("bad")],
        )
        .await
        .unwrap();
    assert_eq!(check.daily_plan.requested, 30);
    assert_eq!(check.item_results[0].previous_sales_30d, Some(1000));
    assert_eq!(check.item_results[0].reason, Reason::SalesGrowth);
    assert_eq!(check.item_results[1].reason, Reason::DuplicateInBatch);
    assert_eq!(check.item_results[2].reason, Reason::InvalidSku);
    let new = svc
        .daily_context("antigravity-http", None, &[])
        .await
        .unwrap();
    let check = svc
        .daily_context("antigravity-http", Some(&new.attempt_id), &[candidate("1")])
        .await
        .unwrap();
    assert_eq!(check.daily_plan.remaining, 5);
    assert_eq!(check.item_results[0].reason, Reason::Recent);
    let counts:(i64,i64,i64)=sqlx::query_as("SELECT (SELECT COUNT(*) FROM rec_runs),(SELECT COUNT(*) FROM recommendations),(SELECT COUNT(*) FROM recommendation_batches)")
        .fetch_one(svc.db().pool()).await.unwrap();
    assert_eq!(counts, (0, 1, 0));
}

#[tokio::test]
async fn preview_reads_current_decisions_open_tasks_development_pool_and_keywords() {
    let svc = setup_service().await;
    let start = svc.daily_context("test", None, &[]).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO decisions(decision_id,product_key,action,decided_at,undone) VALUES
        ('a','ozon:1','pass','2024',0),('b','ozon:1','watch','2024',0),
        ('c','ozon:1','candidate','2025',1),('d','ozon:2','research','2025',0),
        ('e','ozon:3','pass','2024',0),('f','ozon:4','candidate','2025',0);
        INSERT INTO developed_products (product_key,stage,created_at,updated_at) VALUES ('ozon:5','listed','now','now');
        INSERT INTO research_tasks(task_id,product_key,sku,title_ru,status,created_at,updated_at)
        VALUES ('t','ozon:6','6','title','running','now','now'),('r','ozon:2','2','title','completed','now','now');
        INSERT INTO exclude_keywords(keyword_ru,reason,until_date,created_at) VALUES
        ('Кот    марка','ip_risk','9999-12-31','now'),('zzz','ip_risk','2000-01-01','now');"
    ).execute(svc.db().pool()).await.unwrap();
    let mut cs = (1..=8)
        .map(|i| candidate(&i.to_string()))
        .collect::<Vec<_>>();
    cs[6].core_keyword_ru = Some(" кот Марка игрушка".into());
    cs[7].core_keyword_ru = Some("zzz".into());
    let checked = svc
        .daily_context("test", Some(&start.attempt_id), &cs)
        .await
        .unwrap();
    assert_eq!(
        checked
            .item_results
            .iter()
            .map(|c| c.reason)
            .collect::<Vec<_>>(),
        [
            Reason::Watch,
            Reason::InResearch,
            Reason::Passed,
            Reason::Candidate,
            Reason::Developed,
            Reason::InResearch,
            Reason::KeywordExcluded,
            Reason::New
        ]
    );
    assert_eq!(
        checked.item_results[7].category_id.as_deref(),
        Some("pet-products")
    );
    assert_eq!(checked.daily_plan.day_total, 0);
}
