use super::callback::Callback;
use super::drive::{install, stored};
use crate::runtime::background::AppRuntime;
use crate::runtime::platform::open_external_url;
use ozon_sel_core::credentials::{mask_secret, GoogleDriveCredential};
use ozon_sel_core::drive::GoogleDriveClient;
use ozon_sel_core::service::{DriveAuthorization, DriveStatus};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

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

#[derive(Clone)]
pub struct DriveConfirmation {
    pub account: String,
    pub answer: mpsc::Sender<bool>,
}

/// Drive is an independent grant and can only finish within its initiating session.
pub async fn connect_google_drive(
    state: Arc<AppRuntime>,
    confirm: oneshot::Sender<DriveConfirmation>,
) -> anyhow::Result<DriveStatus> {
    state.service.session().check()?;
    if !state.service.drive_unverified() {
        state.service.ensure_writable()?;
    }
    let _attempt = state
        .drive_control
        .authorizing
        .try_lock()
        .map_err(|_| anyhow::anyhow!("已有云盘授权请求，请在浏览器中完成。"))?;
    let previous = stored(&state).await?;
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
        .await?;
    finish(&state, previous.as_ref(), cred, confirm).await
}

/// Compare only the workspace's stored Drive identity. Tool login email and
/// restored metadata must never select or silently replace a cloud account.
pub(super) async fn finish(
    state: &AppRuntime,
    previous: Option<&GoogleDriveCredential>,
    cred: GoogleDriveCredential,
    confirm: oneshot::Sender<DriveConfirmation>,
) -> anyhow::Result<DriveStatus> {
    state.service.session().check()?;
    if cred.refresh_token.trim().is_empty() || cred.reauthorization_required {
        anyhow::bail!("未获得离线授权，原云盘连接已保留。");
    }
    let Some(email) = cred
        .account_email
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        anyhow::bail!("无法确认 Google 账号，请重试。");
    };
    if previous.is_some()
        || state.service.drive_status().authorization != DriveAuthorization::Disconnected
    {
        let same = previous.and_then(|old| {
            if let Some(id) = old.account_id.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(cred.account_id.as_deref() == Some(id))
            } else {
                old.account_email
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|prior| email.eq_ignore_ascii_case(prior))
            }
        });
        match same {
            Some(false) => anyhow::bail!("所选账号与原云盘不一致，请重新选择原备份账号。"),
            Some(true) => {}
            None => {
                let (answer, mut reply) = mpsc::channel(1);
                let request = DriveConfirmation {
                    account: mask_secret(email),
                    answer,
                };
                if confirm.send(request).is_err()
                    || tokio::time::timeout(std::time::Duration::from_secs(120), reply.recv()).await
                        != Ok(Some(true))
                {
                    anyhow::bail!("未确认所选账号，原云盘连接已保留。");
                }
            }
        }
    }
    state.service.session().check()?;
    Ok(install(state, &cred).await?)
}
