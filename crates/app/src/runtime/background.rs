use crate::runtime::oauth::PendingOAuth;
use crate::runtime::platform::{
    load_or_create_device_id, local_hostname, resolve_bridge_binary_path,
    resolve_bundled_skills_dir, resolve_data_dir, send_desktop_notification,
};
use crate::runtime::tokio_bridge::TokioBridge;
use chrono::{Datelike, Duration, Utc};
use gpui_kit::Global;
use ozon_sel_core::credentials::{get_or_create_mcp_token, GoogleDriveCredential, OsKeyringStore};
use ozon_sel_core::db::Database;
use ozon_sel_core::dianxiaomi::{DianxiaomiClient, DxmSyncReport};
use ozon_sel_core::drive::{DriveSnapshotEntry, GoogleDriveClient};
use ozon_sel_core::images::ImageCache;
use ozon_sel_core::service::{AppEvent, AppService};
use ozon_sel_mcp::ipc::{default_ipc_endpoint, run_ipc_server};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

pub struct AppRuntime {
    pub service: AppService,
    pub image_cache: Option<ImageCache>,
    pub drive: GoogleDriveClient,
    pub device_id: String,
    pub hostname: String,
    pub data_dir: PathBuf,
    pub bundled_skills_dir: PathBuf,
    pub bridge_binary_path: PathBuf,
    pub mcp_status: RwLock<String>,
    #[allow(dead_code)]
    pub pending_oauth: Mutex<Option<PendingOAuth>>,
}

#[derive(Clone)]
pub struct GlobalRuntime(pub Arc<AppRuntime>);
impl Global for GlobalRuntime {}

pub fn init_runtime(tokio: &TokioBridge) -> anyhow::Result<Arc<AppRuntime>> {
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("ozon_selection.db");
    let images_dir = data_dir.join("images");

    let db = tokio.block_on(Database::open(&db_path))?;
    let image_cache = ImageCache::new(&images_dir).ok();
    let secrets = Arc::new(OsKeyringStore::new());
    let service = AppService::new(db, secrets, image_cache.clone());

    let runtime = Arc::new(AppRuntime {
        service,
        image_cache,
        drive: GoogleDriveClient::new(),
        device_id: load_or_create_device_id(&data_dir),
        hostname: local_hostname(),
        data_dir,
        bundled_skills_dir: resolve_bundled_skills_dir(),
        bridge_binary_path: resolve_bridge_binary_path(),
        mcp_status: RwLock::new("正在启动 MCP IPC 服务...".to_string()),
        pending_oauth: Mutex::new(None),
    });

    spawn_background_services(tokio, runtime.clone());
    Ok(runtime)
}

fn spawn_background_services(tokio: &TokioBridge, state: Arc<AppRuntime>) {
    let handle = tokio.handle();

    // 1. Authenticated local MCP IPC server (Named Pipe / Unix Socket)
    {
        let st = state.clone();
        handle.spawn(async move {
            let token = match get_or_create_mcp_token(st.service.secrets().as_ref()) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("Failed to initialize MCP IPC token: {}", e);
                    if let Ok(mut g) = st.mcp_status.write() {
                        *g = format!("MCP Token 初始化失败: {e}");
                    }
                    return;
                }
            };
            let endpoint = default_ipc_endpoint();
            if let Ok(mut g) = st.mcp_status.write() {
                *g = format!("MCP IPC 监听中 ({endpoint})");
            }
            if let Err(e) = run_ipc_server(endpoint, st.service.clone(), token).await {
                tracing::error!("MCP IPC server stopped with error: {}", e);
                if let Ok(mut g) = st.mcp_status.write() {
                    *g = format!("MCP IPC 未独占: {e}");
                }
            }
        });
    }

    // 2. AppEvent watcher: native desktop notifications + Google Drive report archive upload
    {
        let mut rx = state.service.subscribe();
        let st = state.clone();
        handle.spawn(async move {
            while let Ok(ev) = rx.recv().await {
                match &ev {
                    AppEvent::CredentialAccessed { system, caller } => {
                        send_desktop_notification(
                            "Ozon 选品 · 凭证访问提醒",
                            &format!(
                                "Agent ({caller}) 读取了 {system} 登录凭证，已写入审计日志。"
                            ),
                        );
                    }
                    AppEvent::RunStatusReported {
                        run_type,
                        status,
                        message,
                        ..
                    } if status == "partial" || status == "failed" => {
                        let msg = message.as_deref().unwrap_or("请查看运行状态面板");
                        send_desktop_notification(
                            &format!("Ozon 选品 · {run_type} 任务异常 ({status})"),
                            msg,
                        );
                    }
                    AppEvent::ResearchReportSubmitted {
                        product_key,
                        version,
                        ..
                    } => {
                        let st_up = st.clone();
                        let pk = product_key.clone();
                        let ver = *version;
                        tokio::spawn(async move {
                            let _ = upload_report_to_drive_if_configured(&st_up, &pk, ver).await;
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
        handle.spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                interval.tick().await;
                if let Err(e) = svc.reap_expired_leases().await {
                    tracing::warn!("Lease reaper error: {}", e);
                }
            }
        });
    }

    // 4. Google Drive multi-device lock check + 5-min heartbeat + 6-hour snapshot backup
    {
        let st = state.clone();
        handle.spawn(async move {
            if let Ok(Some(cred)) = ensure_fresh_drive_cred(&st.service, &st.drive).await {
                match st
                    .drive
                    .check_device_lock(&cred.access_token, &st.device_id)
                    .await
                {
                    Ok(Some(lock)) if lock.is_other_device => {
                        tracing::warn!(
                            "Active Drive lock held by another device: {}",
                            lock.hostname
                        );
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
                if is_read_only(&st.service) {
                    continue;
                }
                if let Ok(Some(cred)) = ensure_fresh_drive_cred(&st.service, &st.drive).await {
                    let _ = st
                        .drive
                        .write_device_lock(&cred.access_token, &st.device_id, &st.hostname)
                        .await;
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
                                        send_desktop_notification(
                                            "Ozon 选品 · 云端备份连续失败",
                                            &format!(
                                                "Google Drive 备份已连续失败 {} 次，请检查授权。",
                                                h.drive_consecutive_failures
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // 5. Periodic Dianxiaomi token auto-refresh & incremental sync (every 6h)
    {
        let st = state.clone();
        handle.spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600 * 6));
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            loop {
                interval.tick().await;
                if is_read_only(&st.service) {
                    continue;
                }
                if let Ok(Some(cred)) = st.service.load_dianxiaomi_credential() {
                    let client = DianxiaomiClient::new(cred.clone());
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
                        Err(e) => tracing::warn!("Dianxiaomi periodic sync error: {}", e),
                    }
                }
            }
        });
    }
}

fn is_read_only(service: &AppService) -> bool {
    service
        .get_read_only_lock()
        .map(|l| l.is_other_device)
        .unwrap_or(false)
}

pub async fn ensure_fresh_drive_cred(
    service: &AppService,
    drive: &GoogleDriveClient,
) -> anyhow::Result<Option<GoogleDriveCredential>> {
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

pub async fn run_drive_snapshot_backup(state: &AppRuntime, kind: &str) -> anyhow::Result<String> {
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

pub async fn list_drive_snapshots(state: &AppRuntime) -> anyhow::Result<Vec<DriveSnapshotEntry>> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    Ok(state.drive.list_snapshots(&cred.access_token).await?)
}

pub async fn restore_drive_snapshot(state: &AppRuntime, file_id: &str) -> anyhow::Result<String> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    let tmp_zst = state.data_dir.join("restore_download.db.zst");
    state
        .drive
        .download_file(&cred.access_token, file_id, &tmp_zst)
        .await?;
    let db_path = state
        .service
        .db()
        .path()
        .ok_or_else(|| anyhow::anyhow!("当前数据库为内存模式，无法覆盖恢复"))?;
    Database::restore_compressed_snapshot(&tmp_zst, db_path)?;
    let _ = std::fs::remove_file(&tmp_zst);
    Ok("快照已恢复，请重启客户端以加载最新数据。".to_string())
}

pub async fn takeover_device_lock(state: &AppRuntime) -> anyhow::Result<()> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    let snaps = state.drive.list_snapshots(&cred.access_token).await?;
    if let Some(latest) = snaps.first() {
        let tmp_zst = state.data_dir.join("takeover_latest.db.zst");
        if state
            .drive
            .download_file(&cred.access_token, &latest.file_id, &tmp_zst)
            .await
            .is_ok()
        {
            if let Some(db_path) = state.service.db().path() {
                let _ = Database::restore_compressed_snapshot(&tmp_zst, db_path);
            }
            let _ = std::fs::remove_file(&tmp_zst);
        }
    }
    state
        .drive
        .write_device_lock(&cred.access_token, &state.device_id, &state.hostname)
        .await?;
    state.service.set_read_only_lock(None);
    Ok(())
}

pub async fn trigger_dxm_sync(state: &AppRuntime) -> anyhow::Result<DxmSyncReport> {
    let cred = state
        .service
        .load_dianxiaomi_credential()?
        .ok_or_else(|| anyhow::anyhow!("请先配置店小秘开放平台凭证"))?;
    let client = DianxiaomiClient::new(cred);
    let report = client.sync_into_db(state.service.db(), 5).await?;
    let latest = client.current_credential().await;
    let _ = state.service.save_dianxiaomi_credential(latest).await;
    Ok(report)
}

pub async fn test_dxm_connection(state: &AppRuntime) -> anyhow::Result<usize> {
    let cred = state
        .service
        .load_dianxiaomi_credential()?
        .ok_or_else(|| anyhow::anyhow!("请先保存店小秘开放平台凭证"))?;
    let client = DianxiaomiClient::new(cred);
    let count = client.test_connection().await?;
    let latest = client.current_credential().await;
    let _ = state.service.save_dianxiaomi_credential(latest).await;
    Ok(count)
}

async fn upload_report_to_drive_if_configured(
    state: &AppRuntime,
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
