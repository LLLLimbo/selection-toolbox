use crate::background::{ensure_fresh_drive_cred, run_drive_snapshot_backup};
use crate::bundled_skills::skills_source;
use crate::state::{AppState, PendingOAuth};
use ozon_sel_core::antigravity::{
    build_templates, default_mcp_config_path, default_skills_target_dir,
    export_skills_from_source, inspect_antigravity_setup_from_source,
    run_one_click_setup_from_source, write_mcp_config, AntigravitySetupStatus,
    AntigravityTemplates, AutomationScheduleConfig, AutomationsWriteResult, McpConfigWriteResult,
    OneClickSetupResult, SkillExportResult,
};
use ozon_sel_core::credentials::{DianxiaomiCredential, SeerfarCredential};
use ozon_sel_core::db::Database;
use ozon_sel_core::dianxiaomi::{DianxiaomiClient, DxmSyncReport};
use ozon_sel_core::drive::{DriveSnapshotEntry, GoogleDriveClient};
use ozon_sel_core::models::*;
use ozon_sel_core::service::AppEvent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BUILTIN_GOOGLE_CLIENT_ID: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_ID");
const BUILTIN_GOOGLE_CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_SECRET");

type CmdResult<T> = Result<T, String>;

fn map_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ============================================================
// Today Queue & Decisions (F1, F2, F3)
// ============================================================

#[tauri::command]
pub async fn get_today_queue(state: State<'_, Arc<AppState>>) -> CmdResult<TodayQueueResponse> {
    state.service.get_today_queue().await.map_err(map_err)
}

#[tauri::command]
pub async fn submit_decision(
    state: State<'_, Arc<AppState>>,
    input: DecisionInput,
) -> CmdResult<DecisionRecord> {
    state.service.submit_decision(input).await.map_err(map_err)
}

#[tauri::command]
pub async fn undo_last_decision(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Option<DecisionRecord>> {
    state.service.undo_last_decision().await.map_err(map_err)
}

// ============================================================
// v2.1 History Runs, Market Insight Archive, Passed Pool & HTML Export
// ============================================================

#[tauri::command]
pub async fn list_rec_runs(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> CmdResult<Vec<RecRunSummary>> {
    state
        .service
        .list_rec_runs(limit.unwrap_or(60))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_rec_run_detail(
    state: State<'_, Arc<AppState>>,
    run_date: String,
) -> CmdResult<RecRunDetailResponse> {
    state
        .service
        .get_rec_run_detail(&run_date)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_insight_history(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> CmdResult<Vec<InsightHistoryEntry>> {
    state
        .service
        .list_insight_history(limit.unwrap_or(30))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_passed_pool(
    state: State<'_, Arc<AppState>>,
    limit: Option<i64>,
) -> CmdResult<Vec<PassedPoolItem>> {
    state
        .service
        .list_passed_pool(limit.unwrap_or(200))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn restore_passed_item(
    state: State<'_, Arc<AppState>>,
    product_key: String,
) -> CmdResult<()> {
    state
        .service
        .restore_passed_item(&product_key)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_latest_research_reports(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Vec<ResearchReportView>> {
    state
        .service
        .list_latest_research_reports()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn export_run_html_report(
    state: State<'_, Arc<AppState>>,
    run_date: String,
) -> CmdResult<HtmlExportResult> {
    let output_dir = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| state.data_dir.join("exports"));
    state
        .service
        .export_run_html_report(&run_date, &output_dir)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn open_local_path(app: AppHandle, path: String) -> CmdResult<()> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("无法打开本地路径：{e}"))
}

// ============================================================
// Deep Research Queue & Reports (F4)
// ============================================================

#[tauri::command]
pub async fn list_research_tasks(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Vec<ResearchTaskView>> {
    state.service.list_research_tasks().await.map_err(map_err)
}

#[tauri::command]
pub async fn enqueue_research_task(
    state: State<'_, Arc<AppState>>,
    product_key: String,
    priority: Option<i64>,
    user_note: Option<String>,
) -> CmdResult<ResearchTaskView> {
    state
        .service
        .enqueue_research_task(&product_key, priority.unwrap_or(0), user_note)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn boost_research_task(
    state: State<'_, Arc<AppState>>,
    task_id: String,
) -> CmdResult<()> {
    state
        .service
        .boost_research_task(&task_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn cancel_research_task(
    state: State<'_, Arc<AppState>>,
    task_id: String,
) -> CmdResult<()> {
    state
        .service
        .cancel_research_task(&task_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn retry_research_task(
    state: State<'_, Arc<AppState>>,
    task_id: String,
) -> CmdResult<()> {
    state
        .service
        .retry_research_task(&task_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_reports_for_product(
    state: State<'_, Arc<AppState>>,
    product_key: String,
) -> CmdResult<Vec<ResearchReportView>> {
    state
        .service
        .list_reports_for_product(&product_key)
        .await
        .map_err(map_err)
}

// ============================================================
// Selection Pools & Feedback (F3, F5, F6)
// ============================================================

#[tauri::command]
pub async fn list_watch_pool(state: State<'_, Arc<AppState>>) -> CmdResult<Vec<WatchPoolItem>> {
    state.service.list_watch_pool().await.map_err(map_err)
}

#[tauri::command]
pub async fn list_candidate_pool(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Vec<CandidatePoolItem>> {
    state.service.list_candidate_pool().await.map_err(map_err)
}

#[tauri::command]
pub async fn update_candidate_stage(
    state: State<'_, Arc<AppState>>,
    product_key: String,
    stage: String,
    notes: Option<String>,
) -> CmdResult<()> {
    state
        .service
        .update_candidate_stage(&product_key, &stage, notes)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn link_developed_product(
    state: State<'_, Arc<AppState>>,
    product_key: String,
    dxm_sku_code: Option<String>,
    ozon_product_id: Option<String>,
) -> CmdResult<()> {
    state
        .service
        .link_developed_product(&product_key, dxm_sku_code, ozon_product_id)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_developed_pool_summary(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<DevelopedPoolSummary> {
    state
        .service
        .get_developed_pool_summary()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_feedback_summary(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<FeedbackSummary> {
    state.service.get_feedback_summary().await.map_err(map_err)
}

// ============================================================
// Settings, Health & Audit Log (F9)
// ============================================================

#[tauri::command]
pub async fn get_settings(state: State<'_, Arc<AppState>>) -> CmdResult<AppSettings> {
    state.service.get_settings().await.map_err(map_err)
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, Arc<AppState>>,
    settings: AppSettings,
) -> CmdResult<AppSettings> {
    state
        .service
        .update_settings(settings)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_system_health(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<SystemHealthStatus> {
    state.service.get_system_health().await.map_err(map_err)
}

#[tauri::command]
pub async fn list_audit_log(
    state: State<'_, Arc<AppState>>,
    tool_filter: Option<String>,
    limit: Option<i64>,
) -> CmdResult<Vec<AuditLogEntry>> {
    state
        .service
        .list_audit_log(tool_filter.as_deref(), limit.unwrap_or(100))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_platform_vibrancy_mode(state: State<'_, Arc<AppState>>) -> CmdResult<String> {
    Ok(state.vibrancy_mode.clone())
}

// ============================================================
// Credentials & Dianxiaomi Open API (F7)
// ============================================================

#[tauri::command]
pub async fn list_credential_statuses(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Vec<CredentialStatusItem>> {
    state
        .service
        .list_credential_statuses()
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn save_seerfar_credential(
    state: State<'_, Arc<AppState>>,
    username: String,
    password: String,
) -> CmdResult<()> {
    state
        .service
        .save_seerfar_credential(SeerfarCredential { username, password })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn save_dianxiaomi_credential(
    state: State<'_, Arc<AppState>>,
    app_id: String,
    app_secret: String,
    access_token: String,
    refresh_token: String,
) -> CmdResult<()> {
    state
        .service
        .save_dianxiaomi_credential(DianxiaomiCredential {
            app_id,
            app_secret,
            access_token,
            refresh_token,
            access_token_expires_at: None,
            refresh_token_expires_at: None,
        })
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn test_dianxiaomi_connection(state: State<'_, Arc<AppState>>) -> CmdResult<usize> {
    let cred = state
        .service
        .load_dianxiaomi_credential()
        .map_err(map_err)?
        .ok_or_else(|| "请先保存店小秘开放平台凭证".to_string())?;
    let client = DianxiaomiClient::new(cred);
    let shop_count = client.test_connection().await.map_err(map_err)?;
    // Persist refreshed token if token_expired triggered auto-refresh
    let latest = client.current_credential().await;
    let _ = state.service.save_dianxiaomi_credential(latest).await;
    Ok(shop_count)
}

#[tauri::command]
pub async fn trigger_dxm_sync(state: State<'_, Arc<AppState>>) -> CmdResult<DxmSyncReport> {
    let cred = state
        .service
        .load_dianxiaomi_credential()
        .map_err(map_err)?
        .ok_or_else(|| "请先配置店小秘开放平台凭证".to_string())?;
    let client = DianxiaomiClient::new(cred);
    let report = client
        .sync_into_db(state.service.db(), 5)
        .await
        .map_err(map_err)?;
    let latest = client.current_credential().await;
    let _ = state.service.save_dianxiaomi_credential(latest).await;
    Ok(report)
}

#[tauri::command]
pub async fn delete_credential(
    state: State<'_, Arc<AppState>>,
    system: String,
) -> CmdResult<()> {
    state
        .service
        .delete_credential(&system)
        .await
        .map_err(map_err)
}

// ============================================================
// Google Drive OAuth, Snapshots & Multi-Device Lock (Section 8.3)
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
pub struct StartOAuthResponse {
    pub authorize_url: String,
    pub redirect_uri: String,
}

fn resolve_builtin_google_oauth() -> Result<(String, Option<String>), String> {
    let cid = BUILTIN_GOOGLE_CLIENT_ID
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            std::env::var("GOOGLE_OAUTH_CLIENT_ID")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .ok_or_else(|| "内置 Google OAuth Client ID 尚未配置，请重新从官方构建下载客户端。".to_string())?;

    let csec = BUILTIN_GOOGLE_CLIENT_SECRET
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            std::env::var("GOOGLE_OAUTH_CLIENT_SECRET")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });

    Ok((cid, csec))
}

/// One-click Google Drive OAuth PKCE desktop login using built-in Client ID
/// and an automatic local loopback HTTP callback server (`http://127.0.0.1:<port>/oauth/callback`).
#[tauri::command]
pub async fn connect_google_drive(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CmdResult<StartOAuthResponse> {
    let (client_id, client_secret) = resolve_builtin_google_oauth()?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("无法启动本地 OAuth 回调监听: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("无法读取本地端口: {e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");
    let pkce = GoogleDriveClient::generate_pkce();
    let authorize_url =
        GoogleDriveClient::build_authorize_url(&client_id, &redirect_uri, &pkce, true)
            .map_err(map_err)?;

    let st = state.inner().clone();
    let expected_state = pkce.state.clone();
    let verifier = pkce.code_verifier.clone();
    let redir = redirect_uri.clone();

    tauri::async_runtime::spawn(async move {
        let accept_res =
            tokio::time::timeout(std::time::Duration::from_secs(300), listener.accept()).await;
        let Ok(Ok((mut stream, _))) = accept_res else {
            return;
        };
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_text.lines().next().unwrap_or("");
        let req_path = first_line.split_whitespace().nth(1).unwrap_or("/");

        let full_url = format!("http://127.0.0.1{req_path}");
        let parsed = url::Url::parse(&full_url).ok();
        let mut code_opt = None;
        let mut state_opt = None;
        if let Some(u) = parsed {
            for (k, v) in u.query_pairs() {
                if k == "code" {
                    code_opt = Some(v.to_string());
                } else if k == "state" {
                    state_opt = Some(v.to_string());
                }
            }
        }

        let (status_line, html_body) = match (code_opt, state_opt) {
            (Some(code), Some(got_state)) if got_state == expected_state => {
                match st
                    .drive
                    .exchange_code(
                        &client_id,
                        client_secret.as_deref(),
                        &code,
                        &redir,
                        &verifier,
                    )
                    .await
                {
                    Ok(cred) => {
                        let email = cred.account_email.clone();
                        let _ = st.service.save_google_drive_credential(cred).await;
                        st.service.emit(AppEvent::GoogleDriveConnected { email });
                        (
                            "HTTP/1.1 200 OK",
                            "<html><meta charset='utf-8'><body style='font-family:sans-serif;text-align:center;padding:60px'><h2>Google Drive 授权成功</h2><p>您现在可以关闭此浏览器标签页并返回「Ozon 智能选品」客户端。</p></body></html>",
                        )
                    }
                    Err(e) => {
                        tracing::error!("Google Drive OAuth token exchange failed: {}", e);
                        (
                            "HTTP/1.1 400 Bad Request",
                            "<html><meta charset='utf-8'><body style='font-family:sans-serif;text-align:center;padding:60px'><h2>授权失败</h2><p>请返回客户端重试 Google Drive 登录。</p></body></html>",
                        )
                    }
                }
            }
            _ => (
                "HTTP/1.1 400 Bad Request",
                "<html><meta charset='utf-8'><body style='font-family:sans-serif;text-align:center;padding:60px'><h2>授权已取消或无效</h2><p>请返回客户端重试。</p></body></html>",
            ),
        };

        let resp = format!(
            "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html_body}",
            html_body.len()
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.flush().await;
    });

    let _ = app.opener().open_url(&authorize_url, None::<&str>);

    Ok(StartOAuthResponse {
        authorize_url,
        redirect_uri,
    })
}

#[tauri::command]
pub async fn start_google_drive_oauth(
    state: State<'_, Arc<AppState>>,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> CmdResult<StartOAuthResponse> {
    let (cid, csec) = match client_id.filter(|s| !s.trim().is_empty()) {
        Some(custom_id) => (custom_id, client_secret),
        None => resolve_builtin_google_oauth()?,
    };
    let pkce = GoogleDriveClient::generate_pkce();
    let redirect_uri = "http://127.0.0.1:49210/oauth/callback".to_string();
    let authorize_url =
        GoogleDriveClient::build_authorize_url(&cid, &redirect_uri, &pkce, true)
            .map_err(map_err)?;

    {
        let mut guard = state
            .pending_oauth
            .lock()
            .map_err(|_| "OAuth state lock error".to_string())?;
        *guard = Some(PendingOAuth {
            client_id: cid,
            client_secret: csec,
            redirect_uri: redirect_uri.clone(),
            pkce,
        });
    }

    Ok(StartOAuthResponse {
        authorize_url,
        redirect_uri,
    })
}

#[tauri::command]
pub async fn complete_google_drive_oauth(
    state: State<'_, Arc<AppState>>,
    auth_code: String,
) -> CmdResult<()> {
    let pending = {
        let mut guard = state
            .pending_oauth
            .lock()
            .map_err(|_| "OAuth state lock error".to_string())?;
        guard
            .take()
            .ok_or_else(|| "请先发起 Google Drive 授权流程".to_string())?
    };

    let cred = state
        .drive
        .exchange_code(
            &pending.client_id,
            pending.client_secret.as_deref(),
            auth_code.trim(),
            &pending.redirect_uri,
            &pending.pkce.code_verifier,
        )
        .await
        .map_err(map_err)?;

    state
        .service
        .save_google_drive_credential(cred)
        .await
        .map_err(map_err)?;
    Ok(())
}

#[tauri::command]
pub async fn trigger_drive_backup(state: State<'_, Arc<AppState>>) -> CmdResult<String> {
    run_drive_snapshot_backup(&state, "manual")
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_drive_snapshots(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<Vec<DriveSnapshotEntry>> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await
        .map_err(map_err)?
        .ok_or_else(|| "Google Drive 未授权".to_string())?;
    state
        .drive
        .list_snapshots(&cred.access_token)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn restore_drive_snapshot(
    state: State<'_, Arc<AppState>>,
    file_id: String,
) -> CmdResult<String> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await
        .map_err(map_err)?
        .ok_or_else(|| "Google Drive 未授权".to_string())?;

    let tmp_zst = state.data_dir.join("restore_download.db.zst");
    state
        .drive
        .download_file(&cred.access_token, &file_id, &tmp_zst)
        .await
        .map_err(map_err)?;

    let db_path = state
        .service
        .db()
        .path()
        .ok_or_else(|| "当前数据库为内存模式，无法覆盖恢复".to_string())?;
    Database::restore_compressed_snapshot(&tmp_zst, db_path).map_err(map_err)?;
    let _ = std::fs::remove_file(&tmp_zst);

    Ok("快照已恢复，请重启客户端以加载最新数据。".to_string())
}

#[tauri::command]
pub async fn takeover_device_lock(state: State<'_, Arc<AppState>>) -> CmdResult<()> {
    let cred = ensure_fresh_drive_cred(&state.service, &state.drive)
        .await
        .map_err(map_err)?
        .ok_or_else(|| "Google Drive 未授权".to_string())?;

    // Pull latest snapshot if available, then take over lock
    let snaps = state
        .drive
        .list_snapshots(&cred.access_token)
        .await
        .map_err(map_err)?;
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
        .await
        .map_err(map_err)?;
    state.service.set_read_only_lock(None);
    Ok(())
}

// ============================================================
// Antigravity Setup Wizard (F8)
// ============================================================

#[tauri::command]
pub async fn get_antigravity_templates(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<AntigravityTemplates> {
    Ok(build_templates(&state.bridge_binary_path))
}

#[tauri::command]
pub async fn apply_antigravity_mcp_config(
    state: State<'_, Arc<AppState>>,
    custom_path: Option<String>,
) -> CmdResult<McpConfigWriteResult> {
    let target = custom_path
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_mcp_config_path);
    write_mcp_config(&target, &state.bridge_binary_path).map_err(map_err)
}

#[tauri::command]
pub async fn export_antigravity_skills(
    state: State<'_, Arc<AppState>>,
    custom_dir: Option<String>,
) -> CmdResult<SkillExportResult> {
    let target = custom_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_skills_target_dir);
    export_skills_from_source(skills_source(&state.bundled_skills_dir), &target).map_err(map_err)
}

#[tauri::command]
pub async fn inspect_antigravity_setup(
    state: State<'_, Arc<AppState>>,
) -> CmdResult<AntigravitySetupStatus> {
    Ok(inspect_antigravity_setup_from_source(
        &state.bridge_binary_path,
        skills_source(&state.bundled_skills_dir),
    ))
}

#[tauri::command]
pub async fn write_antigravity_automations(
    schedule: Option<AutomationScheduleConfig>,
) -> CmdResult<AutomationsWriteResult> {
    let cfg = schedule.unwrap_or_default();
    ozon_sel_core::antigravity::write_antigravity_automations(&cfg).map_err(map_err)
}

#[tauri::command]
pub async fn run_antigravity_one_click_setup(
    state: State<'_, Arc<AppState>>,
    schedule: Option<AutomationScheduleConfig>,
) -> CmdResult<OneClickSetupResult> {
    let cfg = schedule.unwrap_or_default();
    run_one_click_setup_from_source(
        &state.bridge_binary_path,
        skills_source(&state.bundled_skills_dir),
        &cfg,
    )
    .map_err(map_err)
}
