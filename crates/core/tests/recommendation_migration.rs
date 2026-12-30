#[path = "support/legacy_db.rs"]
mod legacy_db;

use ozon_sel_core::db::Database;

#[tokio::test]
async fn upgrade_uses_only_same_day_snapshots_and_never_rewrites_a_baseline() {
    for version in [3, 4] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        let pool = legacy_db::open(&path, version).await;
        if version == 4 {
            sqlx::query("INSERT INTO workspace_owner VALUES(1, ?)")
                .bind("c".repeat(64))
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO rec_runs(run_id,run_date,requested,actual_count,skill_version,created_at,updated_at)
             VALUES ('a','2026-01-02',3,2,'2.3','now','now');
             INSERT INTO recommendations(run_id,run_date,product_key,rank,tier,total_score,scores_json,created_at)
             VALUES ('a','2026-01-02','ozon:1',1,'main',95,'{}','now'),
                    ('a','2026-01-02','ozon:2',2,'main',85,'{}','now');
             INSERT INTO product_snapshots(product_key,snapshot_date,sales_30d,created_at)
             VALUES ('ozon:1','2026-01-02',950,'now'),('ozon:1','2026-01-03',980,'now'),
                    ('ozon:2','2026-01-01',111,'now'),('ozon:2','2026-01-03',333,'now');
             INSERT INTO decisions(decision_id,product_key,action,decided_at)
             VALUES ('d','ozon:1','pass','now');"
        ).execute(&pool).await.unwrap();
        pool.close().await;
        let db = Database::open(&path).await.unwrap();
        sqlx::query("UPDATE product_snapshots SET sales_30d=999")
            .execute(db.pool())
            .await
            .unwrap();
        db.close().await;
        let db = Database::open(&path).await.unwrap();
        let rows: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT baseline_source, sales_30d_at_selection FROM recommendations ORDER BY rank",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(
            rows,
            [("snapshot".into(), Some(950)), ("snapshot".into(), None)]
        );
        let result: (i64,String,Option<String>) = sqlx::query_as(
            "SELECT actual_count, (SELECT action FROM decisions), (SELECT identity_hash FROM workspace_owner)
             FROM rec_runs",
        ).fetch_one(db.pool()).await.unwrap();
        assert_eq!(
            result,
            (2, "pass".into(), (version == 4).then(|| "c".repeat(64)))
        );
        assert!(
            sqlx::query("INSERT INTO recommendations SELECT * FROM recommendations")
                .execute(db.pool())
                .await
                .is_err()
        );
        let svc = ozon_sel_core::service::AppService::new(
            db.clone(),
            std::sync::Arc::new(ozon_sel_core::credentials::MemorySecretStore::default()),
            None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
        );
        svc.restore_passed_item("ozon:1").await.unwrap();
        let req=serde_json::from_value(serde_json::json!({
            "run_date":"2026-01-03","requested":1,"skill_version":"legacy",
            "items":[{"product_key":"ozon:1","sku":"1","sales_30d":1425,"title_ru":"name","tier":"main",
                "scores":{"demand":3,"trend":3,"comp":5,"proof":3,"after":3,"window":3,"ship":3},"total_score":3.4}]
        })).unwrap();
        let result = svc.save_recommendations(req, "legacy").await.unwrap();
        assert_eq!(result.added_count, 1);
        assert!(result.item_results[0].check.previous_from_snapshot);
        let detail = svc.get_rec_run_detail("2026-01-03").await.unwrap();
        assert_eq!(
            detail.items[0].resurfaced_reason.as_deref(),
            Some("复推 · 上次 2026-01-02（历史快照） · 月销 950 → 1,425 件（+50%）")
        );
        db.close().await;
    }
}
