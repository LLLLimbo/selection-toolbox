use ozon_sel_core::credentials::{MemorySecretStore, SeerfarCredential};
use ozon_sel_core::db::Database;
use ozon_sel_core::service::AppService;
use ozon_sel_mcp::dispatcher::dispatch_tool;
use ozon_sel_mcp::server::{DirectToolExecutor, OzonSelectionMcpServer};
use ozon_sel_mcp::stdio_compat::serve_stdio_compat;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

#[path = "mcp_protocol_harness/scoring.rs"]
mod scoring;
#[path = "mcp_protocol_harness/dedup.rs"]
mod dedup;

const CALLER: &str = "antigravity-stdio";

const EXPECTED_TOOLS: [&str; 16] = [
    "acquire_session_lock",
    "claim_research_task",
    "fail_research_task",
    "get_credential",
    "get_feedback_summary",
    "get_product_history",
    "get_run_context",
    "get_selection_preferences",
    "heartbeat_research_task",
    "ping",
    "release_session_lock",
    "report_run_status",
    "save_recommendations",
    "save_snapshots",
    "search_inventory",
    "submit_research_report",
];

async fn send_json_line<W: AsyncWrite + Unpin>(w: &mut W, payload: &Value) {
    let line = serde_json::to_string(payload).expect("serialize JSON-RPC frame");
    w.write_all(line.as_bytes()).await.unwrap();
    w.write_all(b"\n").await.unwrap();
    w.flush().await.unwrap();
}

async fn read_json_line(
    lines: &mut tokio::io::Lines<BufReader<tokio::io::DuplexStream>>,
) -> Value {
    let raw = lines
        .next_line()
        .await
        .expect("read stream")
        .expect("expected JSON-RPC response line");
    serde_json::from_str(&raw).expect("valid JSON-RPC response")
}

async fn setup_service() -> AppService {
    let db = Database::open_in_memory().await.unwrap();
    let secrets = Arc::new(MemorySecretStore::new());
    AppService::new(db, secrets, None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC))
}

#[tokio::test]
async fn test_stdio_handshake_lists_exact_16_tools_and_executes_ping() {
    let service = setup_service().await;
    let server = OzonSelectionMcpServer::new(Arc::new(DirectToolExecutor::new(service)));

    let (mut client_write, srv_read) = tokio::io::duplex(64 * 1024);
    let (srv_write, client_read) = tokio::io::duplex(64 * 1024);
    let srv_handle = tokio::spawn(async move {
        let _ = serve_stdio_compat(server, srv_read, srv_write).await;
    });

    let mut lines = BufReader::new(client_read).lines();

    // Pre-init discovery probe (Antigravity compatibility)
    send_json_line(
        &mut client_write,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {}}),
    )
    .await;
    let discover_resp = read_json_line(&mut lines).await;
    assert_eq!(discover_resp["id"], 1);
    assert_eq!(discover_resp["error"]["code"], -32601);

    // Standard initialize
    send_json_line(
        &mut client_write,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "harness", "version": "1.0"}
            }
        }),
    )
    .await;
    let init_resp = read_json_line(&mut lines).await;
    assert_eq!(init_resp["id"], 2);
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "ozon-selection");

    // Deliberately skip `notifications/initialized` and send `tools/list` directly
    // to verify stdio_compat synthesizes the initialized notification cleanly.
    send_json_line(
        &mut client_write,
        &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}}),
    )
    .await;
    let list_resp = read_json_line(&mut lines).await;
    assert_eq!(list_resp["id"], 3);

    let actual_tools: BTreeSet<String> = list_resp["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("tool name").to_string())
        .collect();
    let expected_tools: BTreeSet<String> = EXPECTED_TOOLS.iter().map(|s| s.to_string()).collect();
    assert_eq!(actual_tools, expected_tools);

    // Execute a real `tools/call` for `ping` over stdio JSON-RPC
    send_json_line(
        &mut client_write,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {"name": "ping", "arguments": {}}
        }),
    )
    .await;
    let ping_resp = read_json_line(&mut lines).await;
    assert_eq!(ping_resp["id"], 4);
    assert_ne!(ping_resp["result"]["isError"], json!(true));
    let payload_text = ping_resp["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    let payload: Value = serde_json::from_str(payload_text).expect("ping JSON payload");
    assert_eq!(payload["ok"], json!(true));

    drop(client_write);
    let _ = srv_handle.await;
}

#[tokio::test]
async fn daily_scope_and_partial_report_keep_the_targets_of_their_own_runs() {
    use ozon_sel_core::models::AppSettings;
    let service = setup_service().await;
    let date = "2026-12-23";
    // A saved but disabled list, with a duplicate left by an older desktop build.
    let settings = AppSettings {
        target_categories: serde_json::from_value(json!([
            {"id":"construction-and-renovation/construction-and-renovation/household-lighting","name_zh":"家用照明","quota":5},
            {"id":"construction-and-renovation/household-lighting","name_zh":"家用照明","quota":5},
            {"id":"pet-products","name_zh":"宠物用品","quota":5}
        ])).unwrap(),
        ..AppSettings::default()
    };
    let raw = serde_json::to_string(&settings).unwrap();
    sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES ('app_settings', ?, ?)")
        .bind(&raw)
        .bind(date)
        .execute(service.db().pool())
        .await
        .unwrap();
    let ctx = dispatch_tool(&service, "get_run_context", json!({"purpose":"daily"}), CALLER).await;
    let prefs = dispatch_tool(&service, "get_selection_preferences", json!({}), CALLER).await;
    assert_eq!(ctx["settings"]["rec_count"], 30);
    assert_eq!(prefs["category_scope_enabled"], false);
    assert_eq!(ctx["settings"]["target_categories"], prefs["target_categories"]);
    assert_eq!(prefs["target_categories"].as_array().unwrap().len(), 2);
    assert_eq!(prefs["target_categories"][0]["id"], "construction-and-renovation/household-lighting");
    let unchanged: String = sqlx::query_scalar("SELECT value_json FROM settings WHERE key='app_settings'")
        .fetch_one(service.db().pool()).await.unwrap();
    assert_eq!(unchanged, raw);

    let batch = |skus: &[u32]| {
        let items: Vec<_> = skus.iter().map(|sku| json!({
            "product_key": format!("ozon:{sku}"), "sku": sku.to_string(),
            "title_ru":"Товар", "tier":"watch", "total_score":3.0,
            "scores":{"demand":3,"trend":3,"comp":3,"proof":3,"after":3,"window":3,"ship":3}
        })).collect();
        json!({"run_date":date, "skill_version":"test", "requested":30, "items":items})
    };
    let saved = dispatch_tool(&service, "save_recommendations", batch(&[1, 2, 3, 4]), CALLER).await;
    assert_eq!(saved["saved_count"], 4);
    let status = dispatch_tool(
        &service,
        "report_run_status",
        json!({"run_type":"daily", "run_date":date, "status":"partial", "message":"会话中断"}),
        CALLER,
    ).await;
    assert_eq!(status["ok"], true);

    let mut next = service.get_settings().await.unwrap();
    next.category_scope_enabled = true;
    service.update_settings(next).await.unwrap();
    let next_prefs = dispatch_tool(&service, "get_selection_preferences", json!({}), CALLER).await;
    let next_ctx = dispatch_tool(&service, "get_run_context", json!({"purpose":"daily"}), CALLER).await;
    assert_eq!(next_ctx["settings"]["category_scope_enabled"], true);
    assert_eq!(next_prefs["category_scope_enabled"], true);
    let rules = next_prefs["target_categories"].as_array().unwrap();
    assert_eq!(rules.iter().map(|r| r["quota"].as_i64().unwrap()).sum::<i64>(), 10);
    let report = service.get_rec_run_detail(date).await.unwrap();
    assert_eq!(report.status, "partial");
    assert_eq!((report.actual_count, report.requested), (4, 30));
    let today = service.get_today_queue().await.unwrap();
    assert_eq!((today.all_items.len(), today.requested), (4, 30));

    // Updating a product and adding another on the same date must not discard the previous three.
    let saved = dispatch_tool(&service, "save_recommendations", batch(&[4, 5]), CALLER).await;
    assert_eq!(saved["saved_count"], 2);
    let report = service.get_rec_run_detail(date).await.unwrap();
    assert_eq!(report.items.len(), 5);
    assert_eq!(report.actual_count, 5);
    assert_eq!(service.list_rec_runs(1).await.unwrap()[0].actual_count, 5);
    let stored: i64 = sqlx::query_scalar("SELECT actual_count FROM rec_runs WHERE run_date = ?")
        .bind(date)
        .fetch_one(service.db().pool())
        .await
        .unwrap();
    assert_eq!(stored, 5);
}

#[tokio::test]
async fn test_all_16_mcp_tools_end_to_end_lifecycle() {
    let service = setup_service().await;
    service
        .save_seerfar_credential(SeerfarCredential {
            username: "tester@example.com".to_string(),
            password: "secret-password".to_string(),
        })
        .await
        .unwrap();
    service
        .update_settings(ozon_sel_core::models::AppSettings {
            category_scope_enabled: true,
            target_categories: vec![ozon_sel_core::models::TargetCategoryRule {
                id: "construction-and-renovation/household-lighting".to_string(),
                name_zh: "家用照明".to_string(),
                path_zh: "建筑和装修 / 家用照明".to_string(),
                name_en: "Household Lighting".to_string(),
                name_ru: "".to_string(),
                quota: 5,
            }],
            custom_preferences: "优先轻小件（≤ 500 g）".to_string(),
            ..ozon_sel_core::models::AppSettings::default()
        })
        .await
        .unwrap();

    // 1. ping
    let ping = dispatch_tool(&service, "ping", json!({}), CALLER).await;
    assert_eq!(ping["ok"], json!(true));

    // 2. get_run_context
    let ctx = dispatch_tool(
        &service,
        "get_run_context",
        json!({"purpose": "daily"}),
        CALLER,
    )
    .await;
    assert!(ctx["run_date"].is_string());
    assert!(ctx["economics"]["logistics_groups"].is_array());
    assert_eq!(ctx["settings"]["custom_preferences"], json!("优先轻小件（≤ 500 g）"));

    // 2b. get_selection_preferences
    let prefs = dispatch_tool(&service, "get_selection_preferences", json!({}), CALLER).await;
    assert_eq!(prefs["category_scope_enabled"], json!(true));
    assert_eq!(prefs["target_categories"][0]["name_zh"], json!("家用照明"));
    assert_eq!(prefs["target_categories"][0]["quota"], json!(5));
    assert_eq!(prefs["custom_preferences"], json!("优先轻小件（≤ 500 g）"));

    // 3. get_credential (allowlist enforced: seerfar allowed, others blocked)
    let cred_ok = dispatch_tool(
        &service,
        "get_credential",
        json!({"system": "seerfar"}),
        CALLER,
    )
    .await;
    assert_eq!(cred_ok["username"], json!("tester@example.com"));

    let cred_denied = dispatch_tool(
        &service,
        "get_credential",
        json!({"system": "dianxiaomi"}),
        CALLER,
    )
    .await;
    assert!(
        cred_denied.get("error").is_some(),
        "Non-seerfar credentials must never be exposed over MCP"
    );

    // 4 & 5. acquire_session_lock / release_session_lock mutual exclusion
    let lock1 = dispatch_tool(
        &service,
        "acquire_session_lock",
        json!({"system": "seerfar", "holder": "worker-a", "ttl_seconds": 300}),
        CALLER,
    )
    .await;
    assert_eq!(lock1["acquired"], json!(true));

    let lock_conflict = dispatch_tool(
        &service,
        "acquire_session_lock",
        json!({"system": "seerfar", "holder": "worker-b", "ttl_seconds": 300}),
        CALLER,
    )
    .await;
    assert!(
        lock_conflict["acquired"] == json!(false)
            || lock_conflict["error"]["code"] == json!("LOCK_HELD"),
        "expected lock contention to be rejected, got: {lock_conflict}"
    );

    let released = dispatch_tool(
        &service,
        "release_session_lock",
        json!({"system": "seerfar", "holder": "worker-a"}),
        CALLER,
    )
    .await;
    assert_eq!(released["ok"], json!(true));
    assert_eq!(released["released"], json!(true));

    // 6. save_recommendations
    let save_recs = dispatch_tool(
        &service,
        "save_recommendations",
        json!({
            "run_date": "2026-12-15",
            "skill_version": "2.1",
            "requested": 1,
            "items": [{
                "product_key": "ozon:1782345678",
                "sku": "1782345678",
                "ozon_url": "https://www.ozon.ru/product/1782345678/",
                "title_ru": "Тестовый светильник",
                "title_zh": "测试台灯",
                "category": "Освещение",
                "price_rub": 1290.0,
                "sales_30d": 950,
                "weight_g": 400.0,
                "scores": {
                    "demand": 4.2, "trend": 4.0, "comp": 3.8,
                    "proof": 4.1, "after": 4.5, "window": 4.0, "ship": 4.8
                },
                "total_score": 84.5,
                "tier": "main",
                "reasons": ["高增长轻小件"],
                "risks": ["关注包装抗压"]
            }]
        }),
        CALLER,
    )
    .await;
    assert_eq!(save_recs["ok"], json!(true));
    assert_eq!(save_recs["saved_count"], json!(1));

    // 7. save_snapshots
    let save_snaps = dispatch_tool(
        &service,
        "save_snapshots",
        json!({
            "run_date": "2026-12-15",
            "items": [{
                "product_key": "ozon:1782345678",
                "sku": "1782345678",
                "price_rub": 1290.0,
                "sales_30d": 980,
                "rating": 4.8,
                "reviews": 120,
                "source": "seerfar"
            }]
        }),
        CALLER,
    )
    .await;
    assert_eq!(save_snaps["ok"], json!(true));
    assert_eq!(save_snaps["saved_count"], json!(1));

    // 8. search_inventory
    let inv = dispatch_tool(
        &service,
        "search_inventory",
        json!({"query_zh": "台灯", "limit": 5}),
        CALLER,
    )
    .await;
    assert!(inv.get("error").is_none());

    // 9. get_product_history
    let hist = dispatch_tool(
        &service,
        "get_product_history",
        json!({"product_key": "ozon:1782345678", "days": 30}),
        CALLER,
    )
    .await;
    assert!(hist.get("error").is_none());
    assert!(!hist["snapshots"].as_array().unwrap().is_empty());

    // 10. get_feedback_summary
    let fb = dispatch_tool(&service, "get_feedback_summary", json!({}), CALLER).await;
    assert!(fb.get("error").is_none());

    // 11. report_run_status
    let status = dispatch_tool(
        &service,
        "report_run_status",
        json!({
            "run_type": "daily",
            "run_date": "2026-12-15",
            "status": "ok",
            "message": "Harness smoke run completed"
        }),
        CALLER,
    )
    .await;
    assert_eq!(status["ok"], json!(true));

    // 12, 13, 14. claim_research_task -> heartbeat_research_task -> submit_research_report
    service
        .enqueue_research_task("ozon:1782345678", 10, Some("重点核对利润".to_string()))
        .await
        .unwrap();

    let claimed = dispatch_tool(
        &service,
        "claim_research_task",
        json!({"worker_id": "research-worker-1", "lease_seconds": 900}),
        CALLER,
    )
    .await;
    let task_id = claimed["task_id"].as_str().expect("claimed task_id").to_string();
    let lease_token = claimed["lease_token"]
        .as_str()
        .expect("claimed lease_token")
        .to_string();

    let hb_ok = dispatch_tool(
        &service,
        "heartbeat_research_task",
        json!({
            "task_id": task_id,
            "lease_token": lease_token,
            "step": "analyzing_top100",
            "progress_pct": 50
        }),
        CALLER,
    )
    .await;
    assert!(hb_ok.get("error").is_none());

    let hb_bad_lease = dispatch_tool(
        &service,
        "heartbeat_research_task",
        json!({
            "task_id": task_id,
            "lease_token": "wrong-lease-token",
            "step": "hijack",
            "progress_pct": 99
        }),
        CALLER,
    )
    .await;
    assert_eq!(hb_bad_lease["error"]["code"], json!("LEASE_LOST"));

    let submitted = dispatch_tool(
        &service,
        "submit_research_report",
        json!({
            "task_id": task_id,
            "lease_token": lease_token,
            "report": {
                "verdict": "go",
                "verdict_label": "做",
                "one_liner": "利润空间充足，建议小批量试单",
                "pricing": {"target_price_rub": 1290.0, "purchase_ceiling_cny": 36.5}
            },
            "markdown": "# 深度调研报告\n\n结论：建议推进。"
        }),
        CALLER,
    )
    .await;
    assert!(
        submitted.get("error").is_none(),
        "submit_research_report failed: {submitted}"
    );

    // 15. fail_research_task (LOCK_BUSY path)
    service
        .enqueue_research_task("ozon:1782345678", 5, None)
        .await
        .unwrap();
    let claimed2 = dispatch_tool(
        &service,
        "claim_research_task",
        json!({"worker_id": "research-worker-2", "lease_seconds": 900}),
        CALLER,
    )
    .await;
    let task_id2 = claimed2["task_id"].as_str().expect("claimed2 task_id");
    let lease2 = claimed2["lease_token"]
        .as_str()
        .expect("claimed2 lease_token");

    let failed = dispatch_tool(
        &service,
        "fail_research_task",
        json!({
            "task_id": task_id2,
            "lease_token": lease2,
            "code": "LOCK_BUSY",
            "error": "Seerfar lock held by daily worker",
            "retryable": true
        }),
        CALLER,
    )
    .await;
    assert_eq!(failed["ok"], json!(true));

    // Unknown tool returns NOT_FOUND
    let unknown = dispatch_tool(&service, "non_existent_tool", json!({}), CALLER).await;
    assert_eq!(unknown["error"]["code"], json!("NOT_FOUND"));
}
