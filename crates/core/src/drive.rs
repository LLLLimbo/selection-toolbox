//! OAuth plus storage bound at construction to one verified workspace.
use crate::credentials::GoogleDriveCredential;
use crate::error::{CoreError, CoreResult};
mod legacy;
mod locks;
mod request;
mod snapshots;
mod storage;
pub(crate) use locks::TTL as LOCK_TTL_MINUTES;
pub use request::{DriveError, DriveIssue, DriveStage, DriveToken};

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

#[derive(Clone)]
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
    profile_endpoint: String,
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
            profile_endpoint: "https://www.googleapis.com/oauth2/v2/userinfo".into(),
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
            profile_endpoint: format!("{api_base}/userinfo"),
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

        let stage = DriveStage::Exchange;
        let body = self.token_response(params, stage).await?;
        let refresh_token = nonempty(&body["refresh_token"])
            .ok_or_else(|| DriveError::new(stage, DriveIssue::MissingRefresh))?;
        validate_scope(&body, stage)?;
        let access_token =
            nonempty(&body["access_token"]).ok_or_else(|| DriveError::invalid(stage))?;
        let expires_at = access_expiry(&body, stage)?;
        let refresh_token_expires_at = expiry(&body["refresh_token_expires_in"], stage)?;
        let (account_id, account_email) = self.profile(access_token).await?;
        Ok(GoogleDriveCredential {
            client_id: client_id.into(),
            client_secret: client_secret.map(str::to_owned),
            access_token: access_token.into(),
            refresh_token: refresh_token.into(),
            expires_at,
            refresh_token_expires_at,
            account_email: Some(account_email),
            account_id: Some(account_id),
            reauthorization_required: false,
        })
    }

    async fn token_response(
        &self,
        params: Vec<(&str, String)>,
        stage: DriveStage,
    ) -> CoreResult<Value> {
        let req = self.http.post(&self.token_endpoint).form(&params);
        request::send(req, stage)
            .await?
            .json()
            .await
            .map_err(|_| DriveError::invalid(stage))
    }

    async fn profile(&self, token: &str) -> CoreResult<(String, String)> {
        let stage = DriveStage::Profile;
        let req = self.http.get(&self.profile_endpoint).bearer_auth(token);
        let body: Value = request::send(req, stage)
            .await?
            .json()
            .await
            .map_err(|_| DriveError::invalid(stage))?;
        match (nonempty(&body["id"]), nonempty(&body["email"])) {
            (Some(id), Some(email)) if body["verified_email"] == true => {
                Ok((id.into(), email.into()))
            }
            _ => Err(DriveError::new(stage, DriveIssue::Identity).into()),
        }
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
        let stage = DriveStage::Refresh;
        let body = self.token_response(params, stage).await?;
        if body.get("scope").is_some() {
            validate_scope(&body, stage)?;
        }
        let mut updated = cred.clone();
        updated.access_token = nonempty(&body["access_token"])
            .ok_or_else(|| DriveError::invalid(stage))?
            .into();
        updated.expires_at = access_expiry(&body, stage)?;
        if let Some(rotated) = nonempty(&body["refresh_token"]) {
            updated.refresh_token = rotated.to_owned();
        }
        if let Some(exp) = expiry(&body["refresh_token_expires_in"], stage)? {
            updated.refresh_token_expires_at = Some(exp);
        }
        Ok(updated)
    }
}

fn nonempty(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.trim().is_empty())
}

fn validate_scope(body: &Value, stage: DriveStage) -> CoreResult<()> {
    let scopes = body["scope"].as_str().unwrap_or_default();
    if scopes
        .split_ascii_whitespace()
        .any(|s| s == "https://www.googleapis.com/auth/drive.appdata")
        && scopes.split_ascii_whitespace().any(|s| {
            matches!(
                s,
                "email" | "https://www.googleapis.com/auth/userinfo.email"
            )
        })
    {
        return Ok(());
    }
    Err(DriveError::new(stage, DriveIssue::Permissions).into())
}

fn access_expiry(body: &Value, stage: DriveStage) -> CoreResult<Option<String>> {
    // Keep the existing default for a missing access lifetime only. A
    // refresh grant has no inferred lifetime.
    let default = Value::from(3600);
    expiry(body.get("expires_in").unwrap_or(&default), stage)
}

fn expiry(value: &Value, stage: DriveStage) -> CoreResult<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    value
        .as_i64()
        .filter(|s| *s > 0)
        .and_then(Duration::try_seconds)
        .and_then(|duration| Utc::now().checked_add_signed(duration))
        .map(|date| Some(date.to_rfc3339()))
        .ok_or_else(|| DriveError::invalid(stage))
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
