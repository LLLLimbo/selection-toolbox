use ozon_sel_core::credentials::MemorySecretStore;
use ozon_sel_core::db::Database;
use ozon_sel_core::error::CoreError;
use ozon_sel_core::integrations::{bound_entry, Assistant, AutomationScheduleConfig, Connectors};
use ozon_sel_core::service::AppService;
use ozon_sel_mcp::dispatcher::dispatch_tool;
use ozon_sel_mcp::ipc::{call_ipc_tool_for, run_ipc_server};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{sleep, timeout, Duration};

async fn service() -> AppService {
    AppService::new(
        Database::open_in_memory().await.unwrap(),
        Arc::new(MemorySecretStore::new()),
        None,
        ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
    )
}

async fn switch(service: &AppService, assistant: Assistant) {
    service
        .configure_assistant(assistant, Default::default(), || Ok(()))
        .await
        .unwrap();
}

#[tokio::test]
async fn drive_recovery_gates_mcp_writes_without_implying_a_remote_device() {
    use ozon_sel_core::{drive::DriveIssue, service::DriveStatus};
    let service = service().await;
    let caller = Assistant::Antigravity.stdio_caller();
    for issue in [DriveIssue::GrantExpired, DriveIssue::Timeout, DriveIssue::Keyring] {
        service.set_drive_status(DriveStatus::default().failed(issue));
        assert!(service.get_read_only_lock().is_none());
        let health = service.get_system_health().await.unwrap();
        assert!(health.warnings.contains(&issue.to_string()));
        assert_eq!(dispatch_tool(&service, "ping", json!({}), caller).await["ok"], true);
        for (tool, args) in [
            ("acquire_session_lock", json!({"holder":"probe"})),
            ("save_snapshots", json!({"run_date":"2026-12-14", "items":[]})),
            ("claim_research_task", json!({"worker_id":"probe"})),
            ("report_run_status", json!({"run_type":"daily", "run_date":"2026-12-14", "status":"ok"})),
        ] {
            let response = dispatch_tool(&service, tool, args, caller).await;
            assert_eq!(response["error"]["code"], "READ_ONLY", "{tool}");
        }
    }
    service.set_drive_status(DriveStatus::checked(None, chrono::Utc::now(), None));
    let lock = dispatch_tool(&service, "acquire_session_lock", json!({"holder":"probe"}), caller).await;
    assert_eq!(lock["acquired"], true);
}

#[tokio::test]
async fn only_selected_assistant_can_use_tools_and_switches_are_durable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("routing.db");
    let open = || async {
        AppService::new(
            Database::open(&path).await.unwrap(),
            Arc::new(MemorySecretStore::new()),
            None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
        )
    };
    let service = open().await;
    let cn = Assistant::WorkBuddyCn;
    let intl = Assistant::WorkBuddyIntl;
    assert_eq!(
        service.assistant_preferences().await.unwrap().active,
        Assistant::Antigravity
    );
    let cfg = AutomationScheduleConfig {
        daily_hour: 9,
        daily_minute: 12,
        ..Default::default()
    };
    service.configure_assistant(cn, cfg, || Ok(())).await.unwrap();
    let bad = service
        .configure_assistant(intl, Default::default(), || {
            Err(CoreError::Conflict("test".into()))
        })
        .await;
    assert!(bad.is_err());
    let service = open().await;
    let prefs = service.assistant_preferences().await.unwrap();
    assert_eq!(prefs.active, cn);
    assert_eq!(prefs.schedule_for(cn).daily_hour, 9);
    assert_eq!(prefs.schedule_for(cn).research_interval_minutes, 60);
    for caller in ["antigravity-http", "antigravity-stdio", intl.stdio_caller()] {
        for tool in [
            "ping",
            "get_credential",
            "acquire_session_lock",
            "get_run_context",
            "claim_research_task",
            "save_recommendations",
            "report_run_status",
        ] {
            let result = dispatch_tool(&service, tool, json!({}), caller).await;
            assert_eq!(result["error"]["code"], "ASSISTANT_INACTIVE");
        }
    }
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), "unknown").await["error"]["code"],
        "UNAUTHORIZED"
    );
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), cn.stdio_caller()).await["ok"],
        true
    );
    assert!(service.last_assistant_contact(cn).await.unwrap().is_some());
    assert!(service.last_assistant_contact(intl).await.unwrap().is_none());

    service
        .acquire_session_lock("seerfar", "one", 600, cn.stdio_caller())
        .await
        .unwrap();
    let switch_failed = service
        .configure_assistant(intl, Default::default(), || {
            panic!("must not write during an active job")
        })
        .await;
    assert!(matches!(switch_failed, Err(CoreError::Conflict(_))));
    service
        .release_session_lock("seerfar", "one", cn.stdio_caller())
        .await
        .unwrap();
    switch(&service, intl).await;
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), cn.stdio_caller()).await["error"]["code"],
        "ASSISTANT_INACTIVE"
    );
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), intl.stdio_caller()).await["ok"],
        true
    );
    assert_eq!(
        service
            .assistant_preferences()
            .await
            .unwrap()
            .schedule_for(cn)
            .daily_minute,
        12
    );
    switch(&service, Assistant::Antigravity).await;
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), "antigravity-http").await["ok"],
        true
    );
    sqlx_corrupt_preferences(&service).await;
    assert!(dispatch_tool(&service, "ping", json!({}), "antigravity-stdio").await["error"].is_object());
}

async fn sqlx_corrupt_preferences(service: &AppService) {
    use sqlx::Executor;
    service
        .db()
        .pool()
        .execute("UPDATE settings SET value_json = '{}' WHERE key='automation_assistants'")
        .await
        .unwrap();
}

#[tokio::test]
async fn workbuddy_batch_is_serial_limited_and_separate_from_legacy_health() {
    let service = service().await;
    let wb = Assistant::WorkBuddyIntl;
    switch(&service, wb).await;
    let caller = wb.stdio_caller();
    let mut settings = service.get_settings().await.unwrap();
    settings.max_running = 5;
    service.update_settings(settings).await.unwrap();
    for n in 1..=6 {
        let product = format!("ozon:{n}");
        sqlx::query(
            "INSERT INTO products (product_key, sku, title_ru, first_seen_at, updated_at)
                     VALUES (?, ?, 'test', datetime('now'), datetime('now'))",
        )
        .bind(&product)
        .bind(n.to_string())
        .execute(service.db().pool())
        .await
        .unwrap();
        service.enqueue_research_task(&product, n, None).await.unwrap();
    }

    let claim = || {
        dispatch_tool(
            &service,
            "claim_research_task",
            json!({"worker_id":"batch","lease_seconds":900}),
            caller,
        )
    };
    assert_eq!(claim().await["error"]["code"], "LOCK_HELD");
    for n in (2..=6).rev() {
        // Renewing a lock must not increase the batch budget.
        service
            .acquire_session_lock("seerfar", "batch", 600, caller)
            .await
            .unwrap();
        let task = claim().await;
        assert_eq!(task["sku"], n.to_string(), "{task}");
        assert_eq!(claim().await, Value::Null);
        let result = dispatch_tool(
            &service,
            "submit_research_report",
            json!({
                "task_id":task["task_id"], "lease_token":task["lease_token"],
                "report":{"verdict":"go","verdict_label":"做","one_liner":"Test only"},
                "markdown":"test"
            }),
            caller,
        )
        .await;
        assert_eq!(result["ok"], true, "{result}");
    }
    assert_eq!(claim().await, Value::Null);
    assert_eq!(service.list_latest_research_reports().await.unwrap().len(), 5);
    assert!(service
        .release_session_lock("seerfar", "batch", caller)
        .await
        .unwrap());
    service
        .acquire_session_lock("seerfar", "next", 600, caller)
        .await
        .unwrap();
    let next = service
        .claim_research_task("next", 900, caller)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.sku, "1");
    service
        .release_session_lock("seerfar", "next", caller)
        .await
        .unwrap();
    assert!(service
        .configure_assistant(Assistant::Antigravity, Default::default(), || Ok(()))
        .await
        .is_err());
    service
        .fail_research_task(
            &next.task_id,
            &next.lease_token,
            "LOGIN_BLOCKED",
            "test",
            true,
            caller,
        )
        .await
        .unwrap();

    let failed = service.get_system_health().await.unwrap();
    assert_eq!(failed.crons[1].last_status, "failed");
    assert_eq!(failed.crons[1].last_tool.as_deref(), Some("fail_research_task"));
    for (minutes, expected) in [(61, false), (126, true)] {
        let ts = (chrono::Utc::now() - chrono::Duration::minutes(minutes)).to_rfc3339();
        sqlx::query("UPDATE cron_heartbeats SET last_seen_at = ?")
            .bind(ts)
            .execute(service.db().pool())
            .await
            .unwrap();
        let health = service.get_system_health().await.unwrap();
        assert_eq!(health.crons[1].overdue, expected);
        assert_eq!(health.warnings.iter().any(|w| w.contains(wb.label())), expected);
    }
    switch(&service, Assistant::Antigravity).await;
    assert!(service.get_system_health().await.unwrap().crons[1]
        .last_seen_at
        .is_none());
}

#[tokio::test]
async fn generated_stdio_commands_route_through_the_real_sidecar() {
    let service = service().await;
    let dir = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\wb-test-{}", uuid::Uuid::new_v4().simple());
    #[cfg(unix)]
    let endpoint = dir.path().join("wb.sock").display().to_string();
    let token = uuid::Uuid::new_v4().to_string();
    let access = ozon_sel_mcp::dispatcher::McpAccess::default();
    let vault = Arc::new(MemorySecretStore::new());
    let owner = ozon_sel_core::workspace::Owner::from_subject("issuer","a").unwrap();
    let links = Arc::new(Connectors::load(&owner, vault.clone()).unwrap());
    access.activate(service.clone(), links.clone()).unwrap();
    let listener = tokio::spawn(run_ipc_server(endpoint.clone(), access, token.clone()));
    timeout(Duration::from_secs(5), async {
        loop {
            if call_ipc_tool_for(Assistant::Antigravity, &endpoint, &token, "ping", json!({}))
                .await
                .is_ok()
            {
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    for assistant in Assistant::ALL {
        switch(&service, assistant).await;
        links.enable(assistant).unwrap();
        let id = links.id(assistant);
        let entry = bound_entry(assistant, Path::new(env!("CARGO_BIN_EXE_ozon-sel-mcp")), id);
        let mut proc = tokio::process::Command::new(entry["command"].as_str().unwrap())
            .args(
                entry["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|arg| arg.as_str().unwrap()),
            )
            .current_dir(dir.path())
            .env("OZON_SEL_IPC_ENDPOINT", &endpoint)
            .env("OZON_SEL_IPC_TOKEN", id.credential(vault.as_ref()).unwrap().unwrap())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(proc.stdout.take().unwrap()).lines();
        let mut stdin = proc.stdin.take().unwrap();
        let send = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}
            }}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ping","arguments":{}}}),
        ];
        for request in send {
            stdin.write_all(format!("{request}\n").as_bytes()).await.unwrap();
            if request.get("id").is_none() {
                continue;
            }
            let line = timeout(Duration::from_secs(10), stdout.next_line())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let response: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(request["id"], response["id"]);
            assert!(response["result"].is_object(), "{response}");
            assert_ne!(response["result"]["isError"], true, "{response}");
        }
        let audit = service.list_audit_log(Some("ping"), 1).await.unwrap();
        assert_eq!(audit[0].caller, assistant.stdio_caller());
        drop(stdin);
        timeout(Duration::from_secs(5), proc.wait())
            .await
            .unwrap()
            .unwrap();
    }
    listener.abort();
}

#[tokio::test]
async fn switching_waits_for_inflight_tools_and_uses_the_selected_schedule() {
    let service = service().await;
    let previous = Assistant::Antigravity;
    let next = Assistant::WorkBuddyIntl;
    let access = service
        .authorize_assistant(previous.stdio_caller(), "ping")
        .await
        .unwrap();
    let settings = AutomationScheduleConfig {
        timezone: "America/New_York".into(),
        ..Default::default()
    };
    let mut switch = Box::pin(service.configure_assistant(next, settings, || Ok(())));
    assert!(timeout(Duration::from_millis(20), &mut switch).await.is_err());
    assert_eq!(service.assistant_preferences().await.unwrap().active, previous);
    drop(access);
    timeout(Duration::from_secs(5), switch).await.unwrap().unwrap();
    let context = dispatch_tool(
        &service,
        "get_run_context",
        json!({"purpose":"daily"}),
        next.stdio_caller(),
    )
    .await;
    assert_eq!(context["timezone"], "America/New_York");
    assert_eq!(
        dispatch_tool(&service, "ping", json!({}), previous.stdio_caller()).await["error"]["code"],
        "ASSISTANT_INACTIVE"
    );
}

#[tokio::test]
async fn concurrent_workbuddy_claims_lease_only_one_product() {
    let service = service().await;
    let wb = Assistant::WorkBuddyCn;
    switch(&service, wb).await;
    let caller = wb.stdio_caller();
    service
        .acquire_session_lock("seerfar", "one-worker", 600, caller)
        .await
        .unwrap();
    for sku in ["210", "211"] {
        let product = format!("ozon:{sku}");
        sqlx::query(
            "INSERT INTO products(product_key,sku,title_ru,first_seen_at,updated_at)
                       VALUES (?, ?, 'sample', datetime('now'), datetime('now'))",
        )
        .bind(&product)
        .bind(sku)
        .execute(service.db().pool())
        .await
        .unwrap();
        service.enqueue_research_task(&product, 1, None).await.unwrap();
    }
    let claim = |worker: &'static str| {
        dispatch_tool(
            &service,
            "claim_research_task",
            json!({"worker_id":worker,"lease_seconds":900}),
            caller,
        )
    };
    assert_eq!(claim("other-worker").await["error"]["code"], "LOCK_HELD");
    let (first, second) = tokio::join!(claim("one-worker"), claim("one-worker"));
    assert_eq!(
        [first, second]
            .iter()
            .filter(|res| res["task_id"].is_string())
            .count(),
        1
    );
    let (running, queued, claims): (i64, i64, i64) = sqlx::query_as(
        "SELECT SUM(status='running'), SUM(status='queued'),
                (SELECT research_claims FROM session_locks WHERE system='seerfar') FROM research_tasks",
    )
    .fetch_one(service.db().pool())
    .await
    .unwrap();
    assert_eq!((running, queued, claims), (1, 1, 1));
}
