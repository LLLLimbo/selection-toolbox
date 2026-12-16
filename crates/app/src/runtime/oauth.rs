use crate::runtime::background::AppRuntime;
use crate::runtime::platform::open_external_url;
use ozon_sel_core::drive::{GoogleDriveClient, PkceChallenge};
use ozon_sel_core::service::AppEvent;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BUILTIN_GOOGLE_CLIENT_ID: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_ID");
const BUILTIN_GOOGLE_CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_OAUTH_CLIENT_SECRET");

#[derive(Clone)]
#[allow(dead_code)]
pub struct PendingOAuth {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub redirect_uri: String,
    pub pkce: PkceChallenge,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct StartOAuthResponse {
    pub authorize_url: String,
    #[allow(dead_code)]
    pub redirect_uri: String,
}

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

/// One-click Google Drive OAuth PKCE desktop login using built-in Client ID
/// and an automatic local loopback HTTP callback server (`http://127.0.0.1:<port>/oauth/callback`).
pub async fn connect_google_drive(state: Arc<AppRuntime>) -> anyhow::Result<StartOAuthResponse> {
    let (client_id, client_secret) = resolve_builtin_google_oauth()?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| anyhow::anyhow!("无法启动本地 OAuth 回调监听: {e}"))?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");
    let pkce = GoogleDriveClient::generate_pkce();
    let authorize_url =
        GoogleDriveClient::build_authorize_url(&client_id, &redirect_uri, &pkce, true)?;

    let st = state.clone();
    let expected_state = pkce.state.clone();
    let verifier = pkce.code_verifier.clone();
    let redir = redirect_uri.clone();

    tokio::spawn(async move {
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

    let _ = open_external_url(&authorize_url);

    Ok(StartOAuthResponse {
        authorize_url,
        redirect_uri,
    })
}

#[allow(dead_code)]
pub fn start_google_drive_oauth(
    state: &AppRuntime,
    client_id: Option<String>,
    client_secret: Option<String>,
) -> anyhow::Result<StartOAuthResponse> {
    let (cid, csec) = match client_id.filter(|s| !s.trim().is_empty()) {
        Some(custom_id) => (custom_id, client_secret),
        None => resolve_builtin_google_oauth()?,
    };
    let pkce = GoogleDriveClient::generate_pkce();
    let redirect_uri = "http://127.0.0.1:49210/oauth/callback".to_string();
    let authorize_url = GoogleDriveClient::build_authorize_url(&cid, &redirect_uri, &pkce, true)?;

    let mut guard = state
        .pending_oauth
        .lock()
        .map_err(|_| anyhow::anyhow!("OAuth state lock error"))?;
    *guard = Some(PendingOAuth {
        client_id: cid,
        client_secret: csec,
        redirect_uri: redirect_uri.clone(),
        pkce,
    });

    Ok(StartOAuthResponse {
        authorize_url,
        redirect_uri,
    })
}

#[allow(dead_code)]
pub async fn complete_google_drive_oauth(
    state: &AppRuntime,
    auth_code: String,
) -> anyhow::Result<()> {
    let pending = {
        let mut guard = state
            .pending_oauth
            .lock()
            .map_err(|_| anyhow::anyhow!("OAuth state lock error"))?;
        guard
            .take()
            .ok_or_else(|| anyhow::anyhow!("请先发起 Google Drive 授权流程"))?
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
        .await?;

    state.service.save_google_drive_credential(cred).await?;
    Ok(())
}
