use crate::state::AppState;
use chrono::{Datelike, Duration, Utc};
use ozon_sel_core::credentials::get_or_create_mcp_token;
use ozon_sel_core::dianxiaomi::DianxiaomiClient;
use ozon_sel_core::drive::GoogleDriveClient;
use ozon_sel_core::service::{AppEvent, AppService};
use ozon_sel_mcp::ipc::{default_ipc_endpoint, run_ipc_server};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

pub fn spawn_background_services(app: AppHandle, state: Arc<AppState>) {
    // 1. Start local authenticated MCP IPC server (Unix socket 0600 / Windows Named Pipe)
    {
        let svc = state.service.clone();
        tauri::async_runtime::spawn(async move {
            let token = match get_or_create_mcp_token(svc.secrets().as_ref()) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("Failed to initialize MCP IPC token: {}", e);
                    return;
                }
            };
            let endpoint = default_ipc_endpoint();
            if let Err(e) = run_ipc_server(endpoint, svc, token).await {
                tracing::error!("MCP IPC server stopped with error: {}", e);
            }
        });
    }

    // 2. Forward AppEvent broadcasts to Tauri frontend + trigger tray notifications & Drive report uploads
    {
        let mut rx = state.service.subscribe();
        let app_ev = app.clone();
        let state_ev = state.clone();
        tauri::async_runtime::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                let _ = app_ev.emit("ozon-event", &ev);
                match &ev {
                    AppEvent::CredentialAccessed { system, caller } => {
                        let _ = app_ev
                            .notification()
                            .builder()
                            .title("Ozon 选品 · 凭证访问提醒")
                            .body(format!("Agent ({caller}) 读取了 {system} 登录凭证，已写入审计日志。"))
                            .show();
                    }
                    AppEvent::RunStatusReported {
                        run_type,
                        status,
                        message,
                        ..
                    } if status == "partial" || status == "failed" => {
                        let msg = message.as_deref().unwrap_or("请查看运行状态面板");
                        let _ = app_ev
                            .notification()
                            .builder()
                            .title(format!("Ozon 选品 · {run_type} 任务异常 ({status})"))
                            .body(msg)
                            .show();
                    }
                    AppEvent::ResearchReportSubmitted {
                        product_key,
                        version,
                        ..
                    } => {
                        // Upload submitted report markdown + JSON archive to Google Drive if configured
                        let st = state_ev.clone();
                        let pk = product_key.clone();
                        let ver = *version;
                        tauri::async_runtime::spawn(async move {
                            let _ = upload_report_to_drive_if_configured(&st, &pk, ver).await;
                        });
                    }
                    _ => {}
                }
            }
        });
    }

    // 3. Expired research lease & session lock reaper (every 30s)
    {
        let svc = state.service.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                interval.tick().await;
                if let Err(e) = svc.reap_expired_leases().await {
                    tracing::warn!("Lease reaper error: {}", e);
                }
            }
        });
    }

    // 4. Startup Google Drive multi-device lock check + 5-min heartbeat + 6-hour snapshot backup
    {
        let st = state.clone();
        let app_drive = app.clone();
        tauri::async_runtime::spawn(async move {
            // Initial device lock check on startup
            if let Ok(Some(cred)) = ensure_fresh_drive_cred(&st.service, &st.drive).await {
                match st
                    .drive
                    .check_device_lock(&cred.access_token, &st.device_id)
                    .await
                {
                    Ok(Some(lock)) if lock.is_other_device => {
                        tracing::warn!("Active Drive lock held by another device: {}", lock.hostname);
                        st.service.set_read_only_lock(Some(lock));
                    }
                    _ => {
                        let _ = st
                            .drive
                            .write_device_lock(&cred.access_token, &st.device_id, &st.hostname)
                            .await;
                    }
                }
            }

            let mut hb_interval = tokio::time::interval(std::time::Duration::from_secs(300));
            let mut ticks: u64 = 0;
            loop {
                hb_interval.tick().await;
                ticks += 1;

                // Only heartbeat & backup if NOT in read-only mode
                if st
                    .service
                    .get_read_only_lock()
                    .map(|l| l.is_other_device)
                    .unwrap_or(false)
                {
                    continue;
                }

                if let Ok(Some(cred)) = ensure_fresh_drive_cred(&st.service, &st.drive).await {
                    let _ = st
                        .drive
                        .write_device_lock(&cred.access_token, &st.device_id, &st.hostname)
                        .await;

                    // Every 6 hours (72 * 5min) run compressed SQLite snapshot backup
                    if ticks.is_multiple_of(72) {
                        let kind = if Utc::now().weekday() == chrono::Weekday::Sun {
                            "weekly"
                        } else {
                            "daily"
                        };
                        match run_drive_snapshot_backup(&st, kind).await {
                            Ok(_) => {
                                let _ = st.service.record_drive_backup_result(true).await;
                            }
                            Err(e) => {
                                tracing::error!("Scheduled Drive backup failed: {}", e);
                                let _ = st.service.record_drive_backup_result(false).await;
                                if let Ok(h) = st.service.get_system_health().await {
                                    if h.drive_consecutive_failures >= 3 {
                                        let _ = app_drive
                                            .notification()
                                            .builder()
                                            .title("Ozon 选品 · 云端备份连续失败")
                                            .body(format!(
                                                "Google Drive 备份已连续失败 {} 次，请检查授权。",
                                                h.drive_consecutive_failures
                                            ))
                                            .show();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // 5. Periodic Dianxiaomi token refresh check (3 days before expiry) & daily incremental sync
    {
        let st = state.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600 * 6));
            // Wait 20s after boot before initial check
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            loop {
                interval.tick().await;
                if st
                    .service
                    .get_read_only_lock()
                    .map(|l| l.is_other_device)
                    .unwrap_or(false)
                {
                    continue;
                }
                if let Ok(Some(cred)) = st.service.load_dianxiaomi_credential() {
                    let client = DianxiaomiClient::new(cred.clone());
                    // Auto-refresh accessToken if within 3 days of expiry
                    let needs_refresh = cred
                        .access_token_expires_at
                        .as_deref()
                        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                        .map(|dt| (dt.with_timezone(&Utc) - Utc::now()) <= Duration::days(3))
                        .unwrap_or(false);
                    if needs_refresh && !cred.refresh_token.is_empty() {
                        if let Ok(updated) = client.refresh_access_token().await {
                            let _ = st.service.save_dianxiaomi_credential(updated).await;
                        }
                    }
                    // Run incremental sync (bounded per run) then trigger Drive backup
                    match client.sync_into_db(st.service.db(), 5).await {
                        Ok(rep) => {
                            tracing::info!(
                                "Dianxiaomi sync completed: shops={}, products={}, ozon={}, sales={}",
                                rep.shops_synced,
                                rep.products_synced,
                                rep.ozon_listings_synced,
                                rep.sales_rows_synced
                            );
                            let _ = run_drive_snapshot_backup(&st, "daily").await;
                        }
                        Err(e) => {
                            tracing::warn!("Dianxiaomi periodic sync error: {}", e);
                        }
                    }
                }
            }
        });
    }

    let _ = app.path();
}

pub async fn ensure_fresh_drive_cred(
    service: &AppService,
    drive: &GoogleDriveClient,
) -> anyhow::Result<Option<ozon_sel_core::credentials::GoogleDriveCredential>> {
    let Some(cred) = service.load_google_drive_credential()? else {
        return Ok(None);
    };
    let expiring = cred
        .expires_at
        .as_deref()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| (dt.with_timezone(&Utc) - Utc::now()) <= Duration::minutes(5))
        .unwrap_or(true);

    if expiring && !cred.refresh_token.is_empty() {
        let refreshed = drive.refresh_access_token(&cred).await?;
        service.save_google_drive_credential(refreshed.clone()).await?;
        return Ok(Some(refreshed));
    }
    Ok(Some(cred))
}

pub async fn run_drive_snapshot_backup(state: &AppState, kind: &str) -> anyhow::Result<String> {
    let Some(cred) = ensure_fresh_drive_cred(&state.service, &state.drive).await? else {
        anyhow::bail!("Google Drive 未授权");
    };
    let snap_dir = state.data_dir.join("snapshots");
    let snap_file = snap_dir.join(format!("backup_{}.db.zst", Utc::now().format("%Y%m%d%H%M%S")));
    state
        .service
        .db()
        .create_compressed_snapshot(&snap_file)
        .await?;
    let file_id = state
        .drive
        .upload_snapshot(&cred.access_token, &snap_file, kind)
        .await?;
    let _ = std::fs::remove_file(&snap_file);
    state.service.record_drive_backup_result(true).await?;
    Ok(file_id)
}

async fn upload_report_to_drive_if_configured(
    state: &AppState,
    product_key: &str,
    version: i64,
) -> anyhow::Result<()> {
    let Some(cred) = ensure_fresh_drive_cred(&state.service, &state.drive).await? else {
        return Ok(());
    };
    let reports = state.service.list_reports_for_product(product_key).await?;
    if let Some(rep) = reports
        .into_iter()
        .find(|r| !r.is_orphan_draft && r.version == version)
    {
        let json_str = serde_json::to_string_pretty(&rep.report)?;
        state
            .drive
            .upload_report_archive(
                &cred.access_token,
                product_key,
                version,
                &rep.markdown,
                &json_str,
            )
            .await?;
    }
    Ok(())
}

pub fn resolve_data_dir() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("com", "OzonSelection", "Toolbox") {
        return dirs.data_local_dir().to_path_buf();
    }
    PathBuf::from("ozon_selection_data")
}
