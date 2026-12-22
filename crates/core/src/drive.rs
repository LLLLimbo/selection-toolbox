//! OAuth plus storage bound at construction to one verified workspace.
use crate::credentials::GoogleDriveCredential;
use crate::error::{CoreError, CoreResult};
mod legacy;
mod locks;
mod snapshots;
mod storage;

use crate::workspace::Owner;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Duration, Utc};
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";

const ENVIRONMENT: &str = if cfg!(debug_assertions) {
    "dev"
} else {
    "prod"
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkceChallenge {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveSnapshotEntry {
    pub file_id: String,
    pub name: String,
    pub created_time: String,
    pub size_bytes: Option<u64>,
    pub kind: String,
    /// Old unscoped files can be found only by an explicit manual search.
    pub legacy: bool,
    pub unbound: bool,
    pub(crate) version: Option<String>,
}

#[derive(Clone)]
pub struct GoogleDriveClient {
    owner: Owner,
    http: Client,
    api_base: String,
    upload_base: String,
    token_endpoint: String,
}

impl GoogleDriveClient {
    pub fn new(owner: &Owner) -> Self {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            owner: owner.clone(),
            http,
            api_base: DRIVE_API_BASE.to_string(),
            upload_base: DRIVE_UPLOAD_BASE.to_string(),
            token_endpoint: GOOGLE_TOKEN_ENDPOINT.to_string(),
        }
    }

    pub fn with_endpoints(
        owner: &Owner,
        api_base: String,
        upload_base: String,
        token_endpoint: String,
    ) -> Self {
        Self {
            owner: owner.clone(),
            http: Client::new(),
            api_base,
            upload_base,
            token_endpoint,
        }
    }

    /// Generates PKCE verifier/challenge and CSRF state for Desktop Loopback OAuth flow.
    pub fn generate_pkce() -> PkceChallenge {
        let mut raw = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut raw);
        let code_verifier = URL_SAFE_NO_PAD.encode(raw);
        let digest = Sha256::digest(code_verifier.as_bytes());
        let code_challenge = URL_SAFE_NO_PAD.encode(digest);

        let mut st = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut st);
        let state = URL_SAFE_NO_PAD.encode(st);

        PkceChallenge {
            code_verifier,
            code_challenge,
            state,
        }
    }

    /// Builds the Google OAuth2 Desktop authorization URL requesting non-sensitive scopes
    /// (`drive.appdata` + `drive.file`).
    pub fn build_authorize_url(
        client_id: &str,
        redirect_uri: &str,
        pkce: &PkceChallenge,
        include_visible_reports_scope: bool,
    ) -> CoreResult<String> {
        let scope = if include_visible_reports_scope {
            "https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email"
        } else {
            "https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/userinfo.email"
        };
        let mut u = url::Url::parse(GOOGLE_AUTH_ENDPOINT)
            .map_err(|e| CoreError::Internal(format!("Invalid auth URL: {e}")))?;
        u.query_pairs_mut()
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", scope)
            .append_pair("code_challenge", &pkce.code_challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent")
            .append_pair("state", &pkce.state);
        Ok(u.to_string())
    }

    /// Exchanges OAuth2 authorization code for access + refresh tokens.
    pub async fn exchange_code(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        code: &str,
        redirect_uri: &str,
        code_verifier: &str,
    ) -> CoreResult<GoogleDriveCredential> {
        let mut params = vec![
            ("client_id", client_id.to_string()),
            ("code", code.to_string()),
            ("redirect_uri", redirect_uri.to_string()),
            ("grant_type", "authorization_code".to_string()),
            ("code_verifier", code_verifier.to_string()),
        ];
        if let Some(sec) = client_secret {
            if !sec.is_empty() {
                params.push(("client_secret", sec.to_string()));
            }
        }

        let resp = self
            .http
            .post(&self.token_endpoint)
            .form(&params)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_OAUTH".to_string(),
                message: e.to_string(),
            })?;

        let status = resp.status();
        let body: Value = resp.json().await.map_err(|e| CoreError::ExternalApi {
            code: "DRIVE_OAUTH".to_string(),
            message: e.to_string(),
        })?;

        if !status.is_success() {
            return Err(CoreError::ExternalApi {
                code: body["error"].as_str().unwrap_or("oauth_error").to_string(),
                message: body["error_description"]
                    .as_str()
                    .unwrap_or("OAuth token exchange failed")
                    .to_string(),
            });
        }

        let access_token = body["access_token"]
            .as_str()
            .ok_or_else(|| CoreError::ExternalApi {
                code: "DRIVE_OAUTH".to_string(),
                message: "Missing access_token".to_string(),
            })?
            .to_string();
        let refresh_token = body["refresh_token"].as_str().unwrap_or("").to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(3600);
        let expires_at = (Utc::now() + Duration::seconds(expires_in)).to_rfc3339();
        let account_email = self.fetch_user_email(&access_token).await;

        Ok(GoogleDriveCredential {
            client_id: client_id.to_string(),
            client_secret: client_secret.map(|s| s.to_string()),
            access_token,
            refresh_token,
            expires_at: Some(expires_at),
            account_email,
        })
    }

    /// Best-effort fetch of signed-in Google account email for masked UI display.
    pub async fn fetch_user_email(&self, access_token: &str) -> Option<String> {
        let resp = self
            .http
            .get("https://www.googleapis.com/oauth2/v2/userinfo")
            .bearer_auth(access_token)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: Value = resp.json().await.ok()?;
        body["email"].as_str().map(|s| s.to_string())
    }

    /// Refreshes Google Drive access token using the stored refresh token.
    pub async fn refresh_access_token(
        &self,
        cred: &GoogleDriveCredential,
    ) -> CoreResult<GoogleDriveCredential> {
        let mut params = vec![
            ("client_id", cred.client_id.clone()),
            ("refresh_token", cred.refresh_token.clone()),
            ("grant_type", "refresh_token".to_string()),
        ];
        if let Some(sec) = &cred.client_secret {
            if !sec.is_empty() {
                params.push(("client_secret", sec.clone()));
            }
        }
        let resp = self
            .http
            .post(&self.token_endpoint)
            .form(&params)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_REFRESH".to_string(),
                message: e.to_string(),
            })?;
        let status = resp.status();
        let body: Value = resp.json().await.map_err(|e| CoreError::ExternalApi {
            code: "DRIVE_REFRESH".to_string(),
            message: e.to_string(),
        })?;
        if !status.is_success() {
            return Err(CoreError::ExternalApi {
                code: body["error"]
                    .as_str()
                    .unwrap_or("invalid_grant")
                    .to_string(),
                message: body["error_description"]
                    .as_str()
                    .unwrap_or("Refresh token expired or revoked (check Google Cloud In Production status)")
                    .to_string(),
            });
        }

        let mut updated = cred.clone();
        updated.access_token = body["access_token"]
            .as_str()
            .ok_or_else(|| CoreError::ExternalApi {
                code: "DRIVE_REFRESH".to_string(),
                message: "Missing access_token in refresh response".to_string(),
            })?
            .to_string();
        let expires_in = body["expires_in"].as_i64().unwrap_or(3600);
        updated.expires_at = Some((Utc::now() + Duration::seconds(expires_in)).to_rfc3339());
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pkce_and_authorize_url() {
        let pkce = GoogleDriveClient::generate_pkce();
        assert!(pkce.code_verifier.len() >= 43);
        assert!(pkce.code_challenge.len() >= 43);
        let url = GoogleDriveClient::build_authorize_url(
            "client-123",
            "http://127.0.0.1:49210/callback",
            &pkce,
            true,
        )
        .unwrap();
        assert!(url.contains("drive.appdata"));
        assert!(url.contains("drive.file"));
        assert!(url.contains("code_challenge_method=S256"));
    }
}
