mod assistants;
mod research_batch;

use crate::integrations::Assistant;
use crate::credentials::{
    mask_secret, DianxiaomiCredential, GoogleDriveCredential, SecretStore, SeerfarCredential,
    KEY_DIANXIAOMI, KEY_GOOGLE_DRIVE, KEY_SEERFAR,
};
use crate::db::Database;
use crate::economics::calculate_purchase_ceiling;
use crate::error::{CoreError, CoreResult};
use crate::html_export::write_run_html_report;
use crate::images::ImageCache;
use crate::models::*;
use chrono::{Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Row, Sqlite};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AppEvent {
    RecommendationsUpdated {
        run_date: String,
        count: usize,
    },
    ResearchTaskUpdated {
        task_id: String,
        product_key: String,
        status: String,
        progress_pct: i64,
    },
    ResearchReportSubmitted {
        report_id: String,
        product_key: String,
        version: i64,
    },
    CredentialAccessed {
        system: String,
        caller: String,
    },
    McpToolCalled {
        tool_name: String,
        caller: String,
        result: String,
        ts: String,
    },
    RunStatusReported {
        run_type: String,
        run_date: String,
        status: String,
        message: Option<String>,
    },
    GoogleDriveConnected {
        email: Option<String>,
    },
    DeviceLockChanged,
}

#[derive(Clone)]
pub struct AppService {
    session: crate::session::Session,
    desktop_run: String,
    db: Database,
    secrets: Arc<dyn SecretStore>,
    images: Option<ImageCache>,
    events: broadcast::Sender<AppEvent>,
    assistant_gate: Arc<tokio::sync::RwLock<()>>,
    read_only_lock: Arc<RwLock<Option<DeviceLockInfo>>>,
}

impl AppService {
    pub fn new(
        db: Database,
        secrets: Arc<dyn SecretStore>,
        images: Option<ImageCache>,
        session: crate::session::Session,
    ) -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            session,
            desktop_run: Uuid::new_v4().to_string(),
            db,
            secrets,
            images,
            events,
            assistant_gate: Arc::default(),
            read_only_lock: Arc::new(RwLock::new(None)),
        }
    }

    pub fn db(&self) -> &Database {
        &self.db
    }

    pub fn session(&self) -> &crate::session::Session {
        &self.session
    }

    pub fn images(&self) -> Option<&ImageCache> {
        self.images.as_ref()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.events.subscribe()
    }

    pub fn emit(&self, ev: AppEvent) {
        if self.session.active() {
            let _ = self.events.send(ev);
        }
    }

    pub fn set_read_only_lock(&self, lock: Option<DeviceLockInfo>) {
        if let Ok(mut g) = self.read_only_lock.write() {
            let changed = g.as_ref().map(|info| &info.device_id)
                != lock.as_ref().map(|info| &info.device_id);
            *g = lock;
            drop(g);
            if changed {
                self.emit(AppEvent::DeviceLockChanged);
            }
        }
    }

    pub fn get_read_only_lock(&self) -> Option<DeviceLockInfo> {
        self.read_only_lock.read().ok().and_then(|g| g.clone())
    }

    pub fn drive_unverified(&self) -> bool {
        self.get_read_only_lock().is_some_and(|l| l.is_other_device && l.device_id.is_empty())
    }

    pub fn ensure_writable(&self) -> CoreResult<()> {
        self.session.check()?;
        if let Some(lock) = self.get_read_only_lock() {
            if lock.is_other_device {
                return Err(CoreError::ReadOnly(format!(
                    "Another device ({}) holds the active Drive lock; take over before writing.",
                    lock.hostname
                )));
            }
        }
        Ok(())
    }

    // ============================================================
    // Audit & Heartbeat helpers
    // ============================================================

    pub async fn log_audit(
        &self,
        caller: &str,
        tool_name: &str,
        target: Option<&str>,
        result: &str,
        detail: Option<&str>,
    ) -> CoreResult<()> {
        self.session.check()?;
        let ts = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO audit_log (ts, caller, tool_name, target, result, detail) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&ts)
        .bind(caller)
        .bind(tool_name)
        .bind(target)
        .bind(result)
        .bind(detail)
        .execute(self.db.pool())
        .await?;

        self.emit(AppEvent::McpToolCalled {
            tool_name: tool_name.to_string(),
            caller: caller.to_string(),
            result: result.to_string(),
            ts,
        });
        Ok(())
    }

    async fn record_cron_heartbeat(
        &self,
        caller: &str,
        job_type: &str,
        tool: &str,
        status: &str,
        message: Option<&str>,
    ) -> CoreResult<()> {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO cron_heartbeats (job_type, last_seen_at, last_tool, last_status, last_message)
               VALUES (?, ?, ?, ?, ?)
               ON CONFLICT(job_type) DO UPDATE SET
                 last_seen_at = excluded.last_seen_at,
                 last_tool = excluded.last_tool,
                 last_status = excluded.last_status,
                 last_message = excluded.last_message"#,
        )
        .bind(assistants::heartbeat_key(Assistant::from_caller(caller).unwrap_or_default(), job_type))
        .bind(&now)
        .bind(tool)
        .bind(status)
        .bind(message)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn list_audit_log(
        &self,
        tool_filter: Option<&str>,
        limit: i64,
    ) -> CoreResult<Vec<AuditLogEntry>> {
        self.session.check()?;
        let rows = if let Some(tf) = tool_filter {
            sqlx::query(
                "SELECT id, ts, caller, tool_name, target, result, detail FROM audit_log WHERE tool_name = ? ORDER BY id DESC LIMIT ?",
            )
            .bind(tf)
            .bind(limit.clamp(1, 500))
            .fetch_all(self.db.pool())
            .await?
        } else {
            sqlx::query(
                "SELECT id, ts, caller, tool_name, target, result, detail FROM audit_log ORDER BY id DESC LIMIT ?",
            )
            .bind(limit.clamp(1, 500))
            .fetch_all(self.db.pool())
            .await?
        };

        Ok(rows
            .into_iter()
            .map(|r| AuditLogEntry {
                id: r.get("id"),
                ts: r.get("ts"),
                caller: r.get("caller"),
                tool_name: r.get("tool_name"),
                target: r.get("target"),
                result: r.get("result"),
                detail: r.get("detail"),
            })
            .collect())
    }

    // ============================================================
    // Settings (F9)
    // ============================================================

    pub async fn get_settings(&self) -> CoreResult<AppSettings> {
        self.session.check()?;
        let row: Option<(String,)> =
            sqlx::query_as("SELECT value_json FROM settings WHERE key = 'app_settings'")
                .fetch_optional(self.db.pool())
                .await?;
        match row {
            Some((raw,)) => Ok(serde_json::from_str(&raw).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub async fn update_settings(&self, mut settings: AppSettings) -> CoreResult<AppSettings> {
        self.ensure_writable()?;
        settings.rec_count = settings.rec_count.clamp(5, 100);
        settings.pass_cooldown_days = settings.pass_cooldown_days.clamp(1, 365);
        settings.watch_remind_days = settings.watch_remind_days.clamp(1, 90);
        settings.insight_interval_days = settings.insight_interval_days.clamp(1, 90);
        settings.max_running = settings.max_running.clamp(1, 5);
        settings.target_categories =
            crate::category_scope::sanitize_target_categories(settings.target_categories);
        settings.custom_preferences =
            crate::category_scope::sanitize_custom_preferences(&settings.custom_preferences);
        settings.economics.updated_at = Utc::now().format("%Y-%m-%d").to_string();

        let now = Utc::now().to_rfc3339();
        let raw = serde_json::to_string(&settings)?;
        sqlx::query(
            r#"INSERT INTO settings (key, value_json, updated_at) VALUES ('app_settings', ?, ?)
               ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at"#,
        )
        .bind(&raw)
        .bind(&now)
        .execute(self.db.pool())
        .await?;
        Ok(settings)
    }

    // ============================================================
    // Credentials (F7) - Plaintext ONLY in SecretStore, never in SQLite
    // ============================================================

    pub async fn save_seerfar_credential(&self, mut cred: SeerfarCredential) -> CoreResult<()> {
        self.ensure_writable()?;
        cred.sanitize();
        if cred.username.is_empty() || cred.password.trim().is_empty() {
            return Err(CoreError::Validation(
                "Seerfar username and password are required".to_string(),
            ));
        }
        let hint = mask_secret(&cred.username);
        self.save_secret(KEY_SEERFAR, serde_json::to_string(&cred)?).await?;
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO credentials_meta (system, configured, masked_hint, password_updated_at, updated_at)
               VALUES ('seerfar', 1, ?, ?, ?)
               ON CONFLICT(system) DO UPDATE SET
                 configured = 1,
                 masked_hint = excluded.masked_hint,
                 password_updated_at = excluded.password_updated_at,
                 updated_at = excluded.updated_at"#,
        )
        .bind(&hint)
        .bind(&now)
        .bind(&now)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn save_dianxiaomi_credential(&self, mut cred: DianxiaomiCredential) -> CoreResult<()> {
        self.ensure_writable()?;
        cred.sanitize();
        if cred.app_id.is_empty()
            || cred.app_secret.is_empty()
            || cred.access_token.is_empty()
        {
            return Err(CoreError::Validation(
                "Dianxiaomi appId, appSecret, and accessToken are required".to_string(),
            ));
        }
        let now = Utc::now();
        if cred.access_token_expires_at.is_none() {
            cred.access_token_expires_at = Some((now + Duration::days(30)).to_rfc3339());
        }
        if cred.refresh_token_expires_at.is_none() && !cred.refresh_token.is_empty() {
            cred.refresh_token_expires_at = Some((now + Duration::days(365)).to_rfc3339());
        }
        let hint = mask_secret(&cred.app_id);
        self.save_secret(KEY_DIANXIAOMI, serde_json::to_string(&cred)?).await?;
        let now_s = now.to_rfc3339();
        sqlx::query(
            r#"INSERT INTO credentials_meta (system, configured, masked_hint, token_expires_at, refresh_token_expires_at, updated_at)
               VALUES ('dianxiaomi', 1, ?, ?, ?, ?)
               ON CONFLICT(system) DO UPDATE SET
                 configured = 1,
                 masked_hint = excluded.masked_hint,
                 token_expires_at = excluded.token_expires_at,
                 refresh_token_expires_at = excluded.refresh_token_expires_at,
                 updated_at = excluded.updated_at"#,
        )
        .bind(&hint)
        .bind(&cred.access_token_expires_at)
        .bind(&cred.refresh_token_expires_at)
        .bind(&now_s)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn save_google_drive_credential(&self, cred: GoogleDriveCredential) -> CoreResult<()> {
        // Reauthorization can repair an expired Drive grant. Do not modify
        // the business database until the device lock can be checked again.
        if self.drive_unverified() {
            return self.save_secret(KEY_GOOGLE_DRIVE, serde_json::to_string(&cred)?).await;
        }
        self.ensure_writable()?;
        let hint = cred
            .account_email
            .as_deref()
            .map(mask_secret)
            .unwrap_or_else(|| mask_secret(&cred.client_id));
        self.save_secret(KEY_GOOGLE_DRIVE, serde_json::to_string(&cred)?).await?;
        let now_s = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO credentials_meta (system, configured, masked_hint, token_expires_at, updated_at)
               VALUES ('google_drive', 1, ?, ?, ?)
               ON CONFLICT(system) DO UPDATE SET
                 configured = 1,
                 masked_hint = excluded.masked_hint,
                 token_expires_at = excluded.token_expires_at,
                 updated_at = excluded.updated_at"#,
        )
        .bind(&hint)
        .bind(&cred.expires_at)
        .bind(&now_s)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    async fn save_secret(&self, key: &'static str, encoded: String) -> CoreResult<()> {
        let vault = self.secrets.clone();
        self.session.blocking(move || vault.set_secret(key, &encoded)).await?;
        self.session.check()
    }

    async fn load_secret(&self, key: &'static str) -> CoreResult<Option<String>> {
        let vault = self.secrets.clone();
        self.session.blocking(move || vault.get_secret(key)).await
    }

    pub async fn load_dianxiaomi_credential(&self) -> CoreResult<Option<DianxiaomiCredential>> {
        match self.load_secret(KEY_DIANXIAOMI).await? {
            Some(raw) => Ok(Some(
                serde_json::from_str::<DianxiaomiCredential>(&raw)?.sanitized(),
            )),
            None => Ok(None),
        }
    }

    pub async fn load_google_drive_credential(&self) -> CoreResult<Option<GoogleDriveCredential>> {
        match self.load_secret(KEY_GOOGLE_DRIVE).await? {
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            None => Ok(None),
        }
    }

    pub async fn delete_credential(&self, system: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let key = match system {
            "seerfar" => KEY_SEERFAR,
            "dianxiaomi" => KEY_DIANXIAOMI,
            "google_drive" => KEY_GOOGLE_DRIVE,
            _ => return Err(CoreError::Validation(format!("Unknown system: {system}"))),
        };
        let vault = self.secrets.clone();
        self.session.blocking(move || vault.delete_secret(key)).await?;
        self.session.check()?;
        sqlx::query("DELETE FROM credentials_meta WHERE system = ?")
            .bind(system)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    pub async fn list_credential_statuses(&self) -> CoreResult<Vec<CredentialStatusItem>> {
        self.session.check()?;
        let rows = sqlx::query(
            "SELECT system, configured, masked_hint, token_expires_at, refresh_token_expires_at, password_updated_at, updated_at FROM credentials_meta",
        )
        .fetch_all(self.db.pool())
        .await?;

        let mut map: HashMap<String, CredentialStatusItem> = HashMap::new();
        let now = Utc::now();

        for r in rows {
            let sys: String = r.get("system");
            let pwd_upd: Option<String> = r.get("password_updated_at");
            let ref_exp: Option<String> = r.get("refresh_token_expires_at");
            let tok_exp: Option<String> = r.get("token_expires_at");

            let password_rotation_due = pwd_upd
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| (now - dt.with_timezone(&Utc)).num_days() >= 90)
                .unwrap_or(false);

            let token_expiring_soon = ref_exp
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| (dt.with_timezone(&Utc) - now).num_days() <= 14)
                .unwrap_or(false)
                || tok_exp
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| (dt.with_timezone(&Utc) - now).num_days() <= 3)
                    .unwrap_or(false);

            map.insert(
                sys.clone(),
                CredentialStatusItem {
                    system: sys,
                    configured: r.get::<i64, _>("configured") != 0,
                    masked_hint: r.get("masked_hint"),
                    token_expires_at: tok_exp,
                    refresh_token_expires_at: ref_exp,
                    password_updated_at: pwd_upd,
                    password_rotation_due,
                    token_expiring_soon,
                    updated_at: r.get("updated_at"),
                },
            );
        }

        // A restored database carries hints, never proof of a connection on this device.
        let store = self.secrets.clone();
        let hints = self.session.blocking(move || {
            let mut hints = HashMap::new();
            if let Some(raw) = store.get_secret(KEY_SEERFAR)? {
                if let Ok(c) = serde_json::from_str::<SeerfarCredential>(&raw) {
                    hints.insert("seerfar", mask_secret(&c.username));
                }
            }
            if let Some(raw) = store.get_secret(KEY_DIANXIAOMI)? {
                if let Ok(c) = serde_json::from_str::<DianxiaomiCredential>(&raw) {
                    hints.insert("dianxiaomi", mask_secret(&c.sanitized().app_id));
                }
            }
            if let Some(raw) = store.get_secret(KEY_GOOGLE_DRIVE)? {
                if let Ok(c) = serde_json::from_str::<GoogleDriveCredential>(&raw) {
                    hints.insert("google_drive", mask_secret(c.account_email.as_deref().unwrap_or(&c.client_id)));
                }
            }
            Ok(hints)
        }).await?;
        let mut out = Vec::new();
        for sys in ["seerfar", "dianxiaomi", "google_drive"] {
            let hint = hints.get(sys);
            let mut status = map.remove(sys).filter(|item| hint.is_some() && item.masked_hint.as_ref() == hint).unwrap_or(CredentialStatusItem {
                system: sys.to_string(),
                configured: false,
                masked_hint: None,
                token_expires_at: None,
                refresh_token_expires_at: None,
                password_updated_at: None,
                password_rotation_due: false,
                token_expiring_soon: false,
                updated_at: None,
            });
            status.configured = hint.is_some();
            status.masked_hint = hint.cloned();
            out.push(status);
        }
        Ok(out)
    }

    // ============================================================
    // MCP Tool 1: ping
    // ============================================================

    pub async fn ping(&self, caller: &str) -> CoreResult<PingResponse> {
        self.session.check()?;
        let _one: (i64,) = sqlx::query_as("SELECT 1").fetch_one(self.db.pool()).await?;
        let _ = self.log_audit(caller, "ping", None, "ok", None).await;
        Ok(PingResponse {
            ok: true,
            client_version: CLIENT_VERSION.to_string(),
            db: "ok".to_string(),
        })
    }

    // ============================================================
    // MCP Tool 2: get_run_context
    // ============================================================

    pub async fn get_run_context(&self, purpose: &str, caller: &str) -> CoreResult<RunContextResponse> {
        self.session.check()?;
        if purpose != "daily" && purpose != "research" {
            return Err(CoreError::Validation(
                "purpose must be 'daily' or 'research'".to_string(),
            ));
        }

        let settings = self.get_settings().await?;
        let prefs = self.assistant_preferences().await?;
        let timezone = prefs.schedules.get(&prefs.active)
            .map(|cfg| cfg.timezone.clone())
            .unwrap_or(settings.timezone);
        let today = assistants::selection_date(Utc::now(), &timezone)?;
        let run_date = today.format("%Y-%m-%d").to_string();

        // Build exclude list from latest active decision per product + open research tasks + developed pool
        let mut exclude = Vec::new();
        let mut watch_products: Vec<(String, String)> = Vec::new();
        let latest_decisions = self.fetch_latest_active_decisions().await?;

        for (pkey, action, reason_code, decided_at, sales_at_dec) in &latest_decisions {
            match action.as_str() {
                "pass" => {
                    exclude.push(ExcludeEntry {
                        product_key: pkey.clone(),
                        reason: "passed".to_string(),
                        reason_code: reason_code.clone(),
                        decided_at: decided_at.clone(),
                        sales_30d_at_decision: *sales_at_dec,
                    });
                }
                "candidate" => {
                    exclude.push(ExcludeEntry {
                        product_key: pkey.clone(),
                        reason: "candidate".to_string(),
                        reason_code: None,
                        decided_at: decided_at.clone(),
                        sales_30d_at_decision: *sales_at_dec,
                    });
                }
                "watch" => {
                    watch_products.push((pkey.clone(), decided_at.clone()));
                }
                _ => {}
            }
        }

        // Also add developed_products & open research_tasks
        let dev_rows = sqlx::query("SELECT product_key, stage, updated_at FROM developed_products")
            .fetch_all(self.db.pool())
            .await?;
        let existing_keys: HashSet<String> = exclude.iter().map(|e| e.product_key.clone()).collect();
        for r in dev_rows {
            let pkey: String = r.get("product_key");
            if !existing_keys.contains(&pkey) {
                let stage: String = r.get("stage");
                let reason = if stage == "developed" || stage == "listed" {
                    "developed"
                } else {
                    "candidate"
                };
                exclude.push(ExcludeEntry {
                    product_key: pkey,
                    reason: reason.to_string(),
                    reason_code: None,
                    decided_at: r.get("updated_at"),
                    sales_30d_at_decision: None,
                });
            }
        }

        let open_research_rows = sqlx::query(
            "SELECT product_key, created_at FROM research_tasks WHERE status IN ('queued', 'running')",
        )
        .fetch_all(self.db.pool())
        .await?;
        for r in open_research_rows {
            exclude.push(ExcludeEntry {
                product_key: r.get("product_key"),
                reason: "in_research".to_string(),
                reason_code: None,
                decided_at: r.get("created_at"),
                sales_30d_at_decision: None,
            });
        }

        // Active exclude keywords
        let kw_rows = sqlx::query(
            "SELECT keyword_ru, reason, until_date FROM exclude_keywords WHERE until_date >= ?",
        )
        .bind(&run_date)
        .fetch_all(self.db.pool())
        .await?;
        let exclude_keywords: Vec<ExcludeKeywordEntry> = kw_rows
            .into_iter()
            .map(|r| ExcludeKeywordEntry {
                ru: r.get("keyword_ru"),
                reason: r.get("reason"),
                until: r.get("until_date"),
            })
            .collect();

        // Watchlist with latest snapshot
        let mut watchlist = Vec::new();
        for (pkey, added_at) in watch_products {
            if let Some(prod) = sqlx::query("SELECT sku, title_ru FROM products WHERE product_key = ?")
                .bind(&pkey)
                .fetch_optional(self.db.pool())
                .await?
            {
                let snap = sqlx::query(
                    "SELECT snapshot_date, price_rub, sales_30d, rating, reviews, sellers FROM product_snapshots WHERE product_key = ? ORDER BY snapshot_date DESC LIMIT 1",
                )
                .bind(&pkey)
                .fetch_optional(self.db.pool())
                .await?
                .map(|s| SnapshotBrief {
                    date: s.get("snapshot_date"),
                    price_rub: s.get("price_rub"),
                    sales_30d: s.get("sales_30d"),
                    rating: s.get("rating"),
                    reviews: s.get("reviews"),
                    sellers: s.get("sellers"),
                });

                watchlist.push(WatchlistContextItem {
                    product_key: pkey,
                    sku: prod.get("sku"),
                    title_ru: prod.get("title_ru"),
                    added_at,
                    last_snapshot: snap,
                });
            }
        }

        // Already selling on Ozon (from Dianxiaomi mirror)
        let selling_rows = sqlx::query(
            "SELECT ozon_product_id, sku, name, category FROM dxm_ozon_listings LIMIT 2000",
        )
        .fetch_all(self.db.pool())
        .await?;
        let already_selling: Vec<AlreadySellingItem> = selling_rows
            .into_iter()
            .map(|r| AlreadySellingItem {
                ozon_product_id: r.get("ozon_product_id"),
                sku: r.get("sku"),
                name: r.get::<Option<String>, _>("name").unwrap_or_default(),
                category: r.get("category"),
            })
            .collect();

        let calibration = self.get_calibration().await?;
        let feedback = self.get_feedback_summary().await?;

        // Configurable market insight cycle: due if no previous insight exists or
        // elapsed days since last saved insight >= configured insight_interval_days.
        let insight_interval_days = settings.insight_interval_days.clamp(1, 90);
        let last_insight_date: (Option<String>,) = sqlx::query_as(
            "SELECT MAX(run_date) FROM rec_runs WHERE insight_json IS NOT NULL AND run_date <= ?",
        )
        .bind(&run_date)
        .fetch_one(self.db.pool())
        .await?;
        let insight_due = match last_insight_date.0.as_deref() {
            None => true,
            Some(last_str) => match NaiveDate::parse_from_str(last_str, "%Y-%m-%d") {
                Ok(last_date) => (today - last_date).num_days() >= insight_interval_days,
                Err(_) => true,
            },
        };

        let _ = self
            .log_audit(caller, "get_run_context", Some(purpose), "ok", None)
            .await;

        Ok(RunContextResponse {
            run_date,
            timezone,
            settings: ContextSettings {
                rec_count: settings.rec_count,
                pass_cooldown_days: settings.pass_cooldown_days,
                resurface_sales_growth_pct: settings.resurface_sales_growth_pct,
                watch_remind_days: settings.watch_remind_days,
                insight_interval_days,
                max_running: settings.max_running,
                category_scope_enabled: settings.category_scope_enabled,
                target_categories: settings.target_categories,
                custom_preferences: settings.custom_preferences,
            },
            exclude,
            exclude_keywords,
            watchlist,
            already_selling,
            economics: settings.economics,
            calibration,
            feedback,
            insight_due,
        })
    }

    // ============================================================
    // MCP Tool 3: get_credential (strictly allowlisted to "seerfar")
    // ============================================================

    pub async fn get_credential_for_mcp(
        &self,
        system: &str,
        caller: &str,
    ) -> CoreResult<CredentialResponse> {
        self.session.check()?;
        // Section 8.1: ONLY Seerfar may ever be dispatched to Agent!
        if system != "seerfar" {
            let _ = self
                .log_audit(
                    caller,
                    "get_credential",
                    Some(system),
                    "denied",
                    Some("System not in MCP credential allowlist"),
                )
                .await;
            return Err(CoreError::Unauthorized(format!(
                "Credential dispatch for '{system}' is strictly prohibited"
            )));
        }

        let raw = self.load_secret(KEY_SEERFAR).await?.ok_or_else(|| {
            CoreError::NotFound("Seerfar credential is not configured in keychain".to_string())
        })?;
        let cred: SeerfarCredential = serde_json::from_str(&raw)?;

        self.log_audit(
            caller,
            "get_credential",
            Some("seerfar"),
            "ok",
            Some("Dispatched Seerfar credential to Agent (secret redacted)"),
        )
        .await?;

        self.emit(AppEvent::CredentialAccessed {
            system: "seerfar".to_string(),
            caller: caller.to_string(),
        });

        self.session.check()?;
        Ok(CredentialResponse {
            username: cred.username,
            password: cred.password,
        })
    }

    // ============================================================
    // MCP Tools 4 & 5: acquire_session_lock / release_session_lock
    // ============================================================

    pub async fn acquire_session_lock(
        &self,
        system: &str,
        holder: &str,
        ttl_seconds: i64,
        caller: &str,
    ) -> CoreResult<SessionLockResponse> {
        self.ensure_writable()?;
        if system != "seerfar" {
            return Err(CoreError::Validation(
                "system must be 'seerfar'".to_string(),
            ));
        }
        if holder.trim().is_empty() {
            return Err(CoreError::Validation("holder is required".to_string()));
        }
        let ttl = ttl_seconds.clamp(60, 7200);
        let now = Utc::now().timestamp();
        let until_epoch = now + ttl;
        let now_s = Utc::now().to_rfc3339();
        let until_s = chrono::DateTime::from_timestamp(until_epoch, 0)
            .unwrap_or_else(Utc::now)
            .to_rfc3339();

        let mut tx = self.db.pool().begin_with("BEGIN IMMEDIATE").await?;
        let existing: Option<(String, i64)> =
            sqlx::query_as("SELECT holder, until_epoch FROM session_locks WHERE system = ?")
                .bind(system)
                .fetch_optional(&mut *tx)
                .await?;

        if let Some((cur_holder, cur_until)) = existing {
            if cur_holder != holder && cur_until >= now {
                tx.rollback().await?;
                let _ = self
                    .log_audit(
                        caller,
                        "acquire_session_lock",
                        Some(system),
                        "error",
                        Some(&format!("LOCK_HELD by {cur_holder}")),
                    )
                    .await;
                return Err(CoreError::LockHeld(format!(
                    "Lock '{system}' is held by '{cur_holder}' until epoch {cur_until}"
                )));
            }
        }

        sqlx::query(
            r#"INSERT INTO session_locks (system, holder, until_epoch, updated_at, desktop_run)
               VALUES (?, ?, ?, ?, ?)
               ON CONFLICT(system) DO UPDATE SET
                 research_claims = CASE WHEN holder = excluded.holder AND until_epoch >= ?
                     THEN research_claims ELSE 0 END,
                 holder = excluded.holder,
                 desktop_run = excluded.desktop_run,
                 until_epoch = excluded.until_epoch,
                 updated_at = excluded.updated_at"#,
        )
        .bind(system)
        .bind(holder)
        .bind(until_epoch)
        .bind(&now_s)
        .bind(&self.desktop_run)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        let _ = self
            .log_audit(caller, "acquire_session_lock", Some(system), "ok", Some(holder))
            .await;

        Ok(SessionLockResponse {
            acquired: true,
            holder: holder.to_string(),
            until: until_s,
        })
    }

    pub async fn release_session_lock(
        &self,
        system: &str,
        holder: &str,
        caller: &str,
    ) -> CoreResult<bool> {
        self.ensure_writable()?;
        let res = sqlx::query("DELETE FROM session_locks WHERE system = ? AND holder = ?")
            .bind(system)
            .bind(holder)
            .execute(self.db.pool())
            .await?;
        let released = res.rows_affected() > 0;
        let _ = self
            .log_audit(
                caller,
                "release_session_lock",
                Some(system),
                "ok",
                Some(holder),
            )
            .await;
        Ok(released)
    }

    // ============================================================
    // MCP Tool 6: save_snapshots
    // ============================================================

    pub async fn save_snapshots(
        &self,
        run_date: &str,
        items: Vec<SnapshotInputItem>,
        caller: &str,
    ) -> CoreResult<usize> {
        self.ensure_writable()?;
        if run_date.len() != 10 {
            return Err(CoreError::Validation(
                "run_date must be YYYY-MM-DD".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        let mut count = 0usize;

        for item in items {
            if item.product_key.trim().is_empty() || item.sku.trim().is_empty() {
                continue;
            }
            let cached = if let Some(cache) = &self.images {
                cache.cache_product_images(&item.image_urls, 5).await
            } else {
                Vec::new()
            };

            // Ensure product exists
            sqlx::query(
                r#"INSERT INTO products (product_key, sku, title_ru, image_urls, cached_images, first_seen_at, updated_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(product_key) DO UPDATE SET
                     image_urls = CASE WHEN excluded.image_urls != '[]' THEN excluded.image_urls ELSE products.image_urls END,
                     cached_images = CASE WHEN excluded.cached_images != '[]' THEN excluded.cached_images ELSE products.cached_images END,
                     updated_at = excluded.updated_at"#,
            )
            .bind(&item.product_key)
            .bind(&item.sku)
            .bind(&item.sku)
            .bind(serde_json::to_string(&item.image_urls)?)
            .bind(serde_json::to_string(&cached)?)
            .bind(run_date)
            .bind(&now)
            .execute(self.db.pool())
            .await?;

            sqlx::query(
                r#"INSERT INTO product_snapshots (
                    product_key, snapshot_date, price_rub, sales_30d, sales_growth_pct,
                    revenue_30d_rub, rating, reviews, sellers, gross_margin_pct, source, created_at
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(product_key, snapshot_date) DO UPDATE SET
                    price_rub = excluded.price_rub,
                    sales_30d = excluded.sales_30d,
                    sales_growth_pct = excluded.sales_growth_pct,
                    revenue_30d_rub = excluded.revenue_30d_rub,
                    rating = excluded.rating,
                    reviews = excluded.reviews,
                    sellers = excluded.sellers,
                    gross_margin_pct = excluded.gross_margin_pct,
                    source = excluded.source"#,
            )
            .bind(&item.product_key)
            .bind(run_date)
            .bind(item.price_rub)
            .bind(item.sales_30d)
            .bind(item.sales_growth_pct)
            .bind(item.revenue_30d_rub)
            .bind(item.rating)
            .bind(item.reviews)
            .bind(item.sellers)
            .bind(item.gross_margin_pct)
            .bind(&item.source)
            .bind(&now)
            .execute(self.db.pool())
            .await?;
            count += 1;
        }

        let _ = self
            .log_audit(
                caller,
                "save_snapshots",
                Some(run_date),
                "ok",
                Some(&format!("saved {count}")),
            )
            .await;
        Ok(count)
    }

    // ============================================================
    // MCP Tool 7: save_recommendations
    // ============================================================

    pub async fn save_recommendations(
        &self,
        req: SaveRecommendationsRequest,
        caller: &str,
    ) -> CoreResult<SaveRecommendationsResponse> {
        self.ensure_writable()?;
        if req.run_date.len() != 10 {
            return Err(CoreError::Validation(
                "run_date must be YYYY-MM-DD".to_string(),
            ));
        }

        let now = Utc::now().to_rfc3339();
        let run_id = format!("run_{}", req.run_date.replace('-', ""));
        let settings = self.get_settings().await?;
        let calibration = self.get_calibration().await?;

        // Check items already in candidate/developed pool so they never duplicate in recommendations
        let excluded_pool: HashSet<String> =
            sqlx::query_scalar::<_, String>("SELECT product_key FROM developed_products")
                .fetch_all(self.db.pool())
                .await?
                .into_iter()
                .collect();

        let mut warnings = Vec::new();
        let mut saved_count = 0usize;

        sqlx::query(
            r#"INSERT INTO rec_runs (
                run_id, run_date, requested, actual_count, skill_version, status,
                rejected_hot_json, funnel_json, notes_json, insight_json, created_at, updated_at
               ) VALUES (?, ?, ?, ?, ?, 'ok', ?, ?, ?, ?, ?, ?)
               ON CONFLICT(run_date) DO UPDATE SET
                requested = excluded.requested,
                actual_count = excluded.actual_count,
                skill_version = excluded.skill_version,
                rejected_hot_json = excluded.rejected_hot_json,
                funnel_json = excluded.funnel_json,
                notes_json = excluded.notes_json,
                insight_json = COALESCE(excluded.insight_json, rec_runs.insight_json),
                updated_at = excluded.updated_at"#,
        )
        .bind(&run_id)
        .bind(&req.run_date)
        .bind(req.requested)
        .bind(req.items.len() as i64)
        .bind(&req.skill_version)
        .bind(serde_json::to_string(&req.rejected_hot)?)
        .bind(req.funnel.as_ref().map(serde_json::to_string).transpose()?)
        .bind(serde_json::to_string(&req.notes)?)
        .bind(req.insight.as_ref().map(serde_json::to_string).transpose()?)
        .bind(&now)
        .bind(&now)
        .execute(self.db.pool())
        .await?;

        for (idx, item) in req.items.into_iter().enumerate() {
            if item.product_key.trim().is_empty() || item.sku.trim().is_empty() {
                warnings.push(format!("Item #{idx} missing product_key or sku; skipped"));
                continue;
            }
            if excluded_pool.contains(&item.product_key) {
                warnings.push(format!(
                    "{} is already in candidate/developed pool; skipped from recommendations",
                    item.product_key
                ));
                continue;
            }
            if item.image_urls.is_empty() {
                warnings.push(format!("{} missing image_urls", item.product_key));
            }

            let cached_images = if let Some(cache) = &self.images {
                cache.cache_product_images(&item.image_urls, 6).await
            } else {
                Vec::new()
            };

            let ozon_url = item
                .ozon_url
                .clone()
                .unwrap_or_else(|| format!("https://www.ozon.ru/product/{}/", item.sku));

            sqlx::query(
                r#"INSERT INTO products (
                    product_key, sku, title_ru, title_zh, category, ozon_url,
                    image_urls, cached_images, weight_g, launch_date, seller_type,
                    fulfillment, first_seen_at, updated_at
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(product_key) DO UPDATE SET
                    title_ru = excluded.title_ru,
                    title_zh = COALESCE(excluded.title_zh, products.title_zh),
                    category = COALESCE(excluded.category, products.category),
                    ozon_url = excluded.ozon_url,
                    image_urls = CASE WHEN excluded.image_urls != '[]' THEN excluded.image_urls ELSE products.image_urls END,
                    cached_images = CASE WHEN excluded.cached_images != '[]' THEN excluded.cached_images ELSE products.cached_images END,
                    weight_g = COALESCE(excluded.weight_g, products.weight_g),
                    launch_date = COALESCE(excluded.launch_date, products.launch_date),
                    seller_type = COALESCE(excluded.seller_type, products.seller_type),
                    fulfillment = COALESCE(excluded.fulfillment, products.fulfillment),
                    updated_at = excluded.updated_at"#,
            )
            .bind(&item.product_key)
            .bind(&item.sku)
            .bind(&item.title_ru)
            .bind(&item.title_zh)
            .bind(&item.category)
            .bind(&ozon_url)
            .bind(serde_json::to_string(&item.image_urls)?)
            .bind(serde_json::to_string(&cached_images)?)
            .bind(item.weight_g)
            .bind(&item.launch_date)
            .bind(&item.seller_type)
            .bind(&item.fulfillment)
            .bind(&req.run_date)
            .bind(&now)
            .execute(self.db.pool())
            .await?;

            // Save today's snapshot
            sqlx::query(
                r#"INSERT INTO product_snapshots (
                    product_key, snapshot_date, price_rub, sales_30d, sales_growth_pct,
                    revenue_30d_rub, rating, reviews, gross_margin_pct, source, created_at
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'seerfar', ?)
                   ON CONFLICT(product_key, snapshot_date) DO UPDATE SET
                    price_rub = excluded.price_rub,
                    sales_30d = excluded.sales_30d,
                    sales_growth_pct = excluded.sales_growth_pct,
                    revenue_30d_rub = excluded.revenue_30d_rub,
                    rating = excluded.rating,
                    reviews = excluded.reviews,
                    gross_margin_pct = excluded.gross_margin_pct"#,
            )
            .bind(&item.product_key)
            .bind(&req.run_date)
            .bind(item.price_rub)
            .bind(item.sales_30d)
            .bind(item.sales_growth_pct)
            .bind(item.revenue_30d_rub)
            .bind(item.rating)
            .bind(item.reviews)
            .bind(item.gross_margin_pct)
            .bind(&now)
            .execute(self.db.pool())
            .await?;

            // Compute purchase ceiling if Skill omitted est
            let est = item.est.clone().or_else(|| {
                let price = item.price_rub?;
                let weight = item.weight_g.unwrap_or(350.0);
                let ret = item
                    .core_keyword
                    .as_ref()
                    .and_then(|k| k.return_rate_pct)
                    .unwrap_or(12.0);
                let calc = calculate_purchase_ceiling(
                    &settings.economics,
                    Some(&calibration),
                    item.category.as_deref(),
                    price,
                    weight,
                    ret,
                );
                Some(EconomicsEstimate {
                    logistics_group: calc.logistics_group,
                    logistics_cny: calc.logistics_cny,
                    purchase_ceiling_cny: calc.purchase_ceiling_cny,
                    assumptions_note: Some(calc.assumptions_note),
                })
            });
            let ceiling = est.as_ref().map(|e| e.purchase_ceiling_cny);

            sqlx::query(
                r#"INSERT INTO recommendations (
                    run_id, run_date, product_key, rank, tier, total_score, scores_json,
                    core_keyword_json, long_tail_json, reasons_json, risks_json, precedents_json,
                    est_json, purchase_ceiling_cny, resurfaced_reason, feedback_adjustments_json,
                    tags_json, warn_tags_json, created_at
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(run_date, product_key) DO UPDATE SET
                    rank = excluded.rank,
                    tier = excluded.tier,
                    total_score = excluded.total_score,
                    scores_json = excluded.scores_json,
                    core_keyword_json = excluded.core_keyword_json,
                    long_tail_json = excluded.long_tail_json,
                    reasons_json = excluded.reasons_json,
                    risks_json = excluded.risks_json,
                    precedents_json = excluded.precedents_json,
                    est_json = excluded.est_json,
                    purchase_ceiling_cny = excluded.purchase_ceiling_cny,
                    resurfaced_reason = excluded.resurfaced_reason,
                    feedback_adjustments_json = excluded.feedback_adjustments_json,
                    tags_json = excluded.tags_json,
                    warn_tags_json = excluded.warn_tags_json"#,
            )
            .bind(&run_id)
            .bind(&req.run_date)
            .bind(&item.product_key)
            .bind((idx + 1) as i64)
            .bind(&item.tier)
            .bind(item.total_score)
            .bind(serde_json::to_string(&item.scores)?)
            .bind(item.core_keyword.as_ref().map(serde_json::to_string).transpose()?)
            .bind(serde_json::to_string(&item.long_tail)?)
            .bind(serde_json::to_string(&item.reasons)?)
            .bind(serde_json::to_string(&item.risks)?)
            .bind(serde_json::to_string(&item.precedents)?)
            .bind(est.as_ref().map(serde_json::to_string).transpose()?)
            .bind(ceiling)
            .bind(&item.resurfaced_reason)
            .bind(serde_json::to_string(&item.feedback_adjustments)?)
            .bind(serde_json::to_string(&item.tags)?)
            .bind(serde_json::to_string(&item.warn_tags)?)
            .bind(&now)
            .execute(self.db.pool())
            .await?;

            saved_count += 1;
        }

        // Update actual_count accurately
        sqlx::query("UPDATE rec_runs SET actual_count = ? WHERE run_date = ?")
            .bind(saved_count as i64)
            .bind(&req.run_date)
            .execute(self.db.pool())
            .await?;

        self.record_cron_heartbeat(caller, "daily", "save_recommendations", "ok", None)
            .await?;
        let _ = self
            .log_audit(
                caller,
                "save_recommendations",
                Some(&req.run_date),
                "ok",
                Some(&format!("saved {saved_count}")),
            )
            .await;

        self.emit(AppEvent::RecommendationsUpdated {
            run_date: req.run_date,
            count: saved_count,
        });

        Ok(SaveRecommendationsResponse {
            ok: true,
            run_id,
            saved_count,
            warnings,
        })
    }

    // ============================================================
    // MCP Tools 8–11: Research Queue (Lease + Token + Idempotency)
    // ============================================================

    pub async fn enqueue_research_task(
        &self,
        product_key: &str,
        priority: i64,
        user_note: Option<String>,
    ) -> CoreResult<ResearchTaskView> {
        self.ensure_writable()?;
        let prod = sqlx::query("SELECT sku, title_ru, title_zh FROM products WHERE product_key = ?")
            .bind(product_key)
            .fetch_optional(self.db.pool())
            .await?
            .ok_or_else(|| CoreError::NotFound(format!("Product {product_key} not found")))?;

        let sku: String = prod.get("sku");
        let title_ru: String = prod.get("title_ru");
        let title_zh: Option<String> = prod.get("title_zh");

        // Extract core keyword from latest recommendation if available
        let core_kw_json: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT core_keyword_json FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1",
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let core_keyword_ru = core_kw_json
            .and_then(|r| r.0)
            .and_then(|s| serde_json::from_str::<CoreKeyword>(&s).ok())
            .map(|k| k.ru);

        let prev_version: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT MAX(version) FROM research_reports WHERE product_key = ? AND is_orphan_draft = 0",
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let previous_report_version = prev_version.and_then(|r| r.0);

        let task_id = format!("t_{}", Uuid::now_v7().simple());
        let now = Utc::now().to_rfc3339();

        let res = sqlx::query(
            r#"INSERT INTO research_tasks (
                task_id, product_key, sku, title_ru, core_keyword_ru, status, priority,
                user_note, previous_report_version, created_at, updated_at
               ) VALUES (?, ?, ?, ?, ?, 'queued', ?, ?, ?, ?, ?)"#,
        )
        .bind(&task_id)
        .bind(product_key)
        .bind(&sku)
        .bind(&title_ru)
        .bind(&core_keyword_ru)
        .bind(priority)
        .bind(&user_note)
        .bind(previous_report_version)
        .bind(&now)
        .bind(&now)
        .execute(self.db.pool())
        .await;

        match res {
            Ok(_) => {
                self.emit(AppEvent::ResearchTaskUpdated {
                    task_id: task_id.clone(),
                    product_key: product_key.to_string(),
                    status: "queued".to_string(),
                    progress_pct: 0,
                });
                Ok(ResearchTaskView {
                    task_id,
                    product_key: product_key.to_string(),
                    sku,
                    title_ru,
                    title_zh,
                    core_keyword_ru,
                    status: "queued".to_string(),
                    priority,
                    step: None,
                    progress_pct: 0,
                    attempts: 0,
                    last_error: None,
                    created_at: now.clone(),
                    updated_at: now,
                    latest_version: previous_report_version,
                    latest_verdict: None,
                    latest_verdict_label: None,
                })
            }
            Err(sqlx::Error::Database(db_err)) if db_err.message().contains("UNIQUE") => {
                Err(CoreError::Conflict(
                    "该商品已在深度调研队列中，无需重复提交".to_string(),
                ))
            }
            Err(e) => Err(CoreError::Database(e)),
        }
    }

    pub async fn heartbeat_research_task(
        &self,
        task_id: &str,
        lease_token: &str,
        step: &str,
        progress_pct: i64,
        caller: &str,
    ) -> CoreResult<HeartbeatResponse> {
        self.ensure_writable()?;
        let row = sqlx::query(
            "SELECT product_key, status, lease_token, lease_until FROM research_tasks WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_optional(self.db.pool())
        .await?
        .ok_or_else(|| CoreError::NotFound(format!("Research task {task_id} not found")))?;

        let product_key: String = row.get("product_key");
        let status: String = row.get("status");
        let cur_token: Option<String> = row.get("lease_token");
        let cur_until: Option<i64> = row.get("lease_until");
        let now_epoch = Utc::now().timestamp();

        if status == "canceled" {
            return Err(CoreError::TaskCanceled(format!(
                "Task {task_id} was canceled by user"
            )));
        }
        if status != "running"
            || cur_token.as_deref() != Some(lease_token)
            || cur_until.unwrap_or(0) < now_epoch
        {
            return Err(CoreError::LeaseLost(format!(
                "Lease token mismatch or expired for task {task_id}"
            )));
        }

        let new_until = now_epoch + 900;
        let now_s = Utc::now().to_rfc3339();
        let pct = progress_pct.clamp(0, 99);

        sqlx::query(
            "UPDATE research_tasks SET lease_until = ?, step = ?, progress_pct = ?, updated_at = ? WHERE task_id = ? AND lease_token = ?",
        )
        .bind(new_until)
        .bind(step)
        .bind(pct)
        .bind(&now_s)
        .bind(task_id)
        .bind(lease_token)
        .execute(self.db.pool())
        .await?;

        self.record_cron_heartbeat(
            caller,
            "research",
            "heartbeat_research_task",
            "ok",
            Some(&format!("{step} ({pct}%)")),
        )
        .await?;
        let _ = self
            .log_audit(caller, "heartbeat_research_task", Some(task_id), "ok", Some(step))
            .await;

        self.emit(AppEvent::ResearchTaskUpdated {
            task_id: task_id.to_string(),
            product_key,
            status: "running".to_string(),
            progress_pct: pct,
        });

        Ok(HeartbeatResponse {
            ok: true,
            lease_until: chrono::DateTime::from_timestamp(new_until, 0)
                .unwrap_or_else(Utc::now)
                .to_rfc3339(),
        })
    }

    pub async fn submit_research_report(
        &self,
        task_id: &str,
        lease_token: &str,
        report: Value,
        markdown: String,
        caller: &str,
    ) -> CoreResult<SubmitReportResponse> {
        self.ensure_writable()?;
        let verdict = report["verdict"]
            .as_str()
            .ok_or_else(|| CoreError::Validation("report.verdict is required".to_string()))?;
        if !matches!(verdict, "go" | "try" | "watch" | "no") {
            return Err(CoreError::Validation(
                "report.verdict must be one of go, try, watch, no".to_string(),
            ));
        }
        let verdict_label = report["verdict_label"]
            .as_str()
            .unwrap_or(match verdict {
                "go" => "做",
                "try" => "小批量试",
                "watch" => "观察",
                _ => "不建议",
            })
            .to_string();
        let one_liner = report["one_liner"]
            .as_str()
            .ok_or_else(|| CoreError::Validation("report.one_liner is required".to_string()))?
            .to_string();

        let task = sqlx::query(
            "SELECT product_key, status, lease_token, lease_until FROM research_tasks WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_optional(self.db.pool())
        .await?
        .ok_or_else(|| CoreError::NotFound(format!("Research task {task_id} not found")))?;

        let product_key: String = task.get("product_key");
        let status: String = task.get("status");
        let cur_token: Option<String> = task.get("lease_token");
        let cur_until: Option<i64> = task.get("lease_until");
        let now_epoch = Utc::now().timestamp();
        let now_s = Utc::now().to_rfc3339();
        let report_id = format!("rep_{}", Uuid::now_v7().simple());
        let report_json = serde_json::to_string(&report)?;

        if status == "canceled" {
            return Err(CoreError::TaskCanceled(format!(
                "Task {task_id} was canceled"
            )));
        }

        // Rule 3: Stale lease token -> save as orphan draft and reject with LEASE_LOST
        if status != "running"
            || cur_token.as_deref() != Some(lease_token)
            || cur_until.unwrap_or(0) < now_epoch
        {
            sqlx::query(
                r#"INSERT INTO research_reports (
                    report_id, task_id, product_key, version, verdict, verdict_label,
                    one_liner, report_json, markdown, is_orphan_draft, created_at
                   ) VALUES (?, ?, ?, 0, ?, ?, ?, ?, ?, 1, ?)"#,
            )
            .bind(&report_id)
            .bind(task_id)
            .bind(&product_key)
            .bind(verdict)
            .bind(&verdict_label)
            .bind(&one_liner)
            .bind(&report_json)
            .bind(&markdown)
            .bind(&now_s)
            .execute(self.db.pool())
            .await?;

            let _ = self
                .log_audit(
                    caller,
                    "submit_research_report",
                    Some(task_id),
                    "error",
                    Some("LEASE_LOST; saved as orphan draft"),
                )
                .await;
            return Err(CoreError::LeaseLost(
                "Lease token mismatch or expired; report saved as orphan draft".to_string(),
            ));
        }

        // Compute next version number for this product
        let max_ver: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT MAX(version) FROM research_reports WHERE product_key = ? AND is_orphan_draft = 0",
        )
        .bind(&product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let next_version = max_ver.and_then(|r| r.0).unwrap_or(0) + 1;

        let mut tx = self.db.pool().begin().await?;
        sqlx::query(
            r#"INSERT INTO research_reports (
                report_id, task_id, product_key, version, verdict, verdict_label,
                one_liner, report_json, markdown, is_orphan_draft, created_at
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?)"#,
        )
        .bind(&report_id)
        .bind(task_id)
        .bind(&product_key)
        .bind(next_version)
        .bind(verdict)
        .bind(&verdict_label)
        .bind(&one_liner)
        .bind(&report_json)
        .bind(&markdown)
        .bind(&now_s)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"UPDATE research_tasks
               SET status = 'completed', progress_pct = 100, step = 'completed',
                   finished_at = ?, updated_at = ?, lease_token = NULL, lease_until = NULL
               WHERE task_id = ? AND lease_token = ?"#,
        )
        .bind(&now_s)
        .bind(&now_s)
        .bind(task_id)
        .bind(lease_token)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        self.record_cron_heartbeat(
            caller,
            "research",
            "submit_research_report",
            "ok",
            Some(&format!("v{next_version} {verdict_label}")),
        )
        .await?;
        let _ = self
            .log_audit(
                caller,
                "submit_research_report",
                Some(&product_key),
                "ok",
                Some(&format!("v{next_version}")),
            )
            .await;

        self.emit(AppEvent::ResearchReportSubmitted {
            report_id: report_id.clone(),
            product_key: product_key.clone(),
            version: next_version,
        });
        self.emit(AppEvent::ResearchTaskUpdated {
            task_id: task_id.to_string(),
            product_key,
            status: "completed".to_string(),
            progress_pct: 100,
        });

        Ok(SubmitReportResponse {
            ok: true,
            report_id,
            version: next_version,
        })
    }

    pub async fn fail_research_task(
        &self,
        task_id: &str,
        lease_token: &str,
        code: &str,
        error: &str,
        retryable: bool,
        caller: &str,
    ) -> CoreResult<String> {
        self.ensure_writable()?;
        let row = sqlx::query(
            "SELECT product_key, status, lease_token, attempts FROM research_tasks WHERE task_id = ?",
        )
        .bind(task_id)
        .fetch_optional(self.db.pool())
        .await?
        .ok_or_else(|| CoreError::NotFound(format!("Task {task_id} not found")))?;

        let product_key: String = row.get("product_key");
        let status: String = row.get("status");
        let cur_token: Option<String> = row.get("lease_token");
        let attempts: i64 = row.get("attempts");

        if status == "canceled" {
            return Err(CoreError::TaskCanceled(format!("Task {task_id} canceled")));
        }
        if cur_token.as_deref() != Some(lease_token) {
            return Err(CoreError::LeaseLost(format!(
                "Lease token mismatch for task {task_id}"
            )));
        }

        let now_s = Utc::now().to_rfc3339();
        let (next_status, next_attempts) = if code == "LOCK_BUSY" {
            ("queued", (attempts - 1).max(0))
        } else if retryable && attempts < 3 {
            ("queued", attempts)
        } else {
            ("failed", attempts)
        };

        sqlx::query(
            r#"UPDATE research_tasks
               SET status = ?, attempts = ?, last_error_code = ?, last_error = ?,
                   lease_owner = NULL, lease_token = NULL, lease_until = NULL,
                   finished_at = CASE WHEN ? = 'failed' THEN ? ELSE NULL END,
                   updated_at = ?
               WHERE task_id = ?"#,
        )
        .bind(next_status)
        .bind(next_attempts)
        .bind(code)
        .bind(error)
        .bind(next_status)
        .bind(&now_s)
        .bind(&now_s)
        .bind(task_id)
        .execute(self.db.pool())
        .await?;

        if code != "LOCK_BUSY" {
            self.record_cron_heartbeat(caller, "research", "fail_research_task", "failed", Some(code))
                .await?;
        }
        let _ = self
            .log_audit(caller, "fail_research_task", Some(task_id), next_status, Some(error))
            .await;

        self.emit(AppEvent::ResearchTaskUpdated {
            task_id: task_id.to_string(),
            product_key,
            status: next_status.to_string(),
            progress_pct: 0,
        });

        Ok(next_status.to_string())
    }

    /// Background reaper: returns expired running tasks to `queued` (or `failed` if attempts >= 3)
    /// and cleans expired session locks.
    pub async fn reap_expired_leases(&self) -> CoreResult<u64> {
        self.ensure_writable()?;
        let now = Utc::now().timestamp();
        let now_s = Utc::now().to_rfc3339();

        let _ = sqlx::query("DELETE FROM session_locks WHERE until_epoch < ?")
            .bind(now)
            .execute(self.db.pool())
            .await?;

        let failed = sqlx::query(
            r#"UPDATE research_tasks
               SET status = 'failed', last_error_code = 'LEASE_EXPIRED',
                   last_error = '任务连续 3 次超时未完成',
                   lease_owner = NULL, lease_token = NULL, lease_until = NULL,
                   finished_at = ?, updated_at = ?
               WHERE status = 'running' AND lease_until < ? AND attempts >= 3"#,
        )
        .bind(&now_s)
        .bind(&now_s)
        .bind(now)
        .execute(self.db.pool())
        .await?;

        let requeued = sqlx::query(
            r#"UPDATE research_tasks
               SET status = 'queued', step = NULL, progress_pct = 0,
                   lease_owner = NULL, lease_token = NULL, lease_until = NULL,
                   updated_at = ?
               WHERE status = 'running' AND lease_until < ? AND attempts < 3"#,
        )
        .bind(&now_s)
        .bind(now)
        .execute(self.db.pool())
        .await?;

        Ok(failed.rows_affected() + requeued.rows_affected())
    }

    // ============================================================
    // MCP Tool 12: search_inventory (Dianxiaomi mirror search)
    // ============================================================

    #[allow(clippy::too_many_arguments)]
    pub async fn search_inventory(
        &self,
        query_zh: Option<&str>,
        query_ru: Option<&str>,
        query_en: Option<&str>,
        category: Option<&str>,
        _image_url: Option<&str>,
        limit: usize,
        caller: &str,
    ) -> CoreResult<Vec<InventoryMatchResult>> {
        self.session.check()?;
        let tokens = extract_search_tokens(&[query_zh, query_ru, query_en]);
        if tokens.is_empty() && category.map(|c| c.trim().is_empty()).unwrap_or(true) {
            return Err(CoreError::Validation(
                "At least one query term (query_zh, query_ru, query_en) or category is required"
                    .to_string(),
            ));
        }

        let rows = sqlx::query(
            r#"SELECT sku_code, cn_name, en_name, category_name, main_image_url,
                      available_stock, in_transit_stock, reference_price_cny, purchase_price_cny,
                      weight_g, length_cm, width_cm, height_cm, sku_status, dangerous_type
               FROM dxm_items"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        let cat_lower = category.map(|c| c.to_lowercase());
        let mut scored: Vec<(f64, InventoryMatchResult)> = Vec::new();

        for r in rows {
            let sku_code: String = r.get("sku_code");
            let name_cn: String = r.get::<Option<String>, _>("cn_name").unwrap_or_default();
            let name_en: Option<String> = r.get("en_name");
            let item_cat: Option<String> = r.get("category_name");
            let avail: i64 = r.get("available_stock");
            let sku_status: String = r.get("sku_status");

            let haystack = format!(
                "{} {} {}",
                name_cn.to_lowercase(),
                name_en.as_deref().unwrap_or("").to_lowercase(),
                sku_code.to_lowercase()
            );

            let mut matched_tokens = 0usize;
            for tok in &tokens {
                if haystack.contains(tok) {
                    matched_tokens += 1;
                }
            }
            let name_sim = if tokens.is_empty() {
                0.0
            } else {
                matched_tokens as f64 / tokens.len() as f64
            };

            let cat_match = match (&cat_lower, &item_cat) {
                (Some(c), Some(ic)) => {
                    let ic_l = ic.to_lowercase();
                    ic_l.contains(c) || c.contains(&ic_l)
                }
                _ => false,
            };

            let similarity = (name_sim * 0.8 + if cat_match { 0.2 } else { 0.0 }).min(0.99);
            if similarity < 0.15 {
                continue;
            }

            let mut match_on = Vec::new();
            if name_sim > 0.0 {
                match_on.push("name".to_string());
            }
            if cat_match {
                match_on.push("category".to_string());
            }

            // Priority boost for slow_moving / clearance with available stock per §5.3
            let clearance_boost =
                if (sku_status == "slow_moving" || sku_status == "clearance") && avail > 0 {
                    0.15
                } else {
                    0.0
                };

            let dims_cm = match (
                r.get::<Option<f64>, _>("length_cm"),
                r.get::<Option<f64>, _>("width_cm"),
                r.get::<Option<f64>, _>("height_cm"),
            ) {
                (Some(l), Some(w), Some(h)) if l > 0.0 && w > 0.0 && h > 0.0 => Some([l, w, h]),
                _ => None,
            };

            let ref_price = r
                .get::<Option<f64>, _>("purchase_price_cny")
                .or_else(|| r.get::<Option<f64>, _>("reference_price_cny"));

            scored.push((
                similarity + clearance_boost,
                InventoryMatchResult {
                    sku_code,
                    name_cn,
                    name_en,
                    category: item_cat,
                    image_url: r.get("main_image_url"),
                    available_stock: avail,
                    in_transit: r.get("in_transit_stock"),
                    reference_price_cny: ref_price,
                    weight_g: r.get("weight_g"),
                    dims_cm,
                    sku_status,
                    dangerous_type: r.get("dangerous_type"),
                    similarity: (similarity * 100.0).round() / 100.0,
                    match_on,
                },
            ));
        }

        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let results: Vec<InventoryMatchResult> = scored
            .into_iter()
            .take(limit.clamp(1, 50))
            .map(|(_, item)| item)
            .collect();

        let _ = self
            .log_audit(
                caller,
                "search_inventory",
                query_zh.or(query_ru).or(query_en),
                "ok",
                Some(&format!("{} matches", results.len())),
            )
            .await;

        Ok(results)
    }

    // ============================================================
    // MCP Tool 13: get_product_history
    // ============================================================

    pub async fn get_product_history(
        &self,
        product_key: &str,
        days: i64,
        caller: &str,
    ) -> CoreResult<ProductHistoryResponse> {
        self.session.check()?;
        let since = (Utc::now().date_naive() - Duration::days(days.clamp(1, 1095)))
            .format("%Y-%m-%d")
            .to_string();

        let snap_rows = sqlx::query(
            "SELECT snapshot_date, price_rub, sales_30d, rating, reviews, sellers FROM product_snapshots WHERE product_key = ? AND snapshot_date >= ? ORDER BY snapshot_date ASC",
        )
        .bind(product_key)
        .bind(&since)
        .fetch_all(self.db.pool())
        .await?;

        let snapshots = snap_rows
            .into_iter()
            .map(|r| SnapshotBrief {
                date: r.get("snapshot_date"),
                price_rub: r.get("price_rub"),
                sales_30d: r.get("sales_30d"),
                rating: r.get("rating"),
                reviews: r.get("reviews"),
                sellers: r.get("sellers"),
            })
            .collect();

        let rec_rows = sqlx::query(
            "SELECT run_date, tier, total_score FROM recommendations WHERE product_key = ? ORDER BY run_date ASC",
        )
        .bind(product_key)
        .fetch_all(self.db.pool())
        .await?;
        let recommendations = rec_rows
            .into_iter()
            .map(|r| ProductRecHistoryEntry {
                date: r.get("run_date"),
                tier: r.get("tier"),
                total_score: r.get("total_score"),
            })
            .collect();

        let dec_rows = sqlx::query(
            "SELECT decided_at, action, reason_code, reason_note FROM decisions WHERE product_key = ? AND undone = 0 ORDER BY decided_at ASC",
        )
        .bind(product_key)
        .fetch_all(self.db.pool())
        .await?;
        let decisions = dec_rows
            .into_iter()
            .map(|r| ProductDecisionHistoryEntry {
                at: r.get("decided_at"),
                action: r.get("action"),
                reason_code: r.get("reason_code"),
                note: r.get("reason_note"),
            })
            .collect();

        let rep_rows = sqlx::query(
            "SELECT version, verdict, created_at FROM research_reports WHERE product_key = ? AND is_orphan_draft = 0 ORDER BY version ASC",
        )
        .bind(product_key)
        .fetch_all(self.db.pool())
        .await?;
        let reports = rep_rows
            .into_iter()
            .map(|r| ProductReportHistoryEntry {
                version: r.get("version"),
                verdict: r.get("verdict"),
                at: r.get("created_at"),
            })
            .collect();

        let _ = self
            .log_audit(caller, "get_product_history", Some(product_key), "ok", None)
            .await;

        Ok(ProductHistoryResponse {
            snapshots,
            recommendations,
            decisions,
            reports,
        })
    }

    // ============================================================
    // MCP Tool 14: get_feedback_summary & Calibration
    // ============================================================

    pub async fn get_calibration(&self) -> CoreResult<CalibrationData> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT COALESCE(f.category, 'General') AS cat,
                      COUNT(DISTINCT f.order_id) AS orders,
                      AVG(CASE WHEN LOWER(f.fee_name) LIKE '%comm%' OR f.fee_name LIKE '%佣金%' THEN ABS(f.fee_amount) ELSE NULL END) AS avg_comm
               FROM dxm_fees f
               GROUP BY cat"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        let avg_drr: Option<(Option<f64>,)> =
            sqlx::query_as("SELECT AVG(drr) FROM dxm_ads_daily WHERE drr IS NOT NULL AND drr > 0")
                .fetch_optional(self.db.pool())
                .await?;
        let default_drr = avg_drr.and_then(|r| r.0).unwrap_or(8.0);

        let mut by_category = Vec::new();
        for r in rows {
            let orders: i64 = r.get("orders");
            if orders > 0 {
                by_category.push(CategoryCalibration {
                    category: r.get("cat"),
                    ads_pct: (default_drr * 10.0).round() / 10.0,
                    commission_pct: 12.0,
                    logistics_vs_table_pct: 100.0,
                    orders,
                });
            }
        }

        Ok(CalibrationData {
            by_category,
            updated_at: Utc::now().format("%Y-%m-%d").to_string(),
        })
    }

    pub async fn get_feedback_summary(&self) -> CoreResult<FeedbackSummary> {
        self.session.check()?;
        let dev_summary = self.get_developed_pool_summary().await?;

        // Aggregate hit rates by tier, category, price band
        let mut tier_map: HashMap<String, (i64, i64)> = HashMap::new();
        type CategoryBucket = (i64, i64, Vec<f64>, Vec<i64>);
        let mut cat_map: HashMap<String, CategoryBucket> = HashMap::new();
        let mut band_map: HashMap<(i64, i64), (i64, i64)> = HashMap::new();

        // Lookup category, tier, predicted_price_rub from developed_products
        let meta_rows = sqlx::query(
            "SELECT product_key, category, tier, predicted_price_rub FROM developed_products",
        )
        .fetch_all(self.db.pool())
        .await?;
        type DevelopedMeta = (Option<String>, Option<String>, Option<f64>);
        let mut meta_by_key: HashMap<String, DevelopedMeta> = HashMap::new();
        for r in meta_rows {
            meta_by_key.insert(
                r.get("product_key"),
                (r.get("category"), r.get("tier"), r.get("predicted_price_rub")),
            );
        }

        for item in &dev_summary.items {
            let is_hit = item.hit_status == "hit";
            let (cat, tier, price) = meta_by_key
                .get(&item.product_key)
                .cloned()
                .unwrap_or((None, None, None));

            let t_key = tier.unwrap_or_else(|| "main".to_string());
            let t_ent = tier_map.entry(t_key).or_insert((0, 0));
            t_ent.0 += 1;
            if is_hit {
                t_ent.1 += 1;
            }

            if let Some(c_key) = cat {
                let c_ent = cat_map
                    .entry(c_key)
                    .or_insert((0, 0, Vec::new(), Vec::new()));
                c_ent.0 += 1;
                if is_hit {
                    c_ent.1 += 1;
                }
                if let (Some(act_m), Some(pred_m)) = (item.actual_margin_pct, item.predicted_margin_pct) {
                    c_ent.2.push(act_m - pred_m);
                }
                if let Some(fod) = item.first_order_days {
                    c_ent.3.push(fod);
                }
            }

            if let Some(p) = price {
                let low = ((p / 500.0).floor() as i64) * 500;
                let high = low + 500;
                let b_ent = band_map.entry((low, high)).or_insert((0, 0));
                b_ent.0 += 1;
                if is_hit {
                    b_ent.1 += 1;
                }
            }
        }

        let by_tier: Vec<TierFeedback> = tier_map
            .into_iter()
            .map(|(tier, (dev, hit))| TierFeedback {
                tier,
                developed: dev,
                hit,
                hit_rate_pct: if dev > 0 {
                    ((hit as f64 / dev as f64) * 100.0).round()
                } else {
                    0.0
                },
            })
            .collect();

        let by_category: Vec<CategoryFeedback> = cat_map
            .into_iter()
            .map(|(category, (dev, hit, gaps, mut fods))| {
                let margin_gap = if gaps.is_empty() {
                    None
                } else {
                    Some(((gaps.iter().sum::<f64>() / gaps.len() as f64) * 10.0).round() / 10.0)
                };
                fods.sort();
                let median_fod = if fods.is_empty() {
                    None
                } else {
                    Some(fods[fods.len() / 2] as f64)
                };
                CategoryFeedback {
                    category,
                    developed: dev,
                    hit_rate_pct: if dev > 0 {
                        ((hit as f64 / dev as f64) * 100.0).round()
                    } else {
                        0.0
                    },
                    margin_gap_pct: margin_gap,
                    first_order_days_median: median_fod,
                }
            })
            .collect();

        let by_price_band: Vec<PriceBandFeedback> = band_map
            .into_iter()
            .map(|((lo, hi), (dev, hit))| PriceBandFeedback {
                from_rub: lo as f64,
                to_rub: hi as f64,
                developed: dev,
                hit_rate_pct: if dev > 0 {
                    ((hit as f64 / dev as f64) * 100.0).round()
                } else {
                    0.0
                },
            })
            .collect();

        // Pass reasons in last 30 days
        let since_30d = (Utc::now() - Duration::days(30)).to_rfc3339();
        let pr_rows = sqlx::query(
            "SELECT COALESCE(reason_code, 'other') AS code, COUNT(*) AS n FROM decisions WHERE action = 'pass' AND undone = 0 AND decided_at >= ? GROUP BY code ORDER BY n DESC",
        )
        .bind(&since_30d)
        .fetch_all(self.db.pool())
        .await?;

        let pass_reasons_30d: Vec<PassReasonStat> = pr_rows
            .into_iter()
            .map(|r| PassReasonStat {
                code: r.get("code"),
                n: r.get("n"),
            })
            .collect();

        let mut notes = Vec::new();
        let total_passes: i64 = pass_reasons_30d.iter().map(|p| p.n).sum();
        if total_passes >= 10 {
            if let Some(top) = pass_reasons_30d.first() {
                let pct = (top.n as f64 / total_passes as f64) * 100.0;
                if pct >= 30.0 {
                    notes.push(format!(
                        "近 30 天「{}」占全部不感兴趣理由的 {:.0}%（{} 次），已触发规则校准信号。",
                        top.code, pct, top.n
                    ));
                }
            }
        }
        if dev_summary.unpaired_count > 0 {
            notes.push(format!(
                "当前有 {} 个已开发商品尚未在店小秘完成 SKU 配对，暂缺实测采购成本。",
                dev_summary.unpaired_count
            ));
        }

        Ok(FeedbackSummary {
            by_tier,
            by_category,
            by_price_band,
            pass_reasons_30d,
            notes,
        })
    }

    // ============================================================
    // MCP Tool 15: report_run_status
    // ============================================================

    pub async fn report_run_status(
        &self,
        run_type: &str,
        run_date: &str,
        status: &str,
        message: Option<&str>,
        caller: &str,
    ) -> CoreResult<()> {
        self.ensure_writable()?;
        if run_type != "daily" {
            return Err(CoreError::Validation("run_type must be daily".into()));
        }
        if !matches!(status, "ok" | "partial" | "failed") {
            return Err(CoreError::Validation(
                "status must be ok, partial, or failed".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        let _ = sqlx::query(
            "UPDATE rec_runs SET status = ?, message = ?, updated_at = ? WHERE run_date = ?",
        )
        .bind(status)
        .bind(message)
        .bind(&now)
        .bind(run_date)
        .execute(self.db.pool())
        .await?;

        self.record_cron_heartbeat(caller, run_type, "report_run_status", status, message)
            .await?;
        let _ = self
            .log_audit(caller, "report_run_status", Some(run_date), status, message)
            .await;

        self.emit(AppEvent::RunStatusReported {
            run_type: run_type.to_string(),
            run_date: run_date.to_string(),
            status: status.to_string(),
            message: message.map(|s| s.to_string()),
        });
        Ok(())
    }

    // ============================================================
    // UI Commands: Today Queue, Decisions, Undo
    // ============================================================

    pub async fn get_today_queue(&self) -> CoreResult<TodayQueueResponse> {
        self.session.check()?;
        let settings = self.get_settings().await?;
        let fx = settings.economics.fx_rub_per_cny.max(0.01);

        // Find latest recommendation run
        let latest_run = sqlx::query(
            "SELECT run_date, requested, rejected_hot_json, funnel_json, notes_json, insight_json FROM rec_runs ORDER BY run_date DESC LIMIT 1",
        )
        .fetch_optional(self.db.pool())
        .await?;

        let (run_date, requested, rejected_hot, funnel, notes, insight) = match latest_run {
            Some(r) => (
                Some(r.get::<String, _>("run_date")),
                r.get::<i64, _>("requested"),
                serde_json::from_str::<Vec<RejectedHotItem>>(
                    &r.get::<String, _>("rejected_hot_json"),
                )
                .unwrap_or_default(),
                r.get::<Option<String>, _>("funnel_json")
                    .and_then(|s| serde_json::from_str::<SelectionFunnel>(&s).ok()),
                serde_json::from_str::<Vec<String>>(&r.get::<String, _>("notes_json"))
                    .unwrap_or_default(),
                r.get::<Option<String>, _>("insight_json")
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            ),
            None => (
                None,
                settings.rec_count,
                Vec::new(),
                None,
                Vec::new(),
                None,
            ),
        };

        // Determine latest active decision per product
        let latest_dec_map: HashMap<String, (String, String)> = self
            .fetch_latest_active_decisions()
            .await?
            .into_iter()
            .map(|(k, act, _, dt, _)| (k, (act, dt)))
            .collect();

        // Count decisions made today
        let today_prefix = Utc::now().format("%Y-%m-%d").to_string();
        let decided_today: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM decisions WHERE undone = 0 AND decided_at LIKE ?",
        )
        .bind(format!("{today_prefix}%"))
        .fetch_one(self.db.pool())
        .await?;

        let mut cards: Vec<ExploreCardItem> = Vec::new();
        let mut seen_keys: HashSet<String> = HashSet::new();

        // 1. Pinned Watchlist products first (F3)
        let mut watch_entries: Vec<(String, String)> = latest_dec_map
            .iter()
            .filter(|(_, (act, _))| act == "watch")
            .map(|(k, (_, dt))| (k.clone(), dt.clone()))
            .collect();
        watch_entries.sort_by(|a, b| a.1.cmp(&b.1));

        for (pkey, added_at) in watch_entries {
            if let Some(card) = self
                .build_explore_card(&pkey, run_date.as_deref(), true, Some(&added_at), fx, settings.watch_remind_days)
                .await?
            {
                seen_keys.insert(pkey);
                cards.push(card);
            }
        }

        // 2. Today's undecided new recommendations + full all_items list
        let mut all_items: Vec<ExploreCardItem> = Vec::new();
        if let Some(ref rdate) = run_date {
            let rec_keys: Vec<String> = sqlx::query_scalar(
                "SELECT product_key FROM recommendations WHERE run_date = ? ORDER BY rank ASC",
            )
            .bind(rdate)
            .fetch_all(self.db.pool())
            .await?;

            for pkey in rec_keys {
                let is_watch = latest_dec_map
                    .get(&pkey)
                    .map(|(act, _)| act == "watch")
                    .unwrap_or(false);
                let watch_dt = latest_dec_map
                    .get(&pkey)
                    .filter(|(act, _)| act == "watch")
                    .map(|(_, dt)| dt.as_str());

                if let Some(card) = self
                    .build_explore_card(
                        &pkey,
                        Some(rdate.as_str()),
                        is_watch,
                        watch_dt,
                        fx,
                        settings.watch_remind_days,
                    )
                    .await?
                {
                    all_items.push(card.clone());
                    if !seen_keys.contains(&pkey) {
                        let already_decided_other = latest_dec_map
                            .get(&pkey)
                            .map(|(act, _)| act != "watch")
                            .unwrap_or(false);
                        if !already_decided_other {
                            seen_keys.insert(pkey);
                            cards.push(card);
                        }
                    }
                }
            }
        }

        let total = cards.len();
        let with_images = all_items
            .iter()
            .filter(|c| !c.cached_images.is_empty() || !c.image_urls.is_empty())
            .count();
        let image_display_rate_pct = if all_items.is_empty() {
            100.0
        } else {
            ((with_images as f64 / all_items.len() as f64) * 1000.0).round() / 10.0
        };

        Ok(TodayQueueResponse {
            run_date,
            requested,
            total_in_queue: total,
            decided_today: decided_today.0 as usize,
            image_display_rate_pct,
            items: cards,
            all_items,
            funnel,
            rejected_hot,
            notes,
            insight,
        })
    }

    // ============================================================
    // v2.1 History Runs, Market Insight Archive, Passed Pool & HTML Export
    // ============================================================

    pub async fn list_rec_runs(&self, limit: i64) -> CoreResult<Vec<RecRunSummary>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT run_id, run_date, requested, actual_count, skill_version, status, insight_json, created_at
               FROM rec_runs
               ORDER BY run_date DESC
               LIMIT ?"#,
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(self.db.pool())
        .await?;

        let latest_dec_map: HashMap<String, String> = self
            .fetch_latest_active_decisions()
            .await?
            .into_iter()
            .map(|(k, act, _, _, _)| (k, act))
            .collect();

        let researched_keys: HashSet<String> = sqlx::query_scalar(
            "SELECT DISTINCT product_key FROM research_reports WHERE is_orphan_draft = 0",
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .collect();

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let run_date: String = r.get("run_date");
            let insight_opt: Option<String> = r.get("insight_json");
            let insight_val = insight_opt
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let has_insight = insight_val.is_some();
            let insight_headline = insight_val
                .as_ref()
                .and_then(|v| v.get("headline"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let rec_rows = sqlx::query(
                "SELECT product_key, tier FROM recommendations WHERE run_date = ?",
            )
            .bind(&run_date)
            .fetch_all(self.db.pool())
            .await?;

            let mut tier_counts: HashMap<String, usize> = HashMap::new();
            let mut decided_count = 0usize;
            let mut researched_count = 0usize;
            for rr in rec_rows {
                let pkey: String = rr.get("product_key");
                let tier: String = rr.get("tier");
                *tier_counts.entry(tier).or_insert(0) += 1;
                if latest_dec_map.contains_key(&pkey) {
                    decided_count += 1;
                }
                if researched_keys.contains(&pkey) {
                    researched_count += 1;
                }
            }

            out.push(RecRunSummary {
                run_id: r.get("run_id"),
                run_date,
                requested: r.get("requested"),
                actual_count: r.get("actual_count"),
                skill_version: r.get("skill_version"),
                status: r.get("status"),
                has_insight,
                insight_headline,
                tier_counts,
                decided_count,
                researched_count,
                created_at: r.get("created_at"),
            });
        }

        Ok(out)
    }

    pub async fn get_rec_run_detail(&self, run_date: &str) -> CoreResult<RecRunDetailResponse> {
        self.session.check()?;
        let settings = self.get_settings().await?;
        let fx = settings.economics.fx_rub_per_cny.max(0.01);

        let run_row = sqlx::query(
            r#"SELECT run_id, run_date, requested, actual_count, skill_version, status,
                      rejected_hot_json, funnel_json, notes_json, insight_json
               FROM rec_runs WHERE run_date = ?"#,
        )
        .bind(run_date)
        .fetch_optional(self.db.pool())
        .await?
        .ok_or_else(|| CoreError::NotFound(format!("未找到 {run_date} 的选品记录")))?;

        let latest_dec_map: HashMap<String, (String, String)> = self
            .fetch_latest_active_decisions()
            .await?
            .into_iter()
            .map(|(k, act, _, dt, _)| (k, (act, dt)))
            .collect();

        let rec_keys: Vec<String> = sqlx::query_scalar(
            "SELECT product_key FROM recommendations WHERE run_date = ? ORDER BY rank ASC",
        )
        .bind(run_date)
        .fetch_all(self.db.pool())
        .await?;

        let mut items = Vec::with_capacity(rec_keys.len());
        for pkey in rec_keys {
            let is_watch = latest_dec_map
                .get(&pkey)
                .map(|(act, _)| act == "watch")
                .unwrap_or(false);
            let watch_dt = latest_dec_map
                .get(&pkey)
                .filter(|(act, _)| act == "watch")
                .map(|(_, dt)| dt.as_str());
            if let Some(card) = self
                .build_explore_card(
                    &pkey,
                    Some(run_date),
                    is_watch,
                    watch_dt,
                    fx,
                    settings.watch_remind_days,
                )
                .await?
            {
                items.push(card);
            }
        }

        let rejected_hot = serde_json::from_str::<Vec<RejectedHotItem>>(
            &run_row.get::<String, _>("rejected_hot_json"),
        )
        .unwrap_or_default();
        let funnel = run_row
            .get::<Option<String>, _>("funnel_json")
            .and_then(|s| serde_json::from_str::<SelectionFunnel>(&s).ok());
        let notes =
            serde_json::from_str::<Vec<String>>(&run_row.get::<String, _>("notes_json"))
                .unwrap_or_default();
        let insight = run_row
            .get::<Option<String>, _>("insight_json")
            .and_then(|s| serde_json::from_str::<Value>(&s).ok());

        Ok(RecRunDetailResponse {
            run_id: run_row.get("run_id"),
            run_date: run_row.get("run_date"),
            requested: run_row.get("requested"),
            actual_count: run_row.get("actual_count"),
            skill_version: run_row.get("skill_version"),
            status: run_row.get("status"),
            items,
            funnel,
            rejected_hot,
            notes,
            insight,
        })
    }

    pub async fn list_insight_history(&self, limit: i64) -> CoreResult<Vec<InsightHistoryEntry>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT run_id, run_date, insight_json, created_at
               FROM rec_runs
               WHERE insight_json IS NOT NULL AND TRIM(insight_json) != ''
               ORDER BY run_date DESC
               LIMIT ?"#,
        )
        .bind(limit.clamp(1, 100))
        .fetch_all(self.db.pool())
        .await?;

        let mut out = Vec::new();
        for r in rows {
            let raw: String = r.get("insight_json");
            let Ok(insight) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let headline = insight
                .get("headline")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let subline = insight
                .get("subline")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            out.push(InsightHistoryEntry {
                run_id: r.get("run_id"),
                run_date: r.get("run_date"),
                headline,
                subline,
                insight,
                created_at: r.get("created_at"),
            });
        }
        Ok(out)
    }

    pub async fn list_passed_pool(&self, limit: i64) -> CoreResult<Vec<PassedPoolItem>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT d.product_key, d.reason_code, d.reason_note, d.decided_at,
                      d.price_rub_at_decision, d.sales_30d_at_decision,
                      p.sku, p.title_zh, p.title_ru, p.category
               FROM decisions d
               INNER JOIN (
                 SELECT product_key, MAX(decided_at) AS max_dt
                 FROM decisions
                 WHERE undone = 0
                 GROUP BY product_key
               ) latest
               ON d.product_key = latest.product_key AND d.decided_at = latest.max_dt
               JOIN products p ON p.product_key = d.product_key
               WHERE d.undone = 0 AND d.action = 'pass'
               ORDER BY d.decided_at DESC
               LIMIT ?"#,
        )
        .bind(limit.clamp(1, 500))
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let code: Option<String> = r.get("reason_code");
                let label = pass_reason_label(code.as_deref());
                PassedPoolItem {
                    product_key: r.get("product_key"),
                    sku: r.get("sku"),
                    title_zh: r.get("title_zh"),
                    title_ru: r.get("title_ru"),
                    category: r.get("category"),
                    price_rub: r.get("price_rub_at_decision"),
                    sales_30d: r.get("sales_30d_at_decision"),
                    reason_code: code,
                    reason_label: label,
                    reason_note: r.get("reason_note"),
                    decided_at: r.get("decided_at"),
                }
            })
            .collect())
    }

    pub async fn restore_passed_item(&self, product_key: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let now = Utc::now().to_rfc3339();
        let row = sqlx::query(
            r#"SELECT decision_id FROM decisions
               WHERE product_key = ? AND action = 'pass' AND undone = 0
               ORDER BY decided_at DESC LIMIT 1"#,
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?;

        if let Some(r) = row {
            let did: String = r.get("decision_id");
            sqlx::query("UPDATE decisions SET undone = 1, undone_at = ? WHERE decision_id = ?")
                .bind(&now)
                .bind(&did)
                .execute(self.db.pool())
                .await?;
        }
        Ok(())
    }

    pub async fn list_latest_research_reports(&self) -> CoreResult<Vec<ResearchReportView>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT r.report_id, r.task_id, r.product_key, r.version, r.verdict,
                      r.verdict_label, r.one_liner, r.report_json, r.markdown,
                      r.is_orphan_draft, r.created_at
               FROM research_reports r
               INNER JOIN (
                 SELECT product_key, MAX(version) AS max_ver
                 FROM research_reports
                 WHERE is_orphan_draft = 0
                 GROUP BY product_key
               ) latest
               ON r.product_key = latest.product_key AND r.version = latest.max_ver
               WHERE r.is_orphan_draft = 0
               ORDER BY CASE r.verdict
                 WHEN 'go' THEN 0
                 WHEN 'try' THEN 1
                 WHEN 'watch' THEN 2
                 ELSE 3
               END, r.created_at DESC"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ResearchReportView {
                report_id: r.get("report_id"),
                task_id: r.get("task_id"),
                product_key: r.get("product_key"),
                version: r.get("version"),
                verdict: r.get("verdict"),
                verdict_label: r.get("verdict_label"),
                one_liner: r.get("one_liner"),
                report: serde_json::from_str(&r.get::<String, _>("report_json"))
                    .unwrap_or_else(|_| json!({})),
                markdown: r.get("markdown"),
                is_orphan_draft: r.get::<i64, _>("is_orphan_draft") != 0,
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn export_run_html_report(
        &self,
        run_date: &str,
        output_dir: &Path,
    ) -> CoreResult<HtmlExportResult> {
        self.session.check()?;
        let detail = self.get_rec_run_detail(run_date).await?;
        let settings = self.get_settings().await?;

        // Fallback to the latest available market insight if the chosen date had no Monday insight
        let fallback_insight = if detail.insight.is_none() {
            self.list_insight_history(1)
                .await?
                .into_iter()
                .next()
                .map(|e| e.insight)
        } else {
            None
        };
        let effective_insight = detail.insight.as_ref().or(fallback_insight.as_ref());

        let item_keys: HashSet<String> = detail
            .items
            .iter()
            .map(|i| i.product_key.clone())
            .collect();
        let all_reports = self.list_latest_research_reports().await?;
        let matched_reports: Vec<ResearchReportView> = all_reports
            .into_iter()
            .filter(|r| item_keys.contains(&r.product_key))
            .collect();

        write_run_html_report(
            &detail,
            effective_insight,
            &matched_reports,
            &settings.economics,
            output_dir,
        )
    }

    pub async fn submit_decision(&self, input: DecisionInput) -> CoreResult<DecisionRecord> {
        self.ensure_writable()?;
        if !matches!(
            input.action.as_str(),
            "pass" | "candidate" | "watch" | "research"
        ) {
            return Err(CoreError::Validation(
                "action must be pass, candidate, watch, or research".to_string(),
            ));
        }

        if input.action == "pass" {
            let code = input.reason_code.as_deref().unwrap_or("").trim();
            if code.is_empty() || !PASS_REASON_CODES.iter().any(|(c, _)| *c == code) {
                return Err(CoreError::Validation(
                    "选择「不感兴趣」时必须提供一个有效理由".to_string(),
                ));
            }
            if code == "other"
                && input
                    .reason_note
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .is_empty()
            {
                return Err(CoreError::Validation(
                    "选择「其他」理由时必须填写补充说明".to_string(),
                ));
            }
        }

        // Snapshot latest metrics at decision time
        let snap = sqlx::query(
            "SELECT price_rub, sales_30d, gross_margin_pct FROM product_snapshots WHERE product_key = ? ORDER BY snapshot_date DESC LIMIT 1",
        )
        .bind(&input.product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let price_at = snap.as_ref().and_then(|r| r.get::<Option<f64>, _>("price_rub"));
        let sales_at = snap.as_ref().and_then(|r| r.get::<Option<i64>, _>("sales_30d"));
        let margin_at = snap
            .as_ref()
            .and_then(|r| r.get::<Option<f64>, _>("gross_margin_pct"));

        let decision_id = format!("dec_{}", Uuid::now_v7().simple());
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            r#"INSERT INTO decisions (
                decision_id, product_key, action, reason_code, reason_note,
                price_rub_at_decision, sales_30d_at_decision, gross_margin_at_decision, decided_at
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&decision_id)
        .bind(&input.product_key)
        .bind(&input.action)
        .bind(&input.reason_code)
        .bind(&input.reason_note)
        .bind(price_at)
        .bind(sales_at)
        .bind(margin_at)
        .bind(&now)
        .execute(self.db.pool())
        .await?;

        // Side-effects per action
        match input.action.as_str() {
            "pass" => {
                // If IP risk, add core keyword to exclude_keywords for cooldown window
                if input.reason_code.as_deref() == Some("ip_risk") {
                    let settings = self.get_settings().await?;
                    let until = (Utc::now().date_naive() + Duration::days(settings.pass_cooldown_days))
                        .format("%Y-%m-%d")
                        .to_string();
                    if let Some((Some(kw_json),)) = sqlx::query_as::<_, (Option<String>,)>(
                        "SELECT core_keyword_json FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1",
                    )
                    .bind(&input.product_key)
                    .fetch_optional(self.db.pool())
                    .await?
                    {
                        if let Ok(ck) = serde_json::from_str::<CoreKeyword>(&kw_json) {
                            let _ = sqlx::query(
                                "INSERT OR REPLACE INTO exclude_keywords (keyword_ru, reason, until_date, created_at) VALUES (?, 'ip_risk', ?, ?)",
                            )
                            .bind(&ck.ru)
                            .bind(&until)
                            .bind(&now)
                            .execute(self.db.pool())
                            .await;
                        }
                    }
                }
            }
            "candidate" => {
                let prod_cat: Option<(Option<String>,)> =
                    sqlx::query_as("SELECT category FROM products WHERE product_key = ?")
                        .bind(&input.product_key)
                        .fetch_optional(self.db.pool())
                        .await?;
                let rec_meta = sqlx::query(
                    "SELECT tier, purchase_ceiling_cny FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1",
                )
                .bind(&input.product_key)
                .fetch_optional(self.db.pool())
                .await?;
                let tier = rec_meta.as_ref().and_then(|r| r.get::<Option<String>, _>("tier"));
                let ceiling = rec_meta
                    .as_ref()
                    .and_then(|r| r.get::<Option<f64>, _>("purchase_ceiling_cny"));

                sqlx::query(
                    r#"INSERT INTO developed_products (
                        product_key, stage, predicted_sales_30d, predicted_margin_pct,
                        predicted_price_rub, purchase_ceiling_cny, category, tier, created_at, updated_at
                       ) VALUES (?, 'candidate', ?, ?, ?, ?, ?, ?, ?, ?)
                       ON CONFLICT(product_key) DO UPDATE SET
                        stage = CASE WHEN developed_products.stage = 'developed' THEN 'developed' ELSE 'candidate' END,
                        updated_at = excluded.updated_at"#,
                )
                .bind(&input.product_key)
                .bind(sales_at)
                .bind(margin_at)
                .bind(price_at)
                .bind(ceiling)
                .bind(prod_cat.and_then(|r| r.0))
                .bind(tier)
                .bind(&now)
                .bind(&now)
                .execute(self.db.pool())
                .await?;
            }
            "research" => {
                // Enqueue research task (silently ignore if already open)
                let _ = self.enqueue_research_task(&input.product_key, 0, None).await;
            }
            _ => {}
        }

        Ok(DecisionRecord {
            decision_id,
            product_key: input.product_key,
            action: input.action,
            reason_code: input.reason_code,
            reason_note: input.reason_note,
            decided_at: now,
        })
    }

    pub async fn undo_last_decision(&self) -> CoreResult<Option<DecisionRecord>> {
        self.ensure_writable()?;
        let row = sqlx::query(
            "SELECT decision_id, product_key, action, reason_code, reason_note, decided_at FROM decisions WHERE undone = 0 ORDER BY decided_at DESC LIMIT 1",
        )
        .fetch_optional(self.db.pool())
        .await?;

        let Some(r) = row else {
            return Ok(None);
        };
        let decision_id: String = r.get("decision_id");
        let product_key: String = r.get("product_key");
        let action: String = r.get("action");
        let now = Utc::now().to_rfc3339();

        sqlx::query("UPDATE decisions SET undone = 1, undone_at = ? WHERE decision_id = ?")
            .bind(&now)
            .bind(&decision_id)
            .execute(self.db.pool())
            .await?;

        if action == "research" {
            let _ = sqlx::query(
                "UPDATE research_tasks SET status = 'canceled', updated_at = ? WHERE product_key = ? AND status = 'queued'",
            )
            .bind(&now)
            .bind(&product_key)
            .execute(self.db.pool())
            .await;
        } else if action == "candidate" {
            let _ = sqlx::query(
                "DELETE FROM developed_products WHERE product_key = ? AND stage = 'candidate' AND dxm_sku_code IS NULL AND ozon_product_id IS NULL",
            )
            .bind(&product_key)
            .execute(self.db.pool())
            .await;
        }

        Ok(Some(DecisionRecord {
            decision_id,
            product_key,
            action,
            reason_code: r.get("reason_code"),
            reason_note: r.get("reason_note"),
            decided_at: r.get("decided_at"),
        }))
    }

    // ============================================================
    // UI Commands: Research Queue & Reports
    // ============================================================

    pub async fn list_research_tasks(&self) -> CoreResult<Vec<ResearchTaskView>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT t.task_id, t.product_key, t.sku, t.title_ru, p.title_zh,
                      t.core_keyword_ru, t.status, t.priority, t.step, t.progress_pct,
                      t.attempts, t.last_error, t.created_at, t.updated_at,
                      (SELECT version FROM research_reports r WHERE r.product_key = t.product_key AND r.is_orphan_draft = 0 ORDER BY version DESC LIMIT 1) AS latest_version,
                      (SELECT verdict FROM research_reports r WHERE r.product_key = t.product_key AND r.is_orphan_draft = 0 ORDER BY version DESC LIMIT 1) AS latest_verdict,
                      (SELECT verdict_label FROM research_reports r WHERE r.product_key = t.product_key AND r.is_orphan_draft = 0 ORDER BY version DESC LIMIT 1) AS latest_verdict_label
               FROM research_tasks t
               LEFT JOIN products p ON p.product_key = t.product_key
               ORDER BY
                 CASE t.status WHEN 'running' THEN 0 WHEN 'queued' THEN 1 WHEN 'completed' THEN 2 WHEN 'failed' THEN 3 ELSE 4 END,
                 t.priority DESC, t.updated_at DESC"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ResearchTaskView {
                task_id: r.get("task_id"),
                product_key: r.get("product_key"),
                sku: r.get("sku"),
                title_ru: r.get("title_ru"),
                title_zh: r.get("title_zh"),
                core_keyword_ru: r.get("core_keyword_ru"),
                status: r.get("status"),
                priority: r.get("priority"),
                step: r.get("step"),
                progress_pct: r.get("progress_pct"),
                attempts: r.get("attempts"),
                last_error: r.get("last_error"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
                latest_version: r.get("latest_version"),
                latest_verdict: r.get("latest_verdict"),
                latest_verdict_label: r.get("latest_verdict_label"),
            })
            .collect())
    }

    pub async fn boost_research_task(&self, task_id: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let max_p: (Option<i64>,) =
            sqlx::query_as("SELECT MAX(priority) FROM research_tasks WHERE status = 'queued'")
                .fetch_one(self.db.pool())
                .await?;
        let next_p = max_p.0.unwrap_or(0) + 10;
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "UPDATE research_tasks SET priority = ?, updated_at = ? WHERE task_id = ? AND status = 'queued'",
        )
        .bind(next_p)
        .bind(&now)
        .bind(task_id)
        .execute(self.db.pool())
        .await?;
        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(
                "Queued research task not found".to_string(),
            ));
        }
        Ok(())
    }

    pub async fn cancel_research_task(&self, task_id: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "UPDATE research_tasks SET status = 'canceled', lease_token = NULL, lease_until = NULL, finished_at = ?, updated_at = ? WHERE task_id = ? AND status IN ('queued', 'running')",
        )
        .bind(&now)
        .bind(&now)
        .bind(task_id)
        .execute(self.db.pool())
        .await?;
        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(
                "Active research task not found".to_string(),
            ));
        }
        Ok(())
    }

    pub async fn retry_research_task(&self, task_id: &str) -> CoreResult<()> {
        self.ensure_writable()?;
        let now = Utc::now().to_rfc3339();
        let res = sqlx::query(
            "UPDATE research_tasks SET status = 'queued', attempts = 0, last_error = NULL, last_error_code = NULL, step = NULL, progress_pct = 0, updated_at = ? WHERE task_id = ? AND status IN ('failed', 'canceled')",
        )
        .bind(&now)
        .bind(task_id)
        .execute(self.db.pool())
        .await?;
        if res.rows_affected() == 0 {
            return Err(CoreError::NotFound(
                "Failed or canceled research task not found".to_string(),
            ));
        }
        Ok(())
    }

    pub async fn list_reports_for_product(
        &self,
        product_key: &str,
    ) -> CoreResult<Vec<ResearchReportView>> {
        self.session.check()?;
        let rows = sqlx::query(
            "SELECT report_id, task_id, product_key, version, verdict, verdict_label, one_liner, report_json, markdown, is_orphan_draft, created_at FROM research_reports WHERE product_key = ? ORDER BY is_orphan_draft ASC, version DESC, created_at DESC",
        )
        .bind(product_key)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ResearchReportView {
                report_id: r.get("report_id"),
                task_id: r.get("task_id"),
                product_key: r.get("product_key"),
                version: r.get("version"),
                verdict: r.get("verdict"),
                verdict_label: r.get("verdict_label"),
                one_liner: r.get("one_liner"),
                report: serde_json::from_str(&r.get::<String, _>("report_json"))
                    .unwrap_or_else(|_| json!({})),
                markdown: r.get("markdown"),
                is_orphan_draft: r.get::<i64, _>("is_orphan_draft") != 0,
                created_at: r.get("created_at"),
            })
            .collect())
    }

    // ============================================================
    // UI Commands: Pools (Watch / Candidate / Developed)
    // ============================================================

    pub async fn list_watch_pool(&self) -> CoreResult<Vec<WatchPoolItem>> {
        self.session.check()?;
        let settings = self.get_settings().await?;
        let decisions = self.fetch_latest_active_decisions().await?;
        let mut out = Vec::new();
        let today = Utc::now().date_naive();

        for (pkey, action, _, decided_at, _) in decisions {
            if action != "watch" {
                continue;
            }
            let Some(prod) = sqlx::query("SELECT sku, title_ru, title_zh FROM products WHERE product_key = ?")
                .bind(&pkey)
                .fetch_optional(self.db.pool())
                .await?
            else {
                continue;
            };

            let snaps = sqlx::query(
                "SELECT price_rub, sales_30d, rating, reviews, sellers FROM product_snapshots WHERE product_key = ? ORDER BY snapshot_date DESC LIMIT 2",
            )
            .bind(&pkey)
            .fetch_all(self.db.pool())
            .await?;

            let latest = snaps.first();
            let prev = snaps.get(1);

            let price_rub = latest.and_then(|s| s.get::<Option<f64>, _>("price_rub"));
            let sales_30d = latest.and_then(|s| s.get::<Option<i64>, _>("sales_30d"));
            let prev_price = prev.and_then(|s| s.get::<Option<f64>, _>("price_rub"));
            let prev_sales = prev.and_then(|s| s.get::<Option<i64>, _>("sales_30d"));

            let delta_price_rub = match (price_rub, prev_price) {
                (Some(a), Some(b)) => Some((a - b).round()),
                _ => None,
            };
            let delta_sales_pct = match (sales_30d, prev_sales) {
                (Some(a), Some(b)) if b > 0 => Some((((a - b) as f64 / b as f64) * 1000.0).round() / 10.0),
                _ => None,
            };

            let watch_days = NaiveDate::parse_from_str(&decided_at[..10.min(decided_at.len())], "%Y-%m-%d")
                .map(|d| (today - d).num_days().max(0))
                .unwrap_or(0);

            out.push(WatchPoolItem {
                product_key: pkey,
                sku: prod.get("sku"),
                title_zh: prod.get("title_zh"),
                title_ru: prod.get("title_ru"),
                price_rub,
                sales_30d,
                delta_sales_pct,
                delta_price_rub,
                watch_days,
                overdue: watch_days >= settings.watch_remind_days,
                rating: latest.and_then(|s| s.get("rating")),
                reviews: latest.and_then(|s| s.get("reviews")),
                sellers: latest.and_then(|s| s.get("sellers")),
                added_at: decided_at,
            });
        }
        Ok(out)
    }

    pub async fn list_candidate_pool(&self) -> CoreResult<Vec<CandidatePoolItem>> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT d.product_key, p.sku, p.title_zh, p.title_ru, d.stage,
                      d.purchase_ceiling_cny, d.reference_cost_cny, d.predicted_margin_pct,
                      d.predicted_sales_30d, d.dxm_sku_code, d.ozon_product_id, d.notes, d.updated_at
               FROM developed_products d
               JOIN products p ON p.product_key = d.product_key
               WHERE d.stage IN ('candidate', 'developing', 'listed')
               ORDER BY d.updated_at DESC"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| CandidatePoolItem {
                product_key: r.get("product_key"),
                sku: r.get("sku"),
                title_zh: r.get("title_zh"),
                title_ru: r.get("title_ru"),
                stage: r.get("stage"),
                purchase_ceiling_cny: r.get("purchase_ceiling_cny"),
                reference_cost_cny: r.get("reference_cost_cny"),
                predicted_margin_pct: r.get("predicted_margin_pct"),
                predicted_sales_30d: r.get("predicted_sales_30d"),
                dxm_sku_code: r.get("dxm_sku_code"),
                ozon_product_id: r.get("ozon_product_id"),
                notes: r.get("notes"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    pub async fn update_candidate_stage(
        &self,
        product_key: &str,
        stage: &str,
        notes: Option<String>,
    ) -> CoreResult<()> {
        self.ensure_writable()?;
        if !matches!(stage, "candidate" | "developing" | "listed" | "developed") {
            return Err(CoreError::Validation(format!("Invalid stage: {stage}")));
        }
        let now = Utc::now().to_rfc3339();
        let listed_at = if stage == "listed" || stage == "developed" {
            Some(now.clone())
        } else {
            None
        };
        sqlx::query(
            "UPDATE developed_products SET stage = ?, notes = COALESCE(?, notes), listed_at = COALESCE(listed_at, ?), updated_at = ? WHERE product_key = ?",
        )
        .bind(stage)
        .bind(notes)
        .bind(listed_at)
        .bind(&now)
        .bind(product_key)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn link_developed_product(
        &self,
        product_key: &str,
        dxm_sku_code: Option<String>,
        ozon_product_id: Option<String>,
    ) -> CoreResult<()> {
        self.ensure_writable()?;
        let sku_clean = dxm_sku_code.filter(|s| !s.trim().is_empty());
        let oz_clean = ozon_product_id.filter(|s| !s.trim().is_empty());
        if sku_clean.is_none() && oz_clean.is_none() {
            return Err(CoreError::Validation(
                "Please provide a Dianxiaomi SKU or Ozon Product ID".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"UPDATE developed_products
               SET dxm_sku_code = COALESCE(?, dxm_sku_code),
                   ozon_product_id = COALESCE(?, ozon_product_id),
                   stage = 'developed',
                   listed_at = COALESCE(listed_at, ?),
                   updated_at = ?
               WHERE product_key = ?"#,
        )
        .bind(&sku_clean)
        .bind(&oz_clean)
        .bind(&now)
        .bind(&now)
        .bind(product_key)
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn get_developed_pool_summary(&self) -> CoreResult<DevelopedPoolSummary> {
        self.session.check()?;
        let rows = sqlx::query(
            r#"SELECT d.product_key, p.sku, p.title_zh, p.title_ru, d.stage,
                      d.dxm_sku_code, d.ozon_product_id, d.predicted_sales_30d,
                      d.predicted_margin_pct, d.listed_at, d.first_order_at
               FROM developed_products d
               JOIN products p ON p.product_key = d.product_key
               WHERE d.stage = 'developed' OR d.dxm_sku_code IS NOT NULL OR d.ozon_product_id IS NOT NULL
               ORDER BY d.updated_at DESC"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        let since_30d = (Utc::now().date_naive() - Duration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        let settings = self.get_settings().await?;
        let mut items = Vec::new();
        let mut actual_margins = Vec::new();
        let mut predicted_margins = Vec::new();
        let mut unpaired_count = 0usize;

        for r in rows {
            let dxm_sku: Option<String> = r.get("dxm_sku_code");
            let oz_id: Option<String> = r.get("ozon_product_id");
            let pred_sales: Option<i64> = r.get("predicted_sales_30d");
            let pred_margin: Option<f64> = r.get("predicted_margin_pct");

            // Check paired dxm_item for real cost & stock
            let dxm_item = if let Some(ref sku) = dxm_sku {
                sqlx::query(
                    "SELECT purchase_price_cny, reference_price_cny, available_stock FROM dxm_items WHERE sku_code = ?",
                )
                .bind(sku)
                .fetch_optional(self.db.pool())
                .await?
            } else {
                None
            };
            let is_paired = dxm_item.is_some();
            if !is_paired {
                unpaired_count += 1;
            }
            let unit_cost_cny = dxm_item.as_ref().and_then(|i| {
                i.get::<Option<f64>, _>("purchase_price_cny")
                    .or_else(|| i.get::<Option<f64>, _>("reference_price_cny"))
            });
            let available_stock = dxm_item.as_ref().map(|i| i.get::<i64, _>("available_stock"));

            // Check Ozon online listing metrics
            let listing = if let Some(ref oid) = oz_id {
                sqlx::query(
                    "SELECT sale_num_30, publish_time, first_order_time, refund_rate_pct FROM dxm_ozon_listings WHERE ozon_product_id = ?",
                )
                .bind(oid)
                .fetch_optional(self.db.pool())
                .await?
            } else {
                None
            };

            // Daily sales curve from dxm_sales_daily
            let daily_sales: Vec<DailySalePoint> = if let Some(ref sku) = dxm_sku {
                sqlx::query(
                    "SELECT sale_date, sales_count, sales_amount, refund_count FROM dxm_sales_daily WHERE sku_code = ? AND sale_date >= ? ORDER BY sale_date ASC",
                )
                .bind(sku)
                .bind(&since_30d)
                .fetch_all(self.db.pool())
                .await?
                .into_iter()
                .map(|sr| DailySalePoint {
                    date: sr.get("sale_date"),
                    sales_count: sr.get("sales_count"),
                    sales_amount: sr.get("sales_amount"),
                    refund_count: sr.get("refund_count"),
                })
                .collect()
            } else {
                Vec::new()
            };

            let sales_from_daily: i64 = daily_sales.iter().map(|d| d.sales_count).sum();
            let revenue_from_daily: f64 = daily_sales.iter().map(|d| d.sales_amount).sum();
            let refunds_from_daily: i64 = daily_sales.iter().map(|d| d.refund_count).sum();

            let actual_sales_30d = if sales_from_daily > 0 {
                Some(sales_from_daily)
            } else {
                listing.as_ref().and_then(|l| l.get::<Option<i64>, _>("sale_num_30"))
            };

            let refund_rate_pct = listing
                .as_ref()
                .and_then(|l| l.get::<Option<f64>, _>("refund_rate_pct"))
                .or_else(|| {
                    if sales_from_daily > 0 {
                        Some(((refunds_from_daily as f64 / sales_from_daily as f64) * 1000.0).round() / 10.0)
                    } else {
                        None
                    }
                });

            let first_order_days = listing.as_ref().and_then(|l| {
                let pub_t: Option<String> = l.get("publish_time");
                let fo_t: Option<String> = l.get("first_order_time");
                match (pub_t, fo_t) {
                    (Some(p), Some(f)) if p.len() >= 10 && f.len() >= 10 => {
                        let d1 = NaiveDate::parse_from_str(&p[..10], "%Y-%m-%d").ok()?;
                        let d2 = NaiveDate::parse_from_str(&f[..10], "%Y-%m-%d").ok()?;
                        Some((d2 - d1).num_days().max(0))
                    }
                    _ => None,
                }
            });

            // Compute actual gross margin if paired & revenue exists
            let actual_ad_drr_pct: Option<f64> = if let Some(ref sku) = dxm_sku {
                sqlx::query_scalar::<_, Option<f64>>(
                    "SELECT AVG(drr) FROM dxm_ads_daily WHERE sku_code = ? AND drr IS NOT NULL",
                )
                .bind(sku)
                .fetch_optional(self.db.pool())
                .await?
                .flatten()
            } else {
                None
            };

            let actual_margin_pct = match (unit_cost_cny, sales_from_daily > 0 && revenue_from_daily > 0.0) {
                (Some(cost), true) => {
                    let cogs = cost * sales_from_daily as f64;
                    let ads_cost = revenue_from_daily * (actual_ad_drr_pct.unwrap_or(settings.economics.ads_pct) / 100.0);
                    let comm_cost = revenue_from_daily * 0.12;
                    let profit = revenue_from_daily - cogs - ads_cost - comm_cost;
                    Some(((profit / revenue_from_daily) * 1000.0).round() / 10.0)
                }
                _ => None,
            };

            if let Some(m) = actual_margin_pct {
                actual_margins.push(m);
            }
            if let Some(m) = pred_margin {
                predicted_margins.push(m);
            }

            // Hit definition per mcp-contract.md:
            // actual_sales >= 70% predicted AND actual_margin >= predicted_margin - 5pp
            let hit_status = if !is_paired {
                "unpaired".to_string()
            } else {
                match (actual_sales_30d, pred_sales, actual_margin_pct, pred_margin) {
                    (Some(act_s), Some(p_s), Some(act_m), Some(p_m)) if p_s > 0 => {
                        if (act_s as f64) >= (p_s as f64 * 0.70) && act_m >= (p_m - 5.0) {
                            "hit".to_string()
                        } else {
                            "below".to_string()
                        }
                    }
                    _ => "tracking".to_string(),
                }
            };

            items.push(DevelopedPoolItem {
                product_key: r.get("product_key"),
                sku: r.get("sku"),
                title_zh: r.get("title_zh"),
                title_ru: r.get("title_ru"),
                stage: r.get("stage"),
                dxm_sku_code: dxm_sku,
                ozon_product_id: oz_id,
                is_paired,
                predicted_sales_30d: pred_sales,
                actual_sales_30d,
                predicted_margin_pct: pred_margin,
                actual_margin_pct,
                first_order_days,
                refund_rate_pct,
                actual_ad_drr_pct,
                available_stock,
                hit_status,
                daily_sales,
            });
        }

        let avg_actual = if actual_margins.is_empty() {
            None
        } else {
            Some(((actual_margins.iter().sum::<f64>() / actual_margins.len() as f64) * 10.0).round() / 10.0)
        };
        let avg_pred = if predicted_margins.is_empty() {
            None
        } else {
            Some(((predicted_margins.iter().sum::<f64>() / predicted_margins.len() as f64) * 10.0).round() / 10.0)
        };

        Ok(DevelopedPoolSummary {
            tracking_count: items.len(),
            avg_actual_margin_pct: avg_actual,
            avg_predicted_margin_pct: avg_pred,
            unpaired_count,
            items,
        })
    }

    // ============================================================
    // System Health & Cron Watchdog
    // ============================================================

    pub async fn get_system_health(&self) -> CoreResult<SystemHealthStatus> {
        self.session.check()?;
        let now = Utc::now();
        let mut warnings = Vec::new();
        let mut crons = Vec::new();

        let prefs = self.assistant_preferences().await?;
        let interval = i64::from(prefs.schedule_for(prefs.active).research_interval_minutes);
        for (job, max_minutes) in [("daily", 48 * 60), ("research", 2 * interval + 5)] {
            let row = sqlx::query(
                "SELECT last_seen_at, last_tool, last_status, last_message FROM cron_heartbeats WHERE job_type = ?",
            )
            .bind(assistants::heartbeat_key(prefs.active, job))
            .fetch_optional(self.db.pool())
            .await?;

            match row {
                Some(r) => {
                    let last_seen: String = r.get("last_seen_at");
                    let last_status: String = r.get("last_status");
                    let overdue = chrono::DateTime::parse_from_rfc3339(&last_seen)
                        .map(|dt| (now - dt.with_timezone(&Utc)).num_minutes() > max_minutes)
                        .unwrap_or(false);
                    let name = if job == "daily" { "每日选品" } else { "深度调研" };
                    if overdue {
                        warnings.push(format!("{name}已超过 2 个周期未调用，请检查 {}", prefs.active.label()));
                    }
                    match last_status.as_str() {
                        "failed" => warnings.push(format!("{name}上次运行失败")),
                        "partial" => warnings.push(format!("{name}上次仅部分完成")),
                        _ => {}
                    }
                    crons.push(CronStatusItem {
                        job_type: job.to_string(),
                        last_seen_at: Some(last_seen),
                        last_tool: Some(r.get("last_tool")),
                        last_status,
                        last_message: r.get("last_message"),
                        overdue,
                    });
                }
                None => {
                    crons.push(CronStatusItem {
                        job_type: job.to_string(),
                        last_seen_at: None,
                        last_tool: None,
                        last_status: "never".to_string(),
                        last_message: Some("尚未收到定时任务调用".to_string()),
                        overdue: false,
                    });
                }
            }
        }

        // Check credential expiry / password rotation warnings
        for cred in self.list_credential_statuses().await? {
            if cred.configured && cred.token_expiring_soon {
                warnings.push(format!("{} 授权 Token 即将到期，请及时刷新或重新生成", cred.system));
            }
            if cred.configured && cred.password_rotation_due {
                warnings.push("Seerfar 密码已超过 90 天未更换，建议定期轮换".to_string());
            }
        }

        let dxm_last_sync: Option<(Option<String>,)> =
            sqlx::query_as("SELECT MAX(last_success_at) FROM dxm_sync_state")
                .fetch_optional(self.db.pool())
                .await?;
        let dxm_item_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM dxm_items")
            .fetch_one(self.db.pool())
            .await?;

        let drive_last: Option<(String,)> =
            sqlx::query_as("SELECT value_json FROM drive_sync_meta WHERE key = 'last_backup_at'")
                .fetch_optional(self.db.pool())
                .await?;
        let drive_fails: Option<(String,)> = sqlx::query_as(
            "SELECT value_json FROM drive_sync_meta WHERE key = 'consecutive_failures'",
        )
        .fetch_optional(self.db.pool())
        .await?;
        let drive_consecutive_failures = drive_fails
            .and_then(|(s,)| serde_json::from_str::<i64>(&s).ok())
            .unwrap_or(0);
        if drive_consecutive_failures >= 3 {
            warnings.push(format!(
                "Google Drive 备份已连续失败 {drive_consecutive_failures} 次，请检查网络或重新授权"
            ));
        }

        let overall = if warnings.is_empty() { "ok" } else { "warn" };

        Ok(SystemHealthStatus {
            overall: overall.to_string(),
            warnings,
            crons,
            dxm_last_sync: dxm_last_sync.and_then(|r| r.0),
            dxm_item_count: dxm_item_count.0,
            drive_last_backup: drive_last
                .and_then(|(s,)| serde_json::from_str::<String>(&s).ok()),
            drive_consecutive_failures,
            read_only_lock: self.get_read_only_lock(),
        })
    }

    pub async fn record_drive_backup_result(&self, ok: bool) -> CoreResult<()> {
        self.ensure_writable()?;
        let now = Utc::now().to_rfc3339();
        if ok {
            sqlx::query(
                "INSERT OR REPLACE INTO drive_sync_meta (key, value_json, updated_at) VALUES ('last_backup_at', ?, ?)",
            )
            .bind(serde_json::to_string(&now)?)
            .bind(&now)
            .execute(self.db.pool())
            .await?;
            sqlx::query(
                "INSERT OR REPLACE INTO drive_sync_meta (key, value_json, updated_at) VALUES ('consecutive_failures', '0', ?)",
            )
            .bind(&now)
            .execute(self.db.pool())
            .await?;
        } else {
            let cur: i64 = sqlx::query_scalar::<_, String>(
                "SELECT value_json FROM drive_sync_meta WHERE key = 'consecutive_failures'",
            )
            .fetch_optional(self.db.pool())
            .await?
            .and_then(|s| serde_json::from_str::<i64>(&s).ok())
            .unwrap_or(0);
            sqlx::query(
                "INSERT OR REPLACE INTO drive_sync_meta (key, value_json, updated_at) VALUES ('consecutive_failures', ?, ?)",
            )
            .bind((cur + 1).to_string())
            .bind(&now)
            .execute(self.db.pool())
            .await?;
        }
        Ok(())
    }

    // ============================================================
    // Internal helpers
    // ============================================================

    #[allow(clippy::type_complexity)]
    async fn fetch_latest_active_decisions(
        &self,
    ) -> CoreResult<Vec<(String, String, Option<String>, String, Option<i64>)>> {
        let rows = sqlx::query(
            r#"SELECT d.product_key, d.action, d.reason_code, d.decided_at, d.sales_30d_at_decision
               FROM decisions d
               INNER JOIN (
                 SELECT product_key, MAX(decided_at) AS max_dt
                 FROM decisions
                 WHERE undone = 0
                 GROUP BY product_key
               ) latest
               ON d.product_key = latest.product_key AND d.decided_at = latest.max_dt
               WHERE d.undone = 0"#,
        )
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get("product_key"),
                    r.get("action"),
                    r.get("reason_code"),
                    r.get("decided_at"),
                    r.get("sales_30d_at_decision"),
                )
            })
            .collect())
    }

    #[allow(clippy::too_many_arguments)]
    async fn build_explore_card(
        &self,
        product_key: &str,
        run_date: Option<&str>,
        is_watchlisted: bool,
        watch_added_at: Option<&str>,
        fx_rub_per_cny: f64,
        watch_remind_days: i64,
    ) -> CoreResult<Option<ExploreCardItem>> {
        let Some(prod) = sqlx::query(
            r#"SELECT sku, title_ru, title_zh, category, ozon_url, image_urls, cached_images,
                      weight_g, launch_date, seller_type, fulfillment
               FROM products WHERE product_key = ?"#,
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?
        else {
            return Ok(None);
        };

        let snaps = sqlx::query(
            r#"SELECT price_rub, sales_30d, sales_growth_pct, revenue_30d_rub, rating, reviews, sellers, gross_margin_pct
               FROM product_snapshots WHERE product_key = ? ORDER BY snapshot_date DESC LIMIT 2"#,
        )
        .bind(product_key)
        .fetch_all(self.db.pool())
        .await?;

        let latest = snaps.first();
        let prev = snaps.get(1);

        let rec = if let Some(rd) = run_date {
            sqlx::query(
                r#"SELECT tier, total_score, scores_json, core_keyword_json, long_tail_json,
                          reasons_json, risks_json, precedents_json, est_json, purchase_ceiling_cny,
                          resurfaced_reason, feedback_adjustments_json, tags_json, warn_tags_json
                   FROM recommendations WHERE product_key = ? AND run_date = ?"#,
            )
            .bind(product_key)
            .bind(rd)
            .fetch_optional(self.db.pool())
            .await?
        } else {
            None
        };

        let rec = match rec {
            Some(r) => Some(r),
            None => {
                sqlx::query(
                    r#"SELECT tier, total_score, scores_json, core_keyword_json, long_tail_json,
                              reasons_json, risks_json, precedents_json, est_json, purchase_ceiling_cny,
                              resurfaced_reason, feedback_adjustments_json, tags_json, warn_tags_json
                       FROM recommendations WHERE product_key = ? ORDER BY run_date DESC LIMIT 1"#,
                )
                .bind(product_key)
                .fetch_optional(self.db.pool())
                .await?
            }
        };

        let latest_dec = sqlx::query(
            r#"SELECT action, reason_code FROM decisions
               WHERE product_key = ? AND undone = 0
               ORDER BY decided_at DESC LIMIT 1"#,
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let current_decision = latest_dec.as_ref().map(|r| r.get::<String, _>("action"));
        let current_decision_reason = latest_dec
            .as_ref()
            .and_then(|r| r.get::<Option<String>, _>("reason_code"))
            .map(|c| pass_reason_label(Some(&c)));

        let latest_rep = sqlx::query(
            r#"SELECT verdict, verdict_label FROM research_reports
               WHERE product_key = ? AND is_orphan_draft = 0
               ORDER BY version DESC LIMIT 1"#,
        )
        .bind(product_key)
        .fetch_optional(self.db.pool())
        .await?;
        let has_research_report = latest_rep.is_some();
        let latest_verdict = latest_rep.as_ref().map(|r| r.get::<String, _>("verdict"));
        let latest_verdict_label = latest_rep
            .as_ref()
            .map(|r| r.get::<String, _>("verdict_label"));

        let price_rub = latest.and_then(|s| s.get::<Option<f64>, _>("price_rub"));
        let price_cny = price_rub.map(|p| (p / fx_rub_per_cny).round());
        let sales_30d = latest.and_then(|s| s.get::<Option<i64>, _>("sales_30d"));
        let rating = latest.and_then(|s| s.get::<Option<f64>, _>("rating"));
        let sellers = latest.and_then(|s| s.get::<Option<i64>, _>("sellers"));

        let delta_sales_pct = match (
            sales_30d,
            prev.and_then(|s| s.get::<Option<i64>, _>("sales_30d")),
        ) {
            (Some(a), Some(b)) if b > 0 => Some((((a - b) as f64 / b as f64) * 1000.0).round() / 10.0),
            _ => None,
        };
        let delta_price_rub = match (
            price_rub,
            prev.and_then(|s| s.get::<Option<f64>, _>("price_rub")),
        ) {
            (Some(a), Some(b)) => Some((a - b).round()),
            _ => None,
        };
        let delta_sellers = match (
            sellers,
            prev.and_then(|s| s.get::<Option<i64>, _>("sellers")),
        ) {
            (Some(a), Some(b)) => Some(a - b),
            _ => None,
        };
        let delta_rating = match (
            rating,
            prev.and_then(|s| s.get::<Option<f64>, _>("rating")),
        ) {
            (Some(a), Some(b)) => Some(((a - b) * 100.0).round() / 100.0),
            _ => None,
        };

        let watch_days = watch_added_at.and_then(|dt| {
            let today = Utc::now().date_naive();
            NaiveDate::parse_from_str(&dt[..10.min(dt.len())], "%Y-%m-%d")
                .ok()
                .map(|d| (today - d).num_days().max(0))
        });

        let image_urls: Vec<String> =
            serde_json::from_str(&prod.get::<String, _>("image_urls")).unwrap_or_default();
        let cached_images: Vec<String> =
            serde_json::from_str(&prod.get::<String, _>("cached_images")).unwrap_or_default();
        let title_zh: Option<String> = prod.get("title_zh");

        let data_incomplete =
            price_rub.is_none() || sales_30d.is_none() || (image_urls.is_empty() && cached_images.is_empty());

        Ok(Some(ExploreCardItem {
            product_key: product_key.to_string(),
            sku: prod.get("sku"),
            ozon_url: prod.get("ozon_url"),
            title_ru: prod.get("title_ru"),
            title_zh,
            category: prod.get("category"),
            image_urls,
            cached_images,
            is_watchlisted,
            watch_days,
            watch_overdue: watch_days.map(|d| d >= watch_remind_days).unwrap_or(false),
            delta_sales_pct,
            delta_price_rub,
            delta_sellers,
            delta_rating,
            price_rub,
            price_cny,
            sales_30d,
            sales_growth_pct: latest.and_then(|s| s.get("sales_growth_pct")),
            revenue_30d_rub: latest.and_then(|s| s.get("revenue_30d_rub")),
            rating,
            reviews: latest.and_then(|s| s.get("reviews")),
            launch_date: prod.get("launch_date"),
            weight_g: prod.get("weight_g"),
            seller_type: prod.get("seller_type"),
            fulfillment: prod.get("fulfillment"),
            gross_margin_pct: latest.and_then(|s| s.get("gross_margin_pct")),
            purchase_ceiling_cny: rec.as_ref().and_then(|r| r.get("purchase_ceiling_cny")),
            tier: rec
                .as_ref()
                .map(|r| r.get::<String, _>("tier"))
                .unwrap_or_else(|| "watch".to_string()),
            total_score: rec
                .as_ref()
                .map(|r| r.get::<f64, _>("total_score"))
                .unwrap_or(0.0),
            scores: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("scores_json")).ok()),
            core_keyword: rec.as_ref().and_then(|r| {
                r.get::<Option<String>, _>("core_keyword_json")
                    .and_then(|s| serde_json::from_str(&s).ok())
            }),
            long_tail: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("long_tail_json")).ok())
                .unwrap_or_default(),
            reasons: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("reasons_json")).ok())
                .unwrap_or_default(),
            risks: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("risks_json")).ok())
                .unwrap_or_default(),
            precedents: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("precedents_json")).ok())
                .unwrap_or_default(),
            est: rec.as_ref().and_then(|r| {
                r.get::<Option<String>, _>("est_json")
                    .and_then(|s| serde_json::from_str(&s).ok())
            }),
            resurfaced_reason: rec.as_ref().and_then(|r| r.get("resurfaced_reason")),
            feedback_adjustments: rec
                .as_ref()
                .and_then(|r| {
                    serde_json::from_str(&r.get::<String, _>("feedback_adjustments_json")).ok()
                })
                .unwrap_or_default(),
            tags: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("tags_json")).ok())
                .unwrap_or_default(),
            warn_tags: rec
                .as_ref()
                .and_then(|r| serde_json::from_str(&r.get::<String, _>("warn_tags_json")).ok())
                .unwrap_or_default(),
            current_decision,
            current_decision_reason,
            has_research_report,
            latest_verdict,
            latest_verdict_label,
            data_incomplete,
        }))
    }
}

fn extract_search_tokens(queries: &[Option<&str>]) -> Vec<String> {
    let mut set = HashSet::new();
    for q in queries.iter().flatten() {
        let lower = q.to_lowercase();
        for part in lower.split(|c: char| !c.is_alphanumeric()) {
            let trimmed = part.trim();
            if trimmed.chars().count() >= 2 {
                set.insert(trimmed.to_string());
            }
            // For Chinese phrases without spaces, also add 2-char bigrams for fuzzy match
            let chars: Vec<char> = trimmed.chars().collect();
            if chars.len() >= 3 && chars.iter().any(|c| *c as u32 >= 0x4E00) {
                for w in chars.windows(2) {
                    set.insert(w.iter().collect());
                }
            }
        }
    }
    set.into_iter().collect()
}

// Keep unused Sqlite type warning clean if needed
#[allow(dead_code)]
type _DbMarker = Sqlite;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::MemorySecretStore;

    async fn setup_service() -> AppService {
        let db = Database::open_in_memory().await.unwrap();
        let secrets = Arc::new(MemorySecretStore::new());
        AppService::new(db, secrets, None, crate::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC))
    }

    fn sample_rec_item(sku: &str, title_zh: &str) -> RecItemInput {
        RecItemInput {
            product_key: format!("ozon:{sku}"),
            sku: sku.to_string(),
            ozon_url: Some(format!("https://www.ozon.ru/product/{sku}/")),
            title_ru: format!("Ночник проектор {sku}"),
            title_zh: Some(title_zh.to_string()),
            category: Some("Lighting".to_string()),
            image_urls: vec!["https://cdn.example.com/1.jpg".to_string()],
            price_rub: Some(1290.0),
            sales_30d: Some(1500),
            sales_growth_pct: Some(85.0),
            revenue_30d_rub: Some(1935000.0),
            rating: Some(4.8),
            reviews: Some(96),
            launch_date: Some("2026-09-20".to_string()),
            weight_g: Some(380.0),
            seller_type: Some("cross_border".to_string()),
            fulfillment: Some("realFBS".to_string()),
            gross_margin_pct: Some(34.0),
            core_keyword: Some(CoreKeyword {
                ru: "проектор звездного неба".to_string(),
                zh: Some("星空投影灯".to_string()),
                monthly_searches: Some(94000),
                search_growth_pct: Some(41.0),
                market_space: Some(112.0),
                concentration_pct: Some(31.0),
                return_rate_pct: Some(17.0),
                avg_price_rub: Some(1450.0),
            }),
            long_tail: vec![],
            scores: DimensionScores {
                demand: 4.0,
                trend: 4.0,
                comp: 4.0,
                proof: 5.0,
                after: 2.0,
                window: 5.0,
                ship: 4.0,
            },
            total_score: 4.0,
            tier: "main".to_string(),
            reasons: vec!["月搜 9.4 万，已有 5 个跨境新链接月销破千".to_string()],
            risks: vec!["含纽扣电池需带电渠道".to_string()],
            precedents: vec![],
            est: None,
            resurfaced_reason: None,
            feedback_adjustments: vec![],
            tags: vec!["常青礼品".to_string()],
            warn_tags: vec!["含纽扣电池".to_string()],
        }
    }

    #[tokio::test]
    async fn test_recommendations_decisions_and_pass_validation() {
        let svc = setup_service().await;

        let saved = svc
            .save_recommendations(
                SaveRecommendationsRequest {
                    run_date: "2026-12-15".to_string(),
                    skill_version: "2.0".to_string(),
                    requested: 2,
                    items: vec![
                        sample_rec_item("1001", "宇航员星空灯"),
                        sample_rec_item("1002", "磁吸厨房计时器"),
                    ],
                    rejected_hot: vec![],
                    funnel: Some(SelectionFunnel {
                        categories: Some(194),
                        products: Some(1174),
                        reviewed: Some(200),
                        candidates: Some(64),
                        keywords_checked: Some(28),
                        selected: Some(2),
                    }),
                    notes: vec!["起量日：2027-01-26".to_string()],
                    insight: None,
                },
                "test",
            )
            .await
            .unwrap();
        assert_eq!(saved.saved_count, 2);

        // Pass without reason MUST fail
        let err = svc
            .submit_decision(DecisionInput {
                product_key: "ozon:1001".to_string(),
                action: "pass".to_string(),
                reason_code: None,
                reason_note: None,
            })
            .await
            .unwrap_err();
        assert_eq!(err.code(), "VALIDATION");

        // Pass with "other" but empty note MUST fail
        let err2 = svc
            .submit_decision(DecisionInput {
                product_key: "ozon:1001".to_string(),
                action: "pass".to_string(),
                reason_code: Some("other".to_string()),
                reason_note: Some("   ".to_string()),
            })
            .await
            .unwrap_err();
        assert_eq!(err2.code(), "VALIDATION");

        // Pass with ip_risk succeeds and populates exclude_keywords
        svc.submit_decision(DecisionInput {
            product_key: "ozon:1001".to_string(),
            action: "pass".to_string(),
            reason_code: Some("ip_risk".to_string()),
            reason_note: None,
        })
        .await
        .unwrap();

        let ctx = svc.get_run_context("daily", "test").await.unwrap();
        assert!(ctx.exclude.iter().any(|e| e.product_key == "ozon:1001"));
        assert!(ctx
            .exclude_keywords
            .iter()
            .any(|k| k.ru == "проектор звездного неба"));

        // Undo brings ozon:1001 back into today's queue
        svc.undo_last_decision().await.unwrap();
        let q = svc.get_today_queue().await.unwrap();
        assert_eq!(q.items.len(), 2);
    }

    #[tokio::test]
    async fn test_research_queue_lease_token_dedupe_and_orphan_draft() {
        let svc = setup_service().await;
        svc.save_recommendations(
            SaveRecommendationsRequest {
                run_date: "2026-12-15".to_string(),
                skill_version: "2.0".to_string(),
                requested: 1,
                items: vec![sample_rec_item("2001", "全光谱补光灯")],
                rejected_hot: vec![],
                funnel: None,
                notes: vec![],
                insight: None,
            },
            "test",
        )
        .await
        .unwrap();

        // Enqueue once succeeds; second enqueue returns Conflict (partial unique index!)
        let t1 = svc
            .enqueue_research_task("ozon:2001", 0, None)
            .await
            .unwrap();
        let dup = svc.enqueue_research_task("ozon:2001", 0, None).await;
        assert!(matches!(dup, Err(CoreError::Conflict(_))));

        // Worker 1 claims
        let c1 = svc
            .claim_research_task("worker-1", 900, "mcp")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(c1.task_id, t1.task_id);

        // Worker 2 tries to claim -> gets None (max_running = 1)
        let c2 = svc
            .claim_research_task("worker-2", 900, "mcp")
            .await
            .unwrap();
        assert!(c2.is_none());

        // Heartbeat with valid token succeeds
        svc.heartbeat_research_task(&c1.task_id, &c1.lease_token, "benchmark", 35, "mcp")
            .await
            .unwrap();

        // Stale token submit fails with LEASE_LOST and stores orphan draft
        let stale_res = svc
            .submit_research_report(
                &c1.task_id,
                "lt_stale_token",
                json!({"verdict": "try", "verdict_label": "小批量试", "one_liner": "stale draft"}),
                "# Stale".to_string(),
                "mcp",
            )
            .await
            .unwrap_err();
        assert_eq!(stale_res.code(), "LEASE_LOST");

        // Valid token submit succeeds as v1
        let ok_res = svc
            .submit_research_report(
                &c1.task_id,
                &c1.lease_token,
                json!({"verdict": "go", "verdict_label": "做", "one_liner": "good product"}),
                "# Good".to_string(),
                "mcp",
            )
            .await
            .unwrap();
        assert_eq!(ok_res.version, 1);

        let reps = svc.list_reports_for_product("ozon:2001").await.unwrap();
        assert_eq!(reps.len(), 2);
        assert!(!reps[0].is_orphan_draft);
        assert_eq!(reps[0].version, 1);
        assert!(reps[1].is_orphan_draft);
    }

    #[tokio::test]
    async fn test_session_lock_and_credential_allowlist() {
        let svc = setup_service().await;

        // Acquire lock
        let lock = svc
            .acquire_session_lock("seerfar", "daily-1", 600, "mcp")
            .await
            .unwrap();
        assert!(lock.acquired);

        // Second holder gets LOCK_HELD
        let err = svc
            .acquire_session_lock("seerfar", "research-2", 600, "mcp")
            .await
            .unwrap_err();
        assert_eq!(err.code(), "LOCK_HELD");

        // Release and re-acquire
        assert!(svc
            .release_session_lock("seerfar", "daily-1", "mcp")
            .await
            .unwrap());
        let lock2 = svc
            .acquire_session_lock("seerfar", "research-2", 600, "mcp")
            .await
            .unwrap();
        assert!(lock2.acquired);

        // Credential allowlist blocks dianxiaomi & google_drive!
        let denied = svc
            .get_credential_for_mcp("dianxiaomi", "mcp")
            .await
            .unwrap_err();
        assert_eq!(denied.code(), "UNAUTHORIZED");

        svc.save_seerfar_credential(SeerfarCredential {
            username: "sub_user".to_string(),
            password: "secret_password".to_string(),
        })
        .await
        .unwrap();
        let got = svc.get_credential_for_mcp("seerfar", "mcp").await.unwrap();
        assert_eq!(got.username, "sub_user");

        // Audit log must record access without leaking password
        let logs = svc.list_audit_log(Some("get_credential"), 10).await.unwrap();
        assert!(!logs.is_empty());
        assert!(!format!("{logs:?}").contains("secret_password"));
    }

    #[tokio::test]
    async fn test_inventory_search_prioritizes_slow_moving_clearance() {
        let svc = setup_service().await;
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO dxm_items (sku_code, cn_name, category_name, available_stock, reference_price_cny, sku_status, dangerous_type, updated_at)
               VALUES ('SKU-NORM', '宇航员星空投影灯常规款', '灯具', 50, 25.0, 'on_sale', 'none', ?),
                      ('SKU-SLOW', '宇航员星空投影灯定时款', '灯具', 240, 21.5, 'slow_moving', 'none', ?)"#,
        )
        .bind(&now)
        .bind(&now)
        .execute(svc.db().pool())
        .await
        .unwrap();

        let matches = svc
            .search_inventory(Some("星空投影灯"), None, None, Some("灯具"), None, 5, "mcp")
            .await
            .unwrap();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].sku_code, "SKU-SLOW");
        assert_eq!(matches[0].sku_status, "slow_moving");
    }

    #[tokio::test]
    async fn test_v2_1_history_passed_pool_and_html_export() {
        let svc = setup_service().await;
        svc.save_recommendations(
            SaveRecommendationsRequest {
                run_date: "2026-12-14".to_string(),
                skill_version: "2.1".to_string(),
                requested: 2,
                items: vec![
                    sample_rec_item("5834404163", "星空投影夜灯"),
                    sample_rec_item("5949308867", "无线燃油抽油泵"),
                ],
                rejected_hot: vec![RejectedHotItem {
                    category: "羽绒服".to_string(),
                    evidence: "退货率 51%".to_string(),
                    reason: "尺码退货极高".to_string(),
                }],
                funnel: Some(SelectionFunnel {
                    categories: Some(155),
                    products: Some(1220),
                    reviewed: Some(300),
                    candidates: Some(43),
                    keywords_checked: Some(20),
                    selected: Some(2),
                }),
                notes: vec!["测试时间判断说明".to_string()],
                insight: Some(json!({
                    "headline": "Ozon 订单高增，轻小件窗口开启",
                    "subline": "Q3 订单 +76%，需严守 500g / 1500₽ 物流线",
                    "kpis": [{"value": "+42%", "label": "Q3 GMV 同比"}]
                })),
            },
            "test",
        )
        .await
        .unwrap();

        // Mark one product as passed, verify passed pool & restore
        svc.submit_decision(DecisionInput {
            product_key: "ozon:5949308867".to_string(),
            action: "pass".to_string(),
            reason_code: Some("low_margin".to_string()),
            reason_note: None,
        })
        .await
        .unwrap();

        let passed = svc.list_passed_pool(20).await.unwrap();
        assert_eq!(passed.len(), 1);
        assert_eq!(passed[0].reason_label, "利润不够");

        // Today queue keeps full all_items (2) while undecided items has 1
        let q = svc.get_today_queue().await.unwrap();
        assert_eq!(q.all_items.len(), 2);
        assert_eq!(q.items.len(), 1);

        // Restore passed item
        svc.restore_passed_item("ozon:5949308867").await.unwrap();
        assert!(svc.list_passed_pool(20).await.unwrap().is_empty());

        // History runs & insight archive
        let runs = svc.list_rec_runs(10).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert!(runs[0].has_insight);
        let detail = svc.get_rec_run_detail("2026-12-14").await.unwrap();
        assert_eq!(detail.items.len(), 2);
        assert_eq!(detail.items[0].tags, vec!["常青礼品".to_string()]);
        let insights = svc.list_insight_history(10).await.unwrap();
        assert_eq!(insights.len(), 1);

        // Offline HTML export
        let dir = tempfile::tempdir().unwrap();
        let exported = svc
            .export_run_html_report("2026-12-14", dir.path())
            .await
            .unwrap();
        assert_eq!(exported.item_count, 2);
        assert!(exported.size_bytes > 5000);
        assert!(std::path::Path::new(&exported.file_path).exists());
    }
}
