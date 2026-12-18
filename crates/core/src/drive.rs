use crate::credentials::GoogleDriveCredential;
use crate::error::{CoreError, CoreResult};
use crate::models::DeviceLockInfo;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";

const DEVICE_LOCK_FILENAME: &str = "device_lock.json";
const LOCK_TTL_MINUTES: i64 = 15;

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
    pub kind: String, // "daily" | "weekly" | "manual"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeviceLockPayload {
    device_id: String,
    hostname: String,
    heartbeat_at: String,
}

#[derive(Clone)]
pub struct GoogleDriveClient {
    http: Client,
    api_base: String,
    upload_base: String,
    token_endpoint: String,
}

impl Default for GoogleDriveClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GoogleDriveClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            api_base: DRIVE_API_BASE.to_string(),
            upload_base: DRIVE_UPLOAD_BASE.to_string(),
            token_endpoint: GOOGLE_TOKEN_ENDPOINT.to_string(),
        }
    }

    pub fn with_endpoints(api_base: String, upload_base: String, token_endpoint: String) -> Self {
        Self {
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

    /// Lists snapshots stored in `appDataFolder`, newest first.
    pub async fn list_snapshots(&self, access_token: &str) -> CoreResult<Vec<DriveSnapshotEntry>> {
        let url = format!("{}/files", self.api_base);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(access_token)
            .query(&[
                ("spaces", "appDataFolder"),
                ("q", "name contains 'ozon_snapshot_' and trashed = false"),
                ("fields", "files(id,name,createdTime,size)"),
                ("orderBy", "createdTime desc"),
                ("pageSize", "100"),
            ])
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_LIST".to_string(),
                message: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(CoreError::ExternalApi {
                code: format!("HTTP_{}", resp.status().as_u16()),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        let body: Value = resp.json().await.map_err(|e| CoreError::ExternalApi {
            code: "DRIVE_LIST".to_string(),
            message: e.to_string(),
        })?;

        let mut out = Vec::new();
        if let Some(files) = body["files"].as_array() {
            for f in files {
                let name = f["name"].as_str().unwrap_or_default().to_string();
                let kind = if name.contains("_weekly_") {
                    "weekly"
                } else if name.contains("_daily_") {
                    "daily"
                } else {
                    "manual"
                };
                out.push(DriveSnapshotEntry {
                    file_id: f["id"].as_str().unwrap_or_default().to_string(),
                    name,
                    created_time: f["createdTime"].as_str().unwrap_or_default().to_string(),
                    size_bytes: f["size"].as_str().and_then(|s| s.parse::<u64>().ok()),
                    kind: kind.to_string(),
                });
            }
        }
        Ok(out)
    }

    /// Uploads a compressed SQLite snapshot to `appDataFolder` and enforces retention
    /// (keep latest 14 daily + 8 weekly snapshots per Section 8.3).
    pub async fn upload_snapshot(
        &self,
        access_token: &str,
        local_zst_path: &Path,
        kind: &str,
    ) -> CoreResult<String> {
        let bytes = std::fs::read(local_zst_path)?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let filename = format!("ozon_snapshot_{kind}_{stamp}.db.zst");

        let file_id = self
            .upload_appdata_file(access_token, &filename, "application/zstd", bytes)
            .await?;

        // Enforce retention policy best-effort
        if let Ok(all) = self.list_snapshots(access_token).await {
            let daily: Vec<_> = all.iter().filter(|f| f.kind == "daily").collect();
            for stale in daily.iter().skip(14) {
                let _ = self.delete_file(access_token, &stale.file_id).await;
            }
            let weekly: Vec<_> = all.iter().filter(|f| f.kind == "weekly").collect();
            for stale in weekly.iter().skip(8) {
                let _ = self.delete_file(access_token, &stale.file_id).await;
            }
        }

        Ok(file_id)
    }

    /// Uploads a research report's Markdown and JSON archive to Google Drive (`drive.file` or `appDataFolder`).
    pub async fn upload_report_archive(
        &self,
        access_token: &str,
        product_key: &str,
        version: i64,
        markdown: &str,
        report_json: &str,
    ) -> CoreResult<(String, String)> {
        let safe_key = product_key.replace(':', "_");
        let md_name = format!("report_{safe_key}_v{version}.md");
        let json_name = format!("report_{safe_key}_v{version}.json");

        let md_id = self
            .upload_appdata_file(
                access_token,
                &md_name,
                "text/markdown; charset=utf-8",
                markdown.as_bytes().to_vec(),
            )
            .await?;
        let json_id = self
            .upload_appdata_file(
                access_token,
                &json_name,
                "application/json; charset=utf-8",
                report_json.as_bytes().to_vec(),
            )
            .await?;
        Ok((md_id, json_id))
    }

    /// Downloads a Drive file by ID to a local path.
    pub async fn download_file(
        &self,
        access_token: &str,
        file_id: &str,
        dest_path: &Path,
    ) -> CoreResult<u64> {
        let url = format!("{}/files/{}?alt=media", self.api_base, file_id);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_DOWNLOAD".to_string(),
                message: e.to_string(),
            })?;
        if !resp.status().is_success() {
            return Err(CoreError::ExternalApi {
                code: format!("HTTP_{}", resp.status().as_u16()),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        let bytes = resp.bytes().await.map_err(|e| CoreError::ExternalApi {
            code: "DRIVE_DOWNLOAD".to_string(),
            message: e.to_string(),
        })?;
        std::fs::write(dest_path, &bytes)?;
        Ok(bytes.len() as u64)
    }

    /// Reads the multi-device lock from `appDataFolder`. Returns `Some(DeviceLockInfo)` if an active lock exists.
    pub async fn check_device_lock(
        &self,
        access_token: &str,
        current_device_id: &str,
    ) -> CoreResult<Option<DeviceLockInfo>> {
        let Some(file_id) = self
            .find_appdata_file_id(access_token, DEVICE_LOCK_FILENAME)
            .await?
        else {
            return Ok(None);
        };

        let url = format!("{}/files/{}?alt=media", self.api_base, file_id);
        let resp = self
            .http
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_LOCK".to_string(),
                message: e.to_string(),
            })?;
        if !resp.status().is_success() {
            return Err(lock_unavailable());
        }
        let payload: DeviceLockPayload = resp.json().await.map_err(|_| lock_unavailable())?;
        if payload.device_id.is_empty() {
            return Err(lock_unavailable());
        }
        let heartbeat = DateTime::parse_from_rfc3339(&payload.heartbeat_at)
            .map_err(|_| lock_unavailable())?;
        let is_active = Utc::now() - heartbeat.with_timezone(&Utc) < Duration::minutes(LOCK_TTL_MINUTES);

        if !is_active {
            return Ok(None);
        }

        let is_other = payload.device_id != current_device_id;
        Ok(Some(DeviceLockInfo {
            device_id: payload.device_id,
            hostname: payload.hostname,
            heartbeat_at: payload.heartbeat_at,
            is_other_device: is_other,
        }))
    }

    /// Writes or refreshes the device lock in `appDataFolder` (used on startup, heartbeat, and takeover).
    pub async fn write_device_lock(
        &self,
        access_token: &str,
        device_id: &str,
        hostname: &str,
    ) -> CoreResult<()> {
        let payload = DeviceLockPayload {
            device_id: device_id.to_string(),
            hostname: hostname.to_string(),
            heartbeat_at: Utc::now().to_rfc3339(),
        };
        let bytes = serde_json::to_vec(&payload)?;

        if let Some(existing_id) = self
            .find_appdata_file_id(access_token, DEVICE_LOCK_FILENAME)
            .await?
        {
            let url = format!(
                "{}/files/{}?uploadType=media",
                self.upload_base, existing_id
            );
            let resp = self
                .http
                .patch(&url)
                .bearer_auth(access_token)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(bytes)
                .send()
                .await
                .map_err(|e| CoreError::ExternalApi {
                    code: "DRIVE_LOCK".to_string(),
                    message: e.to_string(),
                })?;
            if !resp.status().is_success() {
                return Err(CoreError::ExternalApi {
                    code: format!("HTTP_{}", resp.status().as_u16()),
                    message: resp.text().await.unwrap_or_default(),
                });
            }
        } else {
            self.upload_appdata_file(access_token, DEVICE_LOCK_FILENAME, "application/json", bytes)
                .await?;
        }
        Ok(())
    }

    async fn find_appdata_file_id(
        &self,
        access_token: &str,
        filename: &str,
    ) -> CoreResult<Option<String>> {
        let url = format!("{}/files", self.api_base);
        let q = format!("name = '{}' and trashed = false", filename.replace('\'', ""));
        let resp = self
            .http
            .get(&url)
            .bearer_auth(access_token)
            .query(&[
                ("spaces", "appDataFolder"),
                ("q", q.as_str()),
                ("fields", "files(id)"),
                ("pageSize", "1"),
            ])
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_FIND".to_string(),
                message: e.to_string(),
            })?;
        if !resp.status().is_success() {
            return Err(lock_unavailable());
        }
        let body: Value = resp.json().await.map_err(|_| lock_unavailable())?;
        let files = body["files"].as_array().ok_or_else(lock_unavailable)?;
        files.first().map(|f| {
            f["id"].as_str().filter(|id| !id.is_empty()).map(str::to_owned)
                .ok_or_else(lock_unavailable)
        }).transpose()
    }

    async fn upload_appdata_file(
        &self,
        access_token: &str,
        filename: &str,
        mime: &str,
        content: Vec<u8>,
    ) -> CoreResult<String> {
        let boundary = "ozon_selection_boundary_7f9a";
        let metadata = json!({
            "name": filename,
            "parents": ["appDataFolder"]
        });

        let mut body = Vec::new();
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
        body.extend_from_slice(metadata.to_string().as_bytes());
        body.extend_from_slice(format!("\r\n--{boundary}\r\n").as_bytes());
        body.extend_from_slice(format!("Content-Type: {mime}\r\n\r\n").as_bytes());
        body.extend_from_slice(&content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url = format!("{}/files?uploadType=multipart&fields=id", self.upload_base);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(access_token)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DRIVE_UPLOAD".to_string(),
                message: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(CoreError::ExternalApi {
                code: format!("HTTP_{}", resp.status().as_u16()),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        let parsed: Value = resp.json().await.map_err(|e| CoreError::ExternalApi {
            code: "DRIVE_UPLOAD".to_string(),
            message: e.to_string(),
        })?;
        Ok(parsed["id"].as_str().unwrap_or_default().to_string())
    }

    async fn delete_file(&self, access_token: &str, file_id: &str) -> CoreResult<()> {
        let url = format!("{}/files/{}", self.api_base, file_id);
        let _ = self.http.delete(&url).bearer_auth(access_token).send().await;
        Ok(())
    }
}

fn lock_unavailable() -> CoreError {
    CoreError::ExternalApi {
        code: "DRIVE_LOCK".into(),
        message: "无法核实 Google Drive 设备锁，请检查网络和云盘授权。".into(),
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
