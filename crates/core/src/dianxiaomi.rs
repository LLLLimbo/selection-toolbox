use crate::credentials::{sanitize_credential_token, DianxiaomiCredential};
use crate::db::Database;
use crate::error::{CoreError, CoreResult};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Duration, NaiveDate, Utc};
use hmac::{Hmac, Mac};
use rand::distributions::Alphanumeric;
use rand::Rng;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio::time::{sleep, Instant};

type HmacSha256 = Hmac<Sha256>;

pub const DXM_API_BASE: &str = "https://api.dianxiaomi.com";
pub const DXM_OAUTH_BASE: &str = "https://www.dianxiaomi.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxmApiEnvelope {
    pub code: i32,
    pub data: Option<Value>,
    pub msg: Option<String>,
    #[serde(rename = "msgCode")]
    pub msg_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxmSyncReport {
    pub shops_synced: usize,
    pub products_synced: usize,
    pub ozon_listings_synced: usize,
    pub sales_rows_synced: usize,
    pub fee_rows_synced: usize,
    pub ad_rows_synced: usize,
    pub errors: Vec<String>,
}

/// Computes the exact Dianxiaomi Open Platform HMAC-SHA256 request signature:
///   message = "{appKey}&{timestamp_ms}&{path}"
///   key     = "{appSecret}{randomkey}"
///   digest  = hex_lower(HMAC_SHA256(key, message))
///   sign    = "{randomkey}{base64url_nopad(digest_utf8_bytes)}=="
pub fn compute_dxm_sign(
    app_key: &str,
    app_secret: &str,
    timestamp_ms: &str,
    path: &str,
    random_key: &str,
) -> CoreResult<String> {
    let clean_key = sanitize_credential_token(app_key);
    let clean_secret = sanitize_credential_token(app_secret);
    let clean_path = path.split('?').next().unwrap_or(path);
    let message = format!("{clean_key}&{timestamp_ms}&{clean_path}");
    let hmac_key = format!("{clean_secret}{random_key}");

    let mut mac = HmacSha256::new_from_slice(hmac_key.as_bytes())
        .map_err(|e| CoreError::Internal(format!("HMAC init failed: {e}")))?;
    mac.update(message.as_bytes());
    let digest_bytes = mac.finalize().into_bytes();
    let hex_lower = hex::encode(digest_bytes);
    let b64 = URL_SAFE_NO_PAD.encode(hex_lower.as_bytes());
    Ok(format!("{random_key}{b64}=="))
}

pub fn generate_random_key_5() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(5)
        .map(char::from)
        .collect()
}

/// Splits `[start, end]` inclusive into chunks of at most `max_days` (default 30 for Dianxiaomi 31-day limit).
pub fn chunk_date_range(start: NaiveDate, end: NaiveDate, max_days: i64) -> Vec<(NaiveDate, NaiveDate)> {
    if start > end {
        return Vec::new();
    }
    let step = (max_days.max(1)) - 1;
    let mut out = Vec::new();
    let mut cursor = start;
    while cursor <= end {
        let chunk_end = (cursor + Duration::days(step)).min(end);
        out.push((cursor, chunk_end));
        cursor = chunk_end + Duration::days(1);
    }
    out
}

pub fn map_dxm_sku_status(code: i64) -> &'static str {
    match code {
        1 => "on_sale",
        2 => "hot",
        3 => "new",
        4 => "slow_moving",
        5 => "clearance",
        6 => "discontinued",
        _ => "on_sale",
    }
}

pub fn map_dxm_dangerous_type(code: i64) -> &'static str {
    match code {
        0 => "none",
        1 => "battery_inside",
        2 => "battery_only",
        3 => "liquid",
        4 => "powder",
        5 => "paste",
        6 => "magnetic",
        7 => "other",
        _ => "none",
    }
}

#[derive(Clone)]
pub struct DianxiaomiClient {
    http: Client,
    api_base: String,
    oauth_base: String,
    cred: Arc<RwLock<DianxiaomiCredential>>,
    rate_gate: Arc<Mutex<Instant>>,
    min_interval_ms: u64,
    clock_offset_ms: Arc<AtomicI64>,
}

impl DianxiaomiClient {
    pub fn new(cred: DianxiaomiCredential) -> Self {
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            api_base: DXM_API_BASE.to_string(),
            oauth_base: DXM_OAUTH_BASE.to_string(),
            cred: Arc::new(RwLock::new(cred.sanitized())),
            rate_gate: Arc::new(Mutex::new(
                Instant::now() - std::time::Duration::from_secs(1),
            )),
            min_interval_ms: 250,
            clock_offset_ms: Arc::new(AtomicI64::new(0)),
        }
    }

    pub fn with_endpoints(
        cred: DianxiaomiCredential,
        api_base: String,
        oauth_base: String,
        min_interval_ms: u64,
    ) -> Self {
        Self {
            http: Client::new(),
            api_base,
            oauth_base,
            cred: Arc::new(RwLock::new(cred.sanitized())),
            rate_gate: Arc::new(Mutex::new(
                Instant::now() - std::time::Duration::from_secs(1),
            )),
            min_interval_ms,
            clock_offset_ms: Arc::new(AtomicI64::new(0)),
        }
    }

    pub async fn current_credential(&self) -> DianxiaomiCredential {
        self.cred.read().await.clone()
    }

    /// Calls `POST https://www.dianxiaomi.com/oauth2/refresh_token.htm` and updates internal token.
    pub async fn refresh_access_token(&self) -> CoreResult<DianxiaomiCredential> {
        let current = self.cred.read().await.clone();
        let url = format!("{}/oauth2/refresh_token.htm", self.oauth_base);
        let params = [
            ("client_id", current.app_id.as_str()),
            ("client_secret", current.app_secret.as_str()),
            ("refresh_token", current.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ];

        let resp = self
            .http
            .post(&url)
            .form(&params)
            .send()
            .await
            .map_err(|e| CoreError::ExternalApi {
                code: "DXM_REFRESH_NETWORK".to_string(),
                message: e.to_string(),
            })?;

        let body: Value = resp.json().await.map_err(|e| CoreError::ExternalApi {
            code: "DXM_REFRESH_PARSE".to_string(),
            message: e.to_string(),
        })?;

        if let Some(err) = body["error"].as_str() {
            return Err(CoreError::ExternalApi {
                code: err.to_string(),
                message: body["error_description"]
                    .as_str()
                    .unwrap_or("Refresh token expired")
                    .to_string(),
            });
        }

        let new_access = body["accessToken"]
            .as_str()
            .ok_or_else(|| CoreError::ExternalApi {
                code: "DXM_REFRESH_INVALID".to_string(),
                message: "Missing accessToken in refresh response".to_string(),
            })?
            .to_string();
        let new_refresh = body["refreshToken"]
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or(current.refresh_token.clone());
        let expires_in_secs = body["expiresIn"].as_i64().unwrap_or(30 * 86400);
        let new_expires_at = (Utc::now() + Duration::seconds(expires_in_secs)).to_rfc3339();

        let mut guard = self.cred.write().await;
        guard.access_token = sanitize_credential_token(&new_access);
        guard.refresh_token = sanitize_credential_token(&new_refresh);
        guard.access_token_expires_at = Some(new_expires_at);
        Ok(guard.clone())
    }

    /// Unified signed POST call with rate-limiting, `call_size_limit` exponential backoff,
    /// and automatic single-retry token refresh on `token_expired`.
    pub async fn post_json(&self, path: &str, payload: &Value) -> CoreResult<Value> {
        let mut refreshed_once = false;
        let mut clock_synced_once = false;
        let max_attempts = 4u32;

        for attempt in 0..max_attempts {
            // Simple token-bucket pacing
            if self.min_interval_ms > 0 {
                let mut gate = self.rate_gate.lock().await;
                let now = Instant::now();
                let next_ok = *gate + std::time::Duration::from_millis(self.min_interval_ms);
                if next_ok > now {
                    sleep(next_ok - now).await;
                }
                *gate = Instant::now();
            }

            let cred = self.cred.read().await.clone().sanitized();
            let now_ms = Utc::now().timestamp_millis() + self.clock_offset_ms.load(Ordering::Relaxed);
            let ts = now_ms.to_string();
            let random_key = generate_random_key_5();
            let sign = compute_dxm_sign(&cred.app_id, &cred.app_secret, &ts, path, &random_key)?;

            let url = format!("{}{}", self.api_base, path);
            let resp = self
                .http
                .post(&url)
                .header("Content-Type", "application/json;charset=utf-8")
                .header("clientId", &cred.app_id)
                .header("timestamp", &ts)
                .header("sign", &sign)
                .header("accessToken", &cred.access_token)
                .json(payload)
                .send()
                .await;

            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    if attempt + 1 < max_attempts {
                        sleep(std::time::Duration::from_millis(300 * (1 << attempt))).await;
                        continue;
                    }
                    return Err(CoreError::ExternalApi {
                        code: "DXM_NETWORK".to_string(),
                        message: e.to_string(),
                    });
                }
            };

            let status = resp.status();
            if status.as_u16() == 429 || status.is_server_error() {
                if attempt + 1 < max_attempts {
                    sleep(std::time::Duration::from_millis(500 * (1 << attempt))).await;
                    continue;
                }
                return Err(CoreError::ExternalApi {
                    code: format!("HTTP_{}", status.as_u16()),
                    message: format!("Dianxiaomi HTTP error {}", status),
                });
            }

            let server_date = resp
                .headers()
                .get(reqwest::header::DATE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            let env: DxmApiEnvelope = resp.json().await.map_err(|e| CoreError::ExternalApi {
                code: "DXM_PARSE".to_string(),
                message: e.to_string(),
            })?;

            if env.code == 0 {
                return Ok(env.data.unwrap_or(Value::Null));
            }

            let msg_code = env.msg_code.unwrap_or_else(|| "unknown_error".to_string());
            let msg = env.msg.unwrap_or_else(|| "Dianxiaomi API error".to_string());

            let clock_resync_offset = if !clock_synced_once
                && (msg_code == "sign_error"
                    || msg_code.contains("timestamp")
                    || msg_code.contains("time"))
            {
                server_date
                    .as_deref()
                    .and_then(|d| chrono::DateTime::parse_from_rfc2822(d).ok())
                    .map(|dt| dt.timestamp_millis() - Utc::now().timestamp_millis())
                    .filter(|offset| {
                        (*offset - self.clock_offset_ms.load(Ordering::Relaxed)).abs() >= 30_000
                    })
            } else {
                None
            };
            if let Some(new_offset) = clock_resync_offset {
                self.clock_offset_ms.store(new_offset, Ordering::Relaxed);
                clock_synced_once = true;
                continue;
            }

            if msg_code == "token_expired" && !refreshed_once {
                refreshed_once = true;
                self.refresh_access_token().await?;
                continue;
            }

            if (msg_code == "call_size_limit" || msg_code == "system_error")
                && attempt + 1 < max_attempts
            {
                sleep(std::time::Duration::from_millis(600 * (1 << attempt))).await;
                continue;
            }

            return Err(CoreError::ExternalApi {
                code: msg_code,
                message: msg,
            });
        }

        Err(CoreError::ExternalApi {
            code: "DXM_RETRY_EXHAUSTED".to_string(),
            message: format!("Exhausted retries calling {path}"),
        })
    }

    // ========================================================
    // Individual Dianxiaomi Open API v1 Endpoints
    // ========================================================

    pub async fn list_shops(
        &self,
        platform: Option<&str>,
        auth_status: Option<i32>,
    ) -> CoreResult<Vec<Value>> {
        let mut body = serde_json::Map::new();
        if let Some(p) = platform {
            body.insert("platform".to_string(), json!(p));
        }
        if let Some(a) = auth_status {
            body.insert("authStatus".to_string(), json!(a));
        }
        let data = self.post_json("/v1/shop/all", &Value::Object(body)).await?;
        Ok(data.as_array().cloned().unwrap_or_default())
    }

    pub async fn list_warehouse_inventories(
        &self,
        warehouse_id: &str,
        page_num: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let body = json!({
            "warehouseId": warehouse_id,
            "pageNum": page_num,
            "pageSize": page_size.min(300)
        });
        self.post_json("/v1/warehouse-inventories", &body).await
    }

    pub async fn list_inventory_transactions(
        &self,
        warehouse_id: &str,
        start_time: &str,
        end_time: &str,
        page_num: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let body = json!({
            "warehouseId": warehouse_id,
            "startTime": start_time,
            "endTime": end_time,
            "pageNum": page_num,
            "pageSize": page_size.min(300)
        });
        self.post_json("/v1/inventory-transactions", &body).await
    }

    pub async fn list_dxm_products(
        &self,
        update_start: Option<&str>,
        update_end: Option<&str>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "pageNo": page_no,
            "pageSize": page_size.min(300)
        });
        if let (Some(s), Some(e)) = (update_start, update_end) {
            body["updateTimeStart"] = json!(s);
            body["updateTimeEnd"] = json!(e);
        }
        self.post_json("/v1/dxmProduct/pageList", &body).await
    }

    pub async fn get_dxm_product_detail(&self, sku_code: &str) -> CoreResult<Value> {
        self.post_json("/v1/dxmProduct/detail", &json!({ "skuCode": sku_code }))
            .await
    }

    pub async fn list_purchase_orders(
        &self,
        update_start: &str,
        update_end: &str,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let body = json!({
            "updateTimeStart": update_start,
            "updateTimeEnd": update_end,
            "pageNo": page_no,
            "pageSize": page_size.min(100)
        });
        self.post_json("/v1/purchase/order/pageList", &body).await
    }

    pub async fn list_suppliers(&self) -> CoreResult<Vec<Value>> {
        let data = self
            .post_json("/v1/purchase/supplier/list", &json!({}))
            .await?;
        Ok(data["list"].as_array().cloned().unwrap_or_default())
    }

    pub async fn list_ozon_products(
        &self,
        dxm_state: &str,
        shop_id: Option<i64>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "dxmState": dxm_state,
            "pageNo": page_no,
            "pageSize": page_size.min(300)
        });
        if let Some(sid) = shop_id {
            body["shopId"] = json!(sid);
        }
        self.post_json("/v1/product/ozon/list", &body).await
    }

    pub async fn list_sales_statistics(
        &self,
        start_date: &str,
        end_date: &str,
        time_category: &str,
        dxm_shop_id: Option<&str>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "startTime": start_date,
            "endTime": end_date,
            "timeCategory": time_category,
            "currency": "CNY",
            "pageNo": page_no,
            "pageSize": page_size.min(100)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/data/salesStatistics", &body).await
    }

    pub async fn list_sku_sales(
        &self,
        start_date: &str,
        end_date: &str,
        time_category: &str,
        dxm_shop_id: Option<&str>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "startTime": start_date,
            "endTime": end_date,
            "timeCategory": time_category,
            "currency": "CNY",
            "pageNo": page_no,
            "pageSize": page_size.min(100)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/data/skuSalesList", &body).await
    }

    pub async fn list_store_performance(
        &self,
        start_date: &str,
        end_date: &str,
        time_category: &str,
        dxm_shop_id: Option<&str>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "startTime": start_date,
            "endTime": end_date,
            "timeCategory": time_category,
            "currency": "CNY",
            "pageNo": page_no,
            "pageSize": page_size.min(100)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/data/storePerformance", &body).await
    }

    pub async fn list_ozon_settlements(
        &self,
        start_date: &str,
        end_date: &str,
        dxm_shop_id: Option<&str>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "settlementStartTime": start_date,
            "settlementEndTime": end_date,
            "pageNo": page_no,
            "pageSize": page_size.min(50)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/finance/ozonPlatformSettle", &body).await
    }

    pub async fn list_ozon_ad_indicators(
        &self,
        start_date: &str,
        end_date: &str,
        shop_ids: Option<&[i64]>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "startDate": start_date,
            "endDate": end_date,
            "adType": "CPC",
            "pageNo": page_no,
            "pageSize": page_size.min(200)
        });
        if let Some(ids) = shop_ids {
            if !ids.is_empty() {
                body["dxmShopIdList"] = json!(ids);
            }
        }
        self.post_json("/v1/ozonAd/cpc/campaign/indicator", &body)
            .await
    }

    pub async fn list_ozon_ad_products(
        &self,
        dxm_shop_id: Option<i64>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "pageNo": page_no,
            "pageSize": page_size.min(200)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/ozonAd/cpc/product/list", &body).await
    }

    pub async fn list_orders(
        &self,
        update_from: &str,
        update_to: &str,
        dxm_shop_id: Option<i64>,
        page_no: i32,
        page_size: i32,
    ) -> CoreResult<Value> {
        let mut body = json!({
            "orderUpdateTimeFrom": update_from,
            "orderUpdateTimeTo": update_to,
            "pageNo": page_no,
            "pageSize": page_size.min(100)
        });
        if let Some(sid) = dxm_shop_id {
            body["dxmShopId"] = json!(sid);
        }
        self.post_json("/v1/getOrderList", &body).await
    }

    /// Tests connectivity & credentials by listing Ozon shops.
    pub async fn test_connection(&self) -> CoreResult<usize> {
        let shops = self.list_shops(Some("OZON"), Some(1)).await?;
        Ok(shops.len())
    }

    /// Runs a resumable incremental synchronization of Dianxiaomi data into SQLite.
    /// `max_pages_per_endpoint` bounds single sync cycles for very large accounts while checkpointing state.
    pub async fn sync_into_db(
        &self,
        db: &Database,
        max_pages_per_endpoint: i32,
    ) -> CoreResult<DxmSyncReport> {
        let now_str = Utc::now().to_rfc3339();
        let today = Utc::now().date_naive();
        let mut report = DxmSyncReport {
            shops_synced: 0,
            products_synced: 0,
            ozon_listings_synced: 0,
            sales_rows_synced: 0,
            fee_rows_synced: 0,
            ad_rows_synced: 0,
            errors: Vec::new(),
        };

        // 1. Sync active Ozon shops
        let mut ozon_shop_ids: Vec<i64> = Vec::new();
        match self.list_shops(Some("OZON"), Some(1)).await {
            Ok(shops) => {
                for s in &shops {
                    let sid = s["dxmShopId"]
                        .as_str()
                        .map(|v| v.to_string())
                        .or_else(|| s["dxmShopId"].as_i64().map(|v| v.to_string()))
                        .unwrap_or_default();
                    if sid.is_empty() {
                        continue;
                    }
                    if let Ok(parsed_id) = sid.parse::<i64>() {
                        ozon_shop_ids.push(parsed_id);
                    }
                    let name = s["dxmShopName"].as_str().unwrap_or("");
                    let platform = s["platform"].as_str().unwrap_or("OZON");
                    let auth_status = s["authStatus"].as_i64().unwrap_or(1).to_string();
                    sqlx::query(
                        r#"INSERT INTO dxm_shops (dxm_shop_id, shop_name, platform, auth_status, raw_json, updated_at)
                           VALUES (?, ?, ?, ?, ?, ?)
                           ON CONFLICT(dxm_shop_id) DO UPDATE SET
                             shop_name = excluded.shop_name,
                             auth_status = excluded.auth_status,
                             raw_json = excluded.raw_json,
                             updated_at = excluded.updated_at"#,
                    )
                    .bind(&sid)
                    .bind(name)
                    .bind(platform)
                    .bind(&auth_status)
                    .bind(s.to_string())
                    .bind(&now_str)
                    .execute(db.pool())
                    .await?;
                    report.shops_synced += 1;
                }
                self.record_sync_ok(db, "shops", &today.to_string()).await?;
            }
            Err(e) => {
                self.record_sync_err(db, "shops", &e.to_string()).await?;
                report.errors.push(format!("shops: {e}"));
            }
        }

        // 2. Sync DXM Product catalog (incremental by updateTime if previously synced)
        let last_prod_sync = self.get_last_synced_date(db, "dxm_products").await?;
        let (upd_start, upd_end) = match last_prod_sync {
            Some(prev) => (
                Some(format!("{prev} 00:00:00")),
                Some(format!("{today} 23:59:59")),
            ),
            None => (None, None),
        };
        let mut page = 1;
        while page <= max_pages_per_endpoint {
            match self
                .list_dxm_products(upd_start.as_deref(), upd_end.as_deref(), page, 300)
                .await
            {
                Ok(data) => {
                    let list = data["list"].as_array().cloned().unwrap_or_default();
                    if list.is_empty() {
                        break;
                    }
                    for item in &list {
                        let sku_code = item["skuCode"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .or_else(|| item["itemCode"].as_str())
                            .unwrap_or("");
                        if sku_code.is_empty() {
                            continue;
                        }
                        let product_id = item["dxmProductId"].as_str();
                        let cn_name = item["cnName"].as_str();
                        let en_name = item["enName"].as_str();
                        let cat_name = item["categoryName"].as_str();
                        let img = item["mainImageUrl"].as_str();
                        let weight = item["weight"].as_f64();
                        let length = item["length"].as_f64();
                        let width = item["width"].as_f64();
                        let height = item["height"].as_f64();
                        let ref_price = item["referencePrice"].as_f64();
                        let sku_status = map_dxm_sku_status(item["skuStatus"].as_i64().unwrap_or(1));

                        sqlx::query(
                            r#"INSERT INTO dxm_items (
                                sku_code, product_id, cn_name, en_name, category_name, main_image_url,
                                weight_g, length_cm, width_cm, height_cm, reference_price_cny,
                                sku_status, raw_json, updated_at
                               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                               ON CONFLICT(sku_code) DO UPDATE SET
                                product_id = excluded.product_id,
                                cn_name = excluded.cn_name,
                                en_name = excluded.en_name,
                                category_name = excluded.category_name,
                                main_image_url = excluded.main_image_url,
                                weight_g = excluded.weight_g,
                                length_cm = excluded.length_cm,
                                width_cm = excluded.width_cm,
                                height_cm = excluded.height_cm,
                                reference_price_cny = excluded.reference_price_cny,
                                sku_status = excluded.sku_status,
                                raw_json = excluded.raw_json,
                                updated_at = excluded.updated_at"#,
                        )
                        .bind(sku_code)
                        .bind(product_id)
                        .bind(cn_name)
                        .bind(en_name)
                        .bind(cat_name)
                        .bind(img)
                        .bind(weight)
                        .bind(length)
                        .bind(width)
                        .bind(height)
                        .bind(ref_price)
                        .bind(sku_status)
                        .bind(item.to_string())
                        .bind(&now_str)
                        .execute(db.pool())
                        .await?;
                        report.products_synced += 1;
                    }
                    let total_page = data["totalPage"].as_i64().unwrap_or(1) as i32;
                    if page >= total_page {
                        self.record_sync_ok(db, "dxm_products", &today.to_string())
                            .await?;
                        break;
                    }
                    page += 1;
                }
                Err(e) => {
                    self.record_sync_err(db, "dxm_products", &e.to_string())
                        .await?;
                    report.errors.push(format!("dxm_products: {e}"));
                    break;
                }
            }
        }

        // 3. Sync Purchase Orders (also discovers warehouseIds for warehouse-inventories!)
        let mut discovered_warehouses: HashSet<String> = HashSet::new();
        let po_start = (today - Duration::days(30)).format("%Y-%m-%d 00:00:00").to_string();
        let po_end = today.format("%Y-%m-%d 23:59:59").to_string();
        if let Ok(po_data) = self.list_purchase_orders(&po_start, &po_end, 1, 100).await {
            if let Some(list) = po_data["list"].as_array() {
                for po in list {
                    if let Some(wid) = po["warehouseId"].as_str() {
                        if !wid.is_empty() {
                            discovered_warehouses.insert(wid.to_string());
                        }
                    }
                    let po_no = po["poNo"].as_str().unwrap_or("");
                    if po_no.is_empty() {
                        continue;
                    }
                    let _ = sqlx::query(
                        r#"INSERT INTO dxm_purchase_orders (
                            purchase_order_id, supplier_name, payable_amount_cny, purchase_type,
                            ordered_at, arrival_time, raw_json
                           ) VALUES (?, ?, ?, ?, ?, ?, ?)
                           ON CONFLICT(purchase_order_id) DO UPDATE SET
                            payable_amount_cny = excluded.payable_amount_cny,
                            arrival_time = excluded.arrival_time,
                            raw_json = excluded.raw_json"#,
                    )
                    .bind(po_no)
                    .bind(po["supplierName"].as_str())
                    .bind(po["payableAmount"].as_f64())
                    .bind(po["purchaseType"].as_str())
                    .bind(po["createTime"].as_str())
                    .bind(po["arrivalTime"].as_str())
                    .bind(po.to_string())
                    .execute(db.pool())
                    .await;
                }
            }
        }

        // 4. Sync Warehouse Inventories for discovered warehouses
        for wid in &discovered_warehouses {
            let mut w_page = 1;
            while w_page <= max_pages_per_endpoint {
                match self.list_warehouse_inventories(wid, w_page, 300).await {
                    Ok(data) => {
                        let list = data["list"].as_array().cloned().unwrap_or_default();
                        if list.is_empty() {
                            break;
                        }
                        for inv in &list {
                            let sku_code = inv["skuCode"].as_str().unwrap_or("");
                            if sku_code.is_empty() {
                                continue;
                            }
                            let avail = inv["availableStock"].as_i64().unwrap_or(0);
                            let in_transit = inv["inTransitStock"].as_i64().unwrap_or(0);
                            let unit_price = inv["unitPrice"].as_f64();
                            let _ = sqlx::query(
                                r#"INSERT INTO dxm_items (
                                    sku_code, cn_name, category_name, main_image_url,
                                    available_stock, in_transit_stock, unit_price_cny,
                                    reference_price_cny, updated_at
                                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                                   ON CONFLICT(sku_code) DO UPDATE SET
                                    available_stock = excluded.available_stock,
                                    in_transit_stock = excluded.in_transit_stock,
                                    unit_price_cny = COALESCE(excluded.unit_price_cny, dxm_items.unit_price_cny),
                                    reference_price_cny = COALESCE(dxm_items.reference_price_cny, excluded.unit_price_cny),
                                    updated_at = excluded.updated_at"#,
                            )
                            .bind(sku_code)
                            .bind(inv["productName"].as_str())
                            .bind(inv["categoryName"].as_str())
                            .bind(inv["mainImageUrl"].as_str())
                            .bind(avail)
                            .bind(in_transit)
                            .bind(unit_price)
                            .bind(unit_price)
                            .bind(&now_str)
                            .execute(db.pool())
                            .await;
                        }
                        let total = data["total"].as_i64().unwrap_or(0);
                        if (w_page as i64 * 300) >= total {
                            break;
                        }
                        w_page += 1;
                    }
                    Err(e) => {
                        report.errors.push(format!("warehouse {wid}: {e}"));
                        break;
                    }
                }
            }
        }

        // 5. Sync Ozon online products
        let mut oz_page = 1;
        while oz_page <= max_pages_per_endpoint {
            match self.list_ozon_products("online", None, oz_page, 300).await {
                Ok(data) => {
                    let items = data["items"].as_array().cloned().unwrap_or_default();
                    if items.is_empty() {
                        break;
                    }
                    for p in &items {
                        let pid = p["productId"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .or_else(|| p["id"].as_str())
                            .unwrap_or("");
                        if pid.is_empty() {
                            continue;
                        }
                        let shop_id = p["shopId"].as_i64().map(|v| v.to_string());
                        let offer_id = p["offerId"].as_str();
                        let sku = p["platformSku"].as_str();
                        let name = p["name"].as_str();
                        let img = p["mainImage"].as_str();
                        let rating = p["rating"].as_f64();
                        let s7 = p["saleNum7"].as_i64();
                        let s14 = p["saleNum14"].as_i64();
                        let s30 = p["saleNum30"].as_i64();
                        let online_time = p["onlineTime"].as_i64().map(|ms| ms.to_string());

                        sqlx::query(
                            r#"INSERT INTO dxm_ozon_listings (
                                ozon_product_id, dxm_shop_id, offer_id, sku, name, main_image,
                                rating, sale_num_7, sale_num_14, sale_num_30, online_time,
                                raw_json, updated_at
                               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                               ON CONFLICT(ozon_product_id) DO UPDATE SET
                                offer_id = excluded.offer_id,
                                sku = excluded.sku,
                                name = excluded.name,
                                main_image = excluded.main_image,
                                rating = excluded.rating,
                                sale_num_7 = excluded.sale_num_7,
                                sale_num_14 = excluded.sale_num_14,
                                sale_num_30 = excluded.sale_num_30,
                                raw_json = excluded.raw_json,
                                updated_at = excluded.updated_at"#,
                        )
                        .bind(pid)
                        .bind(shop_id)
                        .bind(offer_id)
                        .bind(sku)
                        .bind(name)
                        .bind(img)
                        .bind(rating)
                        .bind(s7)
                        .bind(s14)
                        .bind(s30)
                        .bind(online_time)
                        .bind(p.to_string())
                        .bind(&now_str)
                        .execute(db.pool())
                        .await?;
                        report.ozon_listings_synced += 1;
                    }
                    let total = data["total"].as_i64().unwrap_or(0);
                    if (oz_page as i64 * 300) >= total {
                        self.record_sync_ok(db, "ozon_listings", &today.to_string())
                            .await?;
                        break;
                    }
                    oz_page += 1;
                }
                Err(e) => {
                    self.record_sync_err(db, "ozon_listings", &e.to_string())
                        .await?;
                    report.errors.push(format!("ozon_listings: {e}"));
                    break;
                }
            }
        }

        // 6. Sync SKU daily sales & listing sales (30-day chunking, 180-day backfill on initial sync)
        let sales_start = self
            .get_last_synced_date(db, "sku_sales")
            .await?
            .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
            .map(|d| d - Duration::days(2))
            .unwrap_or_else(|| today - Duration::days(180));

        for (c_start, c_end) in chunk_date_range(sales_start, today, 30) {
            let s_str = c_start.format("%Y-%m-%d").to_string();
            let e_str = c_end.format("%Y-%m-%d").to_string();
            let mut p = 1;
            while p <= max_pages_per_endpoint {
                match self
                    .list_sku_sales(&s_str, &e_str, "orderTime", None, p, 100)
                    .await
                {
                    Ok(data) => {
                        let list = data["list"].as_array().cloned().unwrap_or_default();
                        for row in &list {
                            let sku = row["sku"].as_str().unwrap_or("");
                            let date = row["dateTitle"].as_str().unwrap_or("");
                            if sku.is_empty() || date.is_empty() {
                                continue;
                            }
                            let sales_cnt = row["saleCount"]
                                .as_i64()
                                .or_else(|| row["salesCount"].as_i64())
                                .unwrap_or(0);
                            let sales_amt = row["saleAmount"]
                                .as_f64()
                                .or_else(|| row["salesAmount"].as_f64())
                                .unwrap_or(0.0);
                            let cancel_cnt = row["cancelSaleCount"].as_i64().unwrap_or(0);
                            let refund_cnt = row["refundSaleCount"]
                                .as_i64()
                                .or_else(|| row["refundOrderCount"].as_i64())
                                .unwrap_or(0);
                            sqlx::query(
                                r#"INSERT INTO dxm_sales_daily (sku_code, sale_date, sales_count, sales_amount, cancel_count, refund_count, raw_json)
                                   VALUES (?, ?, ?, ?, ?, ?, ?)
                                   ON CONFLICT(sku_code, sale_date) DO UPDATE SET
                                     sales_count = excluded.sales_count,
                                     sales_amount = excluded.sales_amount,
                                     cancel_count = excluded.cancel_count,
                                     refund_count = excluded.refund_count,
                                     raw_json = excluded.raw_json"#,
                            )
                            .bind(sku)
                            .bind(date)
                            .bind(sales_cnt)
                            .bind(sales_amt)
                            .bind(cancel_cnt)
                            .bind(refund_cnt)
                            .bind(row.to_string())
                            .execute(db.pool())
                            .await?;
                            report.sales_rows_synced += 1;
                        }
                        if !data["hasNext"].as_bool().unwrap_or(false) {
                            break;
                        }
                        p += 1;
                    }
                    Err(e) => {
                        report.errors.push(format!("sku_sales {s_str}..{e_str}: {e}"));
                        break;
                    }
                }
            }

            // Listing sales statistics (captures publishTime, firstOrderTime, refundRate)
            if let Ok(ls_data) = self
                .list_sales_statistics(&s_str, &e_str, "businessTime", None, 1, 100)
                .await
            {
                if let Some(list) = ls_data["list"].as_array() {
                    for row in list {
                        if let Some(pid) = row["productId"].as_str() {
                            let _ = sqlx::query(
                                r#"UPDATE dxm_ozon_listings SET
                                     publish_time = COALESCE(?, publish_time),
                                     first_order_time = COALESCE(?, first_order_time),
                                     refund_rate_pct = COALESCE(?, refund_rate_pct),
                                     updated_at = ?
                                   WHERE ozon_product_id = ?"#,
                            )
                            .bind(row["publishTime"].as_str())
                            .bind(row["firstOrderTime"].as_str())
                            .bind(row["refundRate"].as_f64())
                            .bind(&now_str)
                            .bind(pid)
                            .execute(db.pool())
                            .await;
                        }
                    }
                }
            }
        }
        self.record_sync_ok(db, "sku_sales", &today.to_string())
            .await?;

        // 7. Sync Ozon settlement fees (30-day chunking, pageSize <= 50)
        let fee_start = self
            .get_last_synced_date(db, "ozon_fees")
            .await?
            .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
            .map(|d| d - Duration::days(2))
            .unwrap_or_else(|| today - Duration::days(30));

        for (c_start, c_end) in chunk_date_range(fee_start, today, 30) {
            let s_str = c_start.format("%Y-%m-%d").to_string();
            let e_str = c_end.format("%Y-%m-%d").to_string();
            let mut p = 1;
            while p <= max_pages_per_endpoint {
                match self
                    .list_ozon_settlements(&s_str, &e_str, None, p, 50)
                    .await
                {
                    Ok(data) => {
                        let list = data["list"].as_array().cloned().unwrap_or_default();
                        for row in &list {
                            let order_id = row["orderId"].as_str().unwrap_or("");
                            let fee_name = row["feeName"].as_str().unwrap_or("");
                            if order_id.is_empty() || fee_name.is_empty() {
                                continue;
                            }
                            sqlx::query(
                                r#"INSERT INTO dxm_fees (order_id, fee_name, fee_amount, currency, settlement_time, raw_json)
                                   VALUES (?, ?, ?, ?, ?, ?)
                                   ON CONFLICT(order_id, fee_name) DO UPDATE SET
                                     fee_amount = excluded.fee_amount,
                                     settlement_time = excluded.settlement_time,
                                     raw_json = excluded.raw_json"#,
                            )
                            .bind(order_id)
                            .bind(fee_name)
                            .bind(row["feeAmount"].as_f64().unwrap_or(0.0))
                            .bind(row["currency"].as_str())
                            .bind(row["settlementTime"].as_str())
                            .bind(row.to_string())
                            .execute(db.pool())
                            .await?;
                            report.fee_rows_synced += 1;
                        }
                        if !data["hasNext"].as_bool().unwrap_or(false) {
                            break;
                        }
                        p += 1;
                    }
                    Err(e) => {
                        report.errors.push(format!("ozon_fees {s_str}..{e_str}: {e}"));
                        break;
                    }
                }
            }
        }
        self.record_sync_ok(db, "ozon_fees", &today.to_string())
            .await?;

        // 8. Sync Ozon CPC Ads indicators
        let ad_start = (today - Duration::days(30)).format("%Y-%m-%d").to_string();
        let ad_end = today.format("%Y-%m-%d").to_string();
        let shop_slice = if ozon_shop_ids.is_empty() {
            None
        } else {
            Some(ozon_shop_ids.as_slice())
        };
        match self
            .list_ozon_ad_indicators(&ad_start, &ad_end, shop_slice, 1, 200)
            .await
        {
            Ok(data) => {
                let items = data["items"].as_array().cloned().unwrap_or_default();
                for row in &items {
                    let cid = row["campaignId"]
                        .as_str()
                        .map(|s| s.to_string())
                        .or_else(|| row["campaignId"].as_i64().map(|n| n.to_string()))
                        .unwrap_or_default();
                    let date = row["reportDate"]
                        .as_i64()
                        .and_then(chrono::DateTime::from_timestamp_millis)
                        .map(|dt| dt.format("%Y-%m-%d").to_string())
                        .unwrap_or_else(|| ad_end.clone());
                    if cid.is_empty() {
                        continue;
                    }
                    sqlx::query(
                        r#"INSERT INTO dxm_ads_daily (campaign_id, stat_date, money_spent, clicks, ctr, orders, orders_money, drr, raw_json)
                           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                           ON CONFLICT(campaign_id, stat_date) DO UPDATE SET
                             money_spent = excluded.money_spent,
                             clicks = excluded.clicks,
                             ctr = excluded.ctr,
                             orders = excluded.orders,
                             orders_money = excluded.orders_money,
                             drr = excluded.drr,
                             raw_json = excluded.raw_json"#,
                    )
                    .bind(&cid)
                    .bind(&date)
                    .bind(row["moneySpent"].as_f64().unwrap_or(0.0))
                    .bind(row["clicks"].as_i64().unwrap_or(0))
                    .bind(row["ctr"].as_f64())
                    .bind(row["orders"].as_i64().unwrap_or(0))
                    .bind(row["ordersMoney"].as_f64().unwrap_or(0.0))
                    .bind(row["drr"].as_f64())
                    .bind(row.to_string())
                    .execute(db.pool())
                    .await?;
                    report.ad_rows_synced += 1;
                }
                self.record_sync_ok(db, "ozon_ads", &today.to_string())
                    .await?;
            }
            Err(e) => {
                self.record_sync_err(db, "ozon_ads", &e.to_string()).await?;
                report.errors.push(format!("ozon_ads: {e}"));
            }
        }

        Ok(report)
    }

    async fn get_last_synced_date(&self, db: &Database, endpoint: &str) -> CoreResult<Option<String>> {
        let row: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT last_synced_date FROM dxm_sync_state WHERE endpoint = ?",
        )
        .bind(endpoint)
        .fetch_optional(db.pool())
        .await?;
        Ok(row.and_then(|r| r.0))
    }

    async fn record_sync_ok(&self, db: &Database, endpoint: &str, date_str: &str) -> CoreResult<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO dxm_sync_state (endpoint, last_synced_date, last_success_at, last_error, consecutive_failures)
               VALUES (?, ?, ?, NULL, 0)
               ON CONFLICT(endpoint) DO UPDATE SET
                 last_synced_date = excluded.last_synced_date,
                 last_success_at = excluded.last_success_at,
                 last_error = NULL,
                 consecutive_failures = 0"#,
        )
        .bind(endpoint)
        .bind(date_str)
        .bind(&now)
        .execute(db.pool())
        .await?;
        Ok(())
    }

    async fn record_sync_err(&self, db: &Database, endpoint: &str, err: &str) -> CoreResult<()> {
        sqlx::query(
            r#"INSERT INTO dxm_sync_state (endpoint, last_error, consecutive_failures)
               VALUES (?, ?, 1)
               ON CONFLICT(endpoint) DO UPDATE SET
                 last_error = excluded.last_error,
                 consecutive_failures = dxm_sync_state.consecutive_failures + 1"#,
        )
        .bind(endpoint)
        .bind(err)
        .execute(db.pool())
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn test_dxm_sign_format_and_determinism() {
        let s1 = compute_dxm_sign("10000", "secret123", "15839876400", "/v1/createOrder", "1aa34")
            .unwrap();
        let s2 = compute_dxm_sign(
            "10000",
            "secret123",
            "15839876400",
            "/v1/createOrder?ignored=1",
            "1aa34",
        )
        .unwrap();
        assert_eq!(s1, s2);
        assert!(s1.starts_with("1aa34"));
        assert!(s1.ends_with("=="));
        // 64 hex chars base64url-nopad encoded = 86 chars + 5 prefix + 2 suffix = 93 chars
        assert_eq!(s1.len(), 93);
    }

    #[test]
    fn test_chunk_date_range_180_days() {
        let start = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let chunks = chunk_date_range(start, end, 30);
        assert_eq!(chunks.len(), 7);
        for (a, b) in &chunks {
            assert!((*b - *a).num_days() < 30);
        }
        assert_eq!(chunks.first().unwrap().0, start);
        assert_eq!(chunks.last().unwrap().1, end);
    }

    #[tokio::test]
    async fn test_token_expired_auto_refresh_and_retry() {
        let server = MockServer::start().await;

        // First call with old token fails with token_expired
        Mock::given(method("POST"))
            .and(path("/v1/shop/all"))
            .and(header("accessToken", "old_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": -1,
                "data": null,
                "msg": "token expired",
                "msgCode": "token_expired"
            })))
            .mount(&server)
            .await;

        // Refresh endpoint returns new token
        Mock::given(method("POST"))
            .and(path("/oauth2/refresh_token.htm"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "accessToken": "new_token",
                "expiresIn": 2592000,
                "refreshToken": "ref_2"
            })))
            .mount(&server)
            .await;

        // Retry with new token succeeds
        Mock::given(method("POST"))
            .and(path("/v1/shop/all"))
            .and(header("accessToken", "new_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": 0,
                "data": [{"dxmShopId": "99", "dxmShopName": "Ozon Main", "platform": "OZON", "authStatus": 1}],
                "msg": "Successful",
                "msgCode": null
            })))
            .mount(&server)
            .await;

        let cred = DianxiaomiCredential {
            app_id: "app1".to_string(),
            app_secret: "sec1".to_string(),
            access_token: "old_token".to_string(),
            refresh_token: "ref_1".to_string(),
            access_token_expires_at: None,
            refresh_token_expires_at: None,
        };
        let client = DianxiaomiClient::with_endpoints(cred, server.uri(), server.uri(), 0);
        let shops = client.list_shops(Some("OZON"), Some(1)).await.unwrap();
        assert_eq!(shops.len(), 1);
        assert_eq!(client.current_credential().await.access_token, "new_token");
    }
}
