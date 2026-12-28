use ozon_sel_core::credentials::{
    DianxiaomiCredential, MemorySecretStore, SecretStore, SeerfarCredential, KEY_DIANXIAOMI,
};
use ozon_sel_core::db::Database;
use ozon_sel_core::dianxiaomi::{compute_dxm_sign, DianxiaomiClient};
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
    let service = AppService::new(db, secrets, None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));

    use ozon_sel_core::service::DriveStatus;
    service.set_drive_status(DriveStatus::checked(Some(DeviceLockInfo {
        device_id: "dev_other".to_string(),
        hostname: "OTHER-PC".to_string(),
        heartbeat_at: chrono::Utc::now().to_rfc3339(),
        is_other_device: true,
    }), chrono::Utc::now(), None));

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
    service.set_drive_status(DriveStatus::default());
    service
        .save_seerfar_credential(SeerfarCredential {
            username: "u".to_string(),
            password: "p".to_string(),
        })
        .await
        .expect("Write should succeed once read-only lock is cleared");
}

#[tokio::test]
async fn test_dianxiaomi_credential_sanitizes_copy_paste_whitespace_on_save_and_load() {
    let db = Database::open_in_memory().await.unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    let service = AppService::new(db, secrets.clone(), None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));

    // 1. Saving credentials with spaces, newlines, BOM, and zero-width chars sanitizes both keyring and masked_hint
    service
        .save_dianxiaomi_credential(DianxiaomiCredential {
            app_id: " f2abc987d43\r\n".to_string(),
            app_secret: "\u{FEFF}sec_123\u{200B} ".to_string(),
            access_token: "\tacc_tok\u{00A0}".to_string(),
            refresh_token: " ref_tok\n".to_string(),
            access_token_expires_at: None,
            refresh_token_expires_at: None,
        })
        .await
        .unwrap();

    let loaded = service.load_dianxiaomi_credential().await.unwrap().unwrap();
    assert_eq!(loaded.app_id, "f2abc987d43");
    assert_eq!(loaded.app_secret, "sec_123");
    assert_eq!(loaded.access_token, "acc_tok");
    assert_eq!(loaded.refresh_token, "ref_tok");

    let statuses = service.list_credential_statuses().await.unwrap();
    let dxm = statuses.iter().find(|s| s.system == "dianxiaomi").unwrap();
    assert_eq!(dxm.masked_hint.as_deref(), Some("f2a••••d43"));

    // 2. Legacy dirty JSON already stored in OS keyring before upgrade is sanitized on load
    secrets
        .set_secret(
            KEY_DIANXIAOMI,
            r#"{"app_id":" f2legacy9d43","app_secret":" sec_legacy ","access_token":" tok_legacy\n","refresh_token":" ref_legacy ","access_token_expires_at":null,"refresh_token_expires_at":null}"#,
        )
        .unwrap();
    let healed = service.load_dianxiaomi_credential().await.unwrap().unwrap();
    assert_eq!(healed.app_id, "f2legacy9d43");
    assert_eq!(healed.app_secret, "sec_legacy");
    assert_eq!(healed.access_token, "tok_legacy");
    assert_eq!(healed.refresh_token, "ref_legacy");
}

#[tokio::test]
async fn test_dianxiaomi_sign_sanitization_and_clock_skew_retry() {
    use chrono::{Duration, Utc};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    // Signature ignores copy-paste whitespace and zero-width characters
    let clean = compute_dxm_sign("f2abc987d43", "secret123", "1700000000000", "/v1/shop/all", "a1B2c")
        .unwrap();
    let dirty = compute_dxm_sign(
        " f2abc987d43\n",
        "\u{FEFF}secret123\u{200B} ",
        "1700000000000",
        "/v1/shop/all",
        "a1B2c",
    )
    .unwrap();
    assert_eq!(clean, dirty);

    // Mock server enforces clean headers, valid signature, and server clock within 60s of +10min shifted time
    struct SkewedServerResponder {
        server_time: chrono::DateTime<Utc>,
        calls: Arc<AtomicUsize>,
    }

    impl Respond for SkewedServerResponder {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let date_hdr = self.server_time.format("%a, %d %b %Y %H:%M:%S GMT").to_string();
            let ts_str = request
                .headers
                .get("timestamp")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("0");
            let sign = request
                .headers
                .get("sign")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let ts_ms: i64 = ts_str.parse().unwrap_or(0);

            let random_key = &sign[..5.min(sign.len())];
            let expected_sign = compute_dxm_sign(
                "f2abc987d43",
                "secret123",
                ts_str,
                "/v1/shop/all",
                random_key,
            )
            .unwrap();

            let diff_ms = (self.server_time.timestamp_millis() - ts_ms).abs();
            if sign != expected_sign || diff_ms > 60_000 {
                return ResponseTemplate::new(200)
                    .insert_header("Date", date_hdr)
                    .set_body_json(json!({
                        "code": -1,
                        "data": null,
                        "msg": "签名错误",
                        "msgCode": "sign_error"
                    }));
            }

            ResponseTemplate::new(200)
                .insert_header("Date", date_hdr)
                .set_body_json(json!({
                    "code": 0,
                    "data": [{"dxmShopId": "1", "dxmShopName": "Ozon Shop", "platform": "OZON", "authStatus": 1}],
                    "msg": "Successful",
                    "msgCode": null
                }))
        }
    }

    let server = MockServer::start().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let shifted_server_time = Utc::now() + Duration::minutes(10);

    Mock::given(method("POST"))
        .and(path("/v1/shop/all"))
        .and(header("clientId", "f2abc987d43"))
        .and(header("accessToken", "acc_tok"))
        .respond_with(SkewedServerResponder {
            server_time: shifted_server_time,
            calls: calls.clone(),
        })
        .mount(&server)
        .await;

    let dirty_cred = DianxiaomiCredential {
        app_id: " f2abc987d43 ".to_string(),
        app_secret: "\tsecret123\r\n".to_string(),
        access_token: "\u{200B}acc_tok ".to_string(),
        refresh_token: " ref_tok ".to_string(),
        access_token_expires_at: None,
        refresh_token_expires_at: None,
    };
    let client = DianxiaomiClient::with_endpoints(dirty_cred, server.uri(), server.uri(), 0);
    let shops = client.list_shops(Some("OZON"), Some(1)).await.unwrap();
    assert_eq!(shops.len(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn test_configurable_insight_interval_days_and_due_calculation() {
    use chrono::{Duration, Utc};
    use ozon_sel_core::models::AppSettings;

    let db = Database::open_in_memory().await.unwrap();
    let pool = db.pool().clone();
    let secrets = Arc::new(MemorySecretStore::new());
    let service = AppService::new(db, secrets, None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));

    // 1. Default settings: insight_interval_days = 7, category_scope_enabled = false
    let defaults = service.get_settings().await.unwrap();
    assert_eq!(defaults.insight_interval_days, 7);
    assert!(!defaults.category_scope_enabled);

    // 2. With no prior insight, insight_due is true immediately
    let ctx_empty = service.get_run_context("daily", "test").await.unwrap();
    assert!(ctx_empty.insight_due);
    assert_eq!(ctx_empty.settings.insight_interval_days, 7);

    // 3. Clamping bounds (0 -> 1, 200 -> 90)
    let mut low = defaults.clone();
    low.insight_interval_days = 0;
    assert_eq!(service.update_settings(low).await.unwrap().insight_interval_days, 1);

    let mut high = defaults.clone();
    high.insight_interval_days = 200;
    assert_eq!(service.update_settings(high).await.unwrap().insight_interval_days, 90);

    // Use the scheduled selection day, which can differ from the UTC date.
    let today = chrono::NaiveDate::parse_from_str(&ctx_empty.run_date, "%Y-%m-%d").unwrap();
    let three_days_ago = (today - Duration::days(3)).format("%Y-%m-%d").to_string();
    let now_ts = Utc::now().to_rfc3339();
    sqlx::query(
        r#"INSERT INTO rec_runs (run_id, run_date, requested, actual_count, skill_version, status, insight_json, created_at, updated_at)
           VALUES ('run_3d_ago', ?, 30, 10, '2.1', 'ok', '{"headline":"test"}', ?, ?)"#,
    )
    .bind(&three_days_ago)
    .bind(&now_ts)
    .bind(&now_ts)
    .execute(&pool)
    .await
    .unwrap();

    // With interval = 7 days: 3 < 7 -> NOT due
    let weekly = AppSettings {
        insight_interval_days: 7,
        ..AppSettings::default()
    };
    service.update_settings(weekly).await.unwrap();
    let ctx_weekly = service.get_run_context("daily", "test").await.unwrap();
    assert!(!ctx_weekly.insight_due);
    assert_eq!(ctx_weekly.settings.insight_interval_days, 7);

    // With interval = 3 days: 3 >= 3 -> DUE
    let three_day = AppSettings {
        insight_interval_days: 3,
        ..AppSettings::default()
    };
    service.update_settings(three_day).await.unwrap();
    let ctx_3d = service.get_run_context("daily", "test").await.unwrap();
    assert!(ctx_3d.insight_due);
    assert_eq!(ctx_3d.settings.insight_interval_days, 3);

    // 5. After saving today's insight, even interval = 1 day is NOT due again on the same day
    let today_str = today.format("%Y-%m-%d").to_string();
    sqlx::query(
        r#"INSERT INTO rec_runs (run_id, run_date, requested, actual_count, skill_version, status, insight_json, created_at, updated_at)
           VALUES ('run_today', ?, 30, 10, '2.1', 'ok', '{"headline":"today"}', ?, ?)"#,
    )
    .bind(&today_str)
    .bind(&now_ts)
    .bind(&now_ts)
    .execute(&pool)
    .await
    .unwrap();

    let daily = AppSettings {
        insight_interval_days: 1,
        ..AppSettings::default()
    };
    service.update_settings(daily).await.unwrap();
    let ctx_daily_same_day = service.get_run_context("daily", "test").await.unwrap();
    assert!(!ctx_daily_same_day.insight_due);
    assert_eq!(ctx_daily_same_day.settings.insight_interval_days, 1);
}
