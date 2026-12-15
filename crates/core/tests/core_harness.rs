use ozon_sel_core::credentials::{MemorySecretStore, SeerfarCredential};
use ozon_sel_core::db::Database;
use ozon_sel_core::economics::{
    calculate_margin_at_cost, calculate_purchase_ceiling, compute_packed_weight_g,
};
use ozon_sel_core::error::CoreError;
use ozon_sel_core::models::{DeviceLockInfo, EconomicsConfig};
use ozon_sel_core::service::AppService;
use std::collections::BTreeSet;
use std::sync::Arc;
use tempfile::tempdir;

#[tokio::test]
async fn test_sqlite_forward_migrations_wal_and_pre_migration_backup() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("ozon_selection.db");

    // 1. Fresh DB opens in WAL mode with foreign_keys=ON and passes integrity_check
    let db = Database::open(&db_path).await.unwrap();

    let journal_mode: (String,) = sqlx::query_as("PRAGMA journal_mode;")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(journal_mode.0.to_lowercase(), "wal");

    let foreign_keys: (i64,) = sqlx::query_as("PRAGMA foreign_keys;")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(foreign_keys.0, 1);

    let integrity: (String,) = sqlx::query_as("PRAGMA integrity_check;")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(integrity.0.to_lowercase(), "ok");

    // Verify essential business tables exist after forward migrations
    let rows: Vec<(String,)> =
        sqlx::query_as("SELECT name FROM sqlite_master WHERE type = 'table'")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let tables: BTreeSet<String> = rows.into_iter().map(|r| r.0).collect();

    for required in [
        "products",
        "rec_runs",
        "recommendations",
        "decisions",
        "developed_products",
        "research_tasks",
        "research_reports",
        "product_snapshots",
        "session_locks",
        "settings",
        "audit_log",
        "credentials_meta",
        "dxm_items",
        "drive_sync_meta",
    ] {
        assert!(
            tables.contains(required),
            "Expected migrated table `{required}` to exist, got: {tables:?}"
        );
    }

    drop(db);

    // 2. Re-opening an existing non-empty DB creates a safety pre_migration_backups/*.db.bak
    let _db2 = Database::open(&db_path).await.unwrap();
    let backup_dir = dir.path().join("pre_migration_backups");
    let backups: Vec<_> = std::fs::read_dir(&backup_dir)
        .expect("pre_migration_backups dir should exist")
        .filter_map(|e| e.ok())
        .collect();
    assert!(
        !backups.is_empty(),
        "Re-opening existing DB must create a pre-migration safety backup"
    );
}

#[test]
fn test_economics_four_tier_golden_boundaries_and_margin_consistency() {
    let cfg = EconomicsConfig::default();

    // (price_rub, raw_weight_g, expected_group)
    // Note: packed_weight = raw + max(10%, 30g)
    //   raw 450g -> packed 495g (<= 500g)
    //   raw 460g -> packed 506g (> 500g)
    //   raw 1800g -> packed 1980g (<= 2000g)
    //   raw 1900g -> packed 2090g (> 2000g)
    let cases = [
        (1200.0, 200.0, "Extra Small"),
        (1500.0, 450.0, "Extra Small"),
        (1500.0, 460.0, "Budget"),
        (1501.0, 450.0, "Small"),
        (7000.0, 1800.0, "Small"),
        (7001.0, 450.0, "Big"),
        (2500.0, 1900.0, "Big"),
    ];

    for (price_rub, raw_weight_g, expected_group) in cases {
        let res = calculate_purchase_ceiling(&cfg, None, None, price_rub, raw_weight_g, 10.0);
        assert_eq!(
            res.logistics_group, expected_group,
            "Mismatch for price={price_rub}, raw_weight={raw_weight_g}, packed={}",
            res.packed_weight_g
        );
        assert!(res.logistics_cny > 0.0);

        // Self-consistency invariant: plugging ceiling back into margin calc must recover target_margin_pct
        let margin_at_ceiling = calculate_margin_at_cost(
            &cfg,
            None,
            None,
            price_rub,
            raw_weight_g,
            10.0,
            res.purchase_ceiling_cny,
        );
        assert!(
            (margin_at_ceiling - cfg.target_margin_pct).abs() <= 0.3,
            "Margin/ceiling mismatch for price={price_rub}, weight={raw_weight_g}: got {margin_at_ceiling}%, expected ~{}%",
            cfg.target_margin_pct
        );
    }

    // Platform logistics fee clamp checks (2%, clamped to [15, 200] RUB)
    let low_price = calculate_purchase_ceiling(&cfg, None, None, 300.0, 100.0, 5.0);
    assert!((low_price.platform_logistics_fee_rub - 15.0).abs() < 0.01);

    let high_price = calculate_purchase_ceiling(&cfg, None, None, 20000.0, 500.0, 5.0);
    assert!((high_price.platform_logistics_fee_rub - 200.0).abs() < 0.01);

    // Packed weight boundary: 300g is exact inflection where 10% == 30g
    assert!((compute_packed_weight_g(250.0) - 280.0).abs() < 0.01);
    assert!((compute_packed_weight_g(300.0) - 330.0).abs() < 0.01);
    assert!((compute_packed_weight_g(500.0) - 550.0).abs() < 0.01);
}

#[tokio::test]
async fn test_read_only_device_lock_blocks_writes() {
    let db = Database::open_in_memory().await.unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let service = AppService::new(db, secrets, None);

    service.set_read_only_lock(Some(DeviceLockInfo {
        device_id: "dev_other".to_string(),
        hostname: "OTHER-PC".to_string(),
        heartbeat_at: "2026-12-15T00:00:00Z".to_string(),
        is_other_device: true,
    }));

    let err = service
        .save_seerfar_credential(SeerfarCredential {
            username: "u".to_string(),
            password: "p".to_string(),
        })
        .await
        .expect_err("Write must be blocked while another device holds Drive lock");

    assert!(
        matches!(err, CoreError::ReadOnly(_)),
        "Expected CoreError::ReadOnly, got: {err:?}"
    );

    // Releasing the foreign lock restores write access
    service.set_read_only_lock(None);
    service
        .save_seerfar_credential(SeerfarCredential {
            username: "u".to_string(),
            password: "p".to_string(),
        })
        .await
        .expect("Write should succeed once read-only lock is cleared");
}
