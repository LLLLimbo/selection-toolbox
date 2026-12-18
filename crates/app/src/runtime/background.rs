use super::restore::Staged;
use crate::runtime::platform::{
    load_or_create_device_id, local_hostname, resolve_bridge_binary_path,
    resolve_bundled_skills_dir, send_desktop_notification,
};
use chrono::{Datelike, Duration, Utc};
use gpui_kit::Global;
use ozon_sel_core::credentials::{get_or_create_mcp_token, GoogleDriveCredential, SecretStore};
use ozon_sel_core::dianxiaomi::{DianxiaomiClient, DxmSyncReport};
use ozon_sel_core::drive::{DriveSnapshotEntry, GoogleDriveClient};
use ozon_sel_core::images::ImageCache;
use ozon_sel_core::models::DeviceLockInfo;
use ozon_sel_core::service::{AppEvent, AppService};
use ozon_sel_core::workspace::Owner;
use ozon_sel_mcp::{
    dispatcher::McpAccess,
    ipc::{default_ipc_endpoint, run_ipc_server},
};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

pub struct AppRuntime {
    pub service: AppService,
    pub image_cache: Option<ImageCache>,
    pub drive: GoogleDriveClient,
    pub device_id: String,
    pub hostname: String,
    pub data_dir: PathBuf,
    pub bundled_skills_dir: PathBuf,
    pub bridge_binary_path: PathBuf,
    pub owner: Owner,
    pub restore: mpsc::Sender<Staged>,
    pub drive_authorization: Mutex<()>,
}

#[derive(Clone)]
pub struct GlobalRuntime(pub Arc<AppRuntime>);
impl Global for GlobalRuntime {}

impl GlobalRuntime {
    pub fn active(cx: &gpui_kit::App) -> Option<Arc<AppRuntime>> {
        let rt = &cx.try_global::<Self>()?.0;
        rt.service.session().active().then(|| rt.clone())
    }
}

pub fn workspace(
    service: AppService,
    data_dir: PathBuf,
    owner: Owner,
    restore: mpsc::Sender<Staged>,
) -> Arc<AppRuntime> {
    Arc::new(AppRuntime {
        image_cache: service.images().cloned(),
        service,
        drive: GoogleDriveClient::new(),
        device_id: load_or_create_device_id(&data_dir),
        hostname: local_hostname(),
        data_dir,
        bundled_skills_dir: resolve_bundled_skills_dir(),
        bridge_binary_path: resolve_bridge_binary_path(),
        owner,
        restore,
        drive_authorization: Mutex::new(()),
    })
}

/// The transport stays available while locked, with no business service.
pub async fn serve_mcp(store: Arc<dyn SecretStore>, access: McpAccess) {
    let Ok(Ok(token)) =
        tokio::task::spawn_blocking(move || get_or_create_mcp_token(store.as_ref())).await
    else {
        tracing::error!("无法初始化本机 MCP 凭据");
        return;
    };
    if run_ipc_server(default_ipc_endpoint(), access, token)
        .await
        .is_err()
    {
        tracing::error!("本机 MCP 通道已停止");
    }
}

pub async fn check_drive_lock(st: &AppRuntime, takeover: bool) {
    let checked = async {
        let Some(cred) = ensure_fresh_drive_cred(&st.service, &st.drive).await? else {
            return Ok::<_, anyhow::Error>(None);
        };
        if !takeover {
            if let Some(lock) = st
                .drive
                .check_device_lock(&cred.access_token, &st.device_id)
                .await?
            {
                if lock.is_other_device {
                    return Ok(Some(lock));
                }
            }
        }
        st.service.session().check()?;
        st.drive
            .write_device_lock(&cred.access_token, &st.device_id, &st.hostname)
            .await?;
        Ok(None)
    };
    let lock = match tokio::time::timeout(std::time::Duration::from_secs(15), checked).await {
        Ok(Ok(lock)) => lock,
        _ => Some(DeviceLockInfo {
            device_id: String::new(),
            hostname: "暂时无法核实云盘设备状态".into(),
            heartbeat_at: Utc::now().to_rfc3339(),
            is_other_device: true,
        }),
    };
    st.service.set_read_only_lock(lock);
}

fn spawn(service: &AppService, task: impl std::future::Future<Output = ()> + Send + 'static) {
    let session = service.session().clone();
    tokio::spawn(async move {
        let _ = session.run(task).await;
    });
}

async fn notify(service: &AppService, title: &str, message: &str) {
    let (title, message) = (title.to_owned(), message.to_owned());
    let _ = service
        .session()
        .blocking(move || {
            send_desktop_notification(&title, &message);
            Ok(())
        })
        .await;
}

pub fn spawn_background_services(state: Arc<AppRuntime>) {
    // Notifications and Google Drive report archive upload
    {
        let mut rx = state.service.subscribe();
        let st = state.clone();
        spawn(&state.service, async move {
            loop {
                let ev = match rx.recv().await {
                    Ok(event) => event,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                };
                match &ev {
                    AppEvent::CredentialAccessed { system, caller } => {
                        notify(
                            &st.service,
                            "Ozon 选品 · 凭证访问提醒",
                            &format!("Agent ({caller}) 读取了 {system} 登录凭证，已写入审计日志。"),
                        )
                        .await;
                    }
                    AppEvent::RunStatusReported {
                        run_type,
                        status,
                        message,
                        ..
                    } if status == "partial" || status == "failed" => {
                        let msg = message.as_deref().unwrap_or("请查看运行状态面板");
                        notify(
                            &st.service,
                            &format!("Ozon 选品 · {run_type} 任务异常 ({status})"),
                            msg,
                        )
                        .await;
                    }
                    AppEvent::ResearchReportSubmitted {
                        product_key,
                        version,
                        ..
                    } => {
                        let st_up = st.clone();
                        let pk = product_key.clone();
                        let ver = *version;
                        spawn(&st.service, async move {
                            let _ = upload_report_to_drive_if_configured(&st_up, &pk, ver).await;
                        });
                    }
                    _ => {}
                }
            }
        });
    }

    // Expired research lease & session lock reaper (every 30s)
    {
        let svc = state.service.clone();
        spawn(&state.service, async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                interval.tick().await;
                if is_read_only(&svc) {
                    continue;
                }
                if let Err(e) = svc.reap_expired_leases().await {
                    tracing::warn!("Lease reaper error: {}", e);
                }
            }
        });
    }

    // Google Drive multi-device lock check + 5-min heartbeat + 6-hour snapshot backup
    {
        let st = state.clone();
        spawn(&state.service, async move {
            let mut hb_interval = tokio::time::interval(std::time::Duration::from_secs(300));
            let mut ticks: u64 = 0;
            loop {
                hb_interval.tick().await;
                ticks += 1;
                if ticks > 1 {
                    check_drive_lock(&st, false).await;
                }
                if is_read_only(&st.service) {
                    continue;
                }
                if ticks.is_multiple_of(72) {
                    let kind = if Utc::now().weekday() == chrono::Weekday::Sun {
                        "weekly"
                    } else {
                        "daily"
                    };
                    match run_drive_snapshot_backup(&st, kind).await {
                        Ok(_) => {}
                        Err(e) => {
                            tracing::error!("Scheduled Drive backup failed: {}", e);
                            let _ = st.service.record_drive_backup_result(false).await;
                            if let Ok(h) = st.service.get_system_health().await {
                                if h.drive_consecutive_failures >= 3 {
                                    notify(
                                        &st.service,
                                        "Ozon 选品 · 云端备份连续失败",
                                        &format!(
                                            "Google Drive 备份已连续失败 {} 次，请检查授权。",
                                            h.drive_consecutive_failures
                                        ),
                                    )
                                    .await;
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // Periodic Dianxiaomi token auto-refresh & incremental sync (every 6h)
    {
        let st = state.clone();
        spawn(&state.service, async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600 * 6));
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            loop {
                interval.tick().await;
                if is_read_only(&st.service) {
                    continue;
                }
                if let Ok(Some(cred)) = st.service.load_dianxiaomi_credential().await {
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

pub fn is_read_only(service: &AppService) -> bool {
    service
        .get_read_only_lock()
        .map(|l| l.is_other_device)
        .unwrap_or(false)
}

pub async fn ensure_fresh_drive_cred(
    service: &AppService,
    drive: &GoogleDriveClient,
) -> anyhow::Result<Option<GoogleDriveCredential>> {
    let Some(cred) = service.load_google_drive_credential().await? else {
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
        if !is_read_only(service) {
            service
                .save_google_drive_credential(refreshed.clone())
                .await?;
        }
        return Ok(Some(refreshed));
    }
    Ok(Some(cred))
}

pub async fn run_drive_snapshot_backup(state: &AppRuntime, kind: &str) -> anyhow::Result<String> {
    state.service.ensure_writable()?;
    let Some(cred) = ensure_fresh_drive_cred(&state.service, &state.drive).await? else {
        anyhow::bail!("Google Drive 未授权");
    };
    let snap_dir = tempfile::tempdir_in(&state.data_dir)?;
    let snap_file = snap_dir.path().join(format!(
        "backup_{}.db.zst",
        Utc::now().format("%Y%m%d%H%M%S")
    ));
    state
        .service
        .db()
        .create_compressed_snapshot(&snap_file)
        .await?;
    state.service.ensure_writable()?;
    let file_id = state
        .drive
        .upload_snapshot(&cred.access_token, &snap_file, kind)
        .await?;
    state.service.ensure_writable()?;
    state.service.record_drive_backup_result(true).await?;
    Ok(file_id)
}

pub async fn list_drive_snapshots(state: &AppRuntime) -> anyhow::Result<Vec<DriveSnapshotEntry>> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Google Drive 未授权"))?;
    Ok(state.drive.list_snapshots(&cred.access_token).await?)
}

pub use super::restore::{restore_drive_snapshot, takeover_device_lock};

pub async fn trigger_dxm_sync(state: &AppRuntime) -> anyhow::Result<DxmSyncReport> {
    state.service.ensure_writable()?;
    let cred = state
        .service
        .load_dianxiaomi_credential()
        .await?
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
        .load_dianxiaomi_credential()
        .await?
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
    state.service.ensure_writable()?;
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
