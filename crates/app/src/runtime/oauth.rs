use super::callback::Callback;
use crate::runtime::background::AppRuntime;
use crate::runtime::platform::open_external_url;
use ozon_sel_core::drive::GoogleDriveClient;
use ozon_sel_core::service::AppEvent;
use std::sync::Arc;

const BUILTIN_GOOGLE_CLIENT_ID: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_ID");
const BUILTIN_GOOGLE_CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_SECRET");

pub fn resolve_builtin_google_oauth() -> anyhow::Result<(String, Option<String>)> {
    let cid = BUILTIN_GOOGLE_CLIENT_ID
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            std::env::var("GOOGLE_OAUTH_CLIENT_ID")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .ok_or_else(|| {
            anyhow::anyhow!("内置 Google OAuth Client ID 尚未配置，请重新从官方构建下载客户端。")
        })?;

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

/// Drive is an independent grant and can only finish within its initiating session.
pub async fn connect_google_drive(state: Arc<AppRuntime>) -> anyhow::Result<()> {
    state.service.session().check()?;
    if !state.service.drive_unverified() {
        state.service.ensure_writable()?;
    }
    let _attempt = state
        .drive_authorization
        .try_lock()
        .map_err(|_| anyhow::anyhow!("已有云盘授权请求，请在浏览器中完成。"))?;
    let (client_id, client_secret) = resolve_builtin_google_oauth()?;
    let callback = Callback::bind("/oauth/callback").await?;
    let redirect_uri = callback.redirect_uri();
    let pkce = GoogleDriveClient::generate_pkce();
    let url = GoogleDriveClient::build_authorize_url(&client_id, &redirect_uri, &pkce, true)?;
    state.service.session().check()?;
    open_external_url(&url).map_err(|_| anyhow::anyhow!("无法打开系统浏览器。"))?;
    let code = callback.wait(&pkce.state).await?;
    state.service.session().check()?;
    let cred = state
        .drive
        .exchange_code(
            &client_id,
            client_secret.as_deref(),
            &code,
            &redirect_uri,
            &pkce.code_verifier,
        )
        .await
        .map_err(|_| anyhow::anyhow!("Google Drive 授权失败，请重试。"))?;
    let email = cred.account_email.clone();
    let recheck = state.service.drive_unverified();
    state
        .service
        .save_google_drive_credential(cred.clone())
        .await?;
    super::background::check_drive_lock(&state, false).await;
    if recheck && state.service.ensure_writable().is_ok() {
        state.service.save_google_drive_credential(cred).await?;
    }
    state.service.session().check()?;
    state.service.emit(AppEvent::GoogleDriveConnected { email });
    Ok(())
}
