use ozon_sel_core::error::CoreError;
use ozon_sel_core::models::{SaveRecommendationsRequest, SnapshotInputItem};
use ozon_sel_core::service::AppService;
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

#[cfg(test)]
pub(crate) const TOOLS: &[&str] = &[
    "ping", "get_run_context", "get_selection_preferences", "get_credential",
    "acquire_session_lock", "release_session_lock", "save_snapshots",
    "save_recommendations", "claim_research_task", "heartbeat_research_task",
    "submit_research_report", "fail_research_task", "search_inventory",
    "get_product_history", "get_feedback_summary", "report_run_status",
];

/// Long-lived transports never own the database. Resolve the current workspace
/// on *every* request, including requests on connections opened before logout.
#[derive(Default, Clone)]
pub struct McpAccess(Arc<RwLock<Option<AppService>>>);

impl McpAccess {
    pub fn activate(&self, service: AppService) -> Result<(), CoreError> {
        let mut slot = self.0.write().map_err(|_| CoreError::AuthRequired)?;
        service.session().check()?;
        if slot.is_some() {
            return Err(CoreError::Conflict("已有活动工作区".into()));
        }
        *slot = Some(service);
        Ok(())
    }

    pub fn lock(&self) {
        if let Ok(mut slot) = self.0.write() {
            if let Some(service) = slot.take() {
                service.session().revoke();
            }
        }
    }

    pub(crate) fn current(&self) -> Option<AppService> {
        self.0.read().ok()?.as_ref().filter(|s| s.session().active()).cloned()
    }
}

impl From<AppService> for McpAccess {
    fn from(service: AppService) -> Self {
        Self(Arc::new(RwLock::new(Some(service))))
    }
}

pub(crate) fn login_required() -> Value {
    json!(CoreError::AuthRequired.to_envelope())
}

/// Dispatches any of the 16 `ozon-selection` MCP tools directly against `AppService`,
/// returning JSON payloads strictly conforming to `references/mcp-contract.md`.
pub async fn dispatch_tool(
    service: &AppService,
    tool_name: &str,
    args: Value,
    caller: &str,
) -> Value {
    let result = service.session().run(dispatch_inner(service, tool_name, args, caller)).await;
    match result.and_then(|v| v) {
        Ok(val) => val,
        Err(err) => serde_json::to_value(err.to_envelope()).unwrap_or_else(|_| {
            json!({
                "error": { "code": "INTERNAL", "message": "Failed to serialize error" }
            })
        }),
    }
}

async fn dispatch_inner(
    service: &AppService,
    tool_name: &str,
    args: Value,
    caller: &str,
) -> Result<Value, CoreError> {
    let _access = service.authorize_assistant(caller, tool_name).await?;
    match tool_name {
        "ping" => {
            let res = service.ping(caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "get_run_context" => {
            let purpose = args["purpose"].as_str().unwrap_or("daily");
            let res = service.get_run_context(purpose, caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "get_selection_preferences" => {
            let res = service.get_selection_preferences(caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "get_credential" => {
            let system = args["system"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("system is required".to_string()))?;
            let res = service.get_credential_for_mcp(system, caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "acquire_session_lock" => {
            let system = args["system"].as_str().unwrap_or("seerfar");
            let holder = args["holder"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("holder is required".to_string()))?;
            let ttl = args["ttl_seconds"].as_i64().unwrap_or(2700);
            let res = service
                .acquire_session_lock(system, holder, ttl, caller)
                .await?;
            Ok(serde_json::to_value(res)?)
        }
        "release_session_lock" => {
            let system = args["system"].as_str().unwrap_or("seerfar");
            let holder = args["holder"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("holder is required".to_string()))?;
            let released = service.release_session_lock(system, holder, caller).await?;
            Ok(json!({ "ok": true, "released": released }))
        }
        "save_snapshots" => {
            let run_date = args["run_date"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("run_date is required".to_string()))?;
            let items: Vec<SnapshotInputItem> = serde_json::from_value(args["items"].clone())
                .map_err(|e| CoreError::Validation(format!("Invalid items: {e}")))?;
            let count = service.save_snapshots(run_date, items, caller).await?;
            Ok(json!({ "ok": true, "saved_count": count }))
        }
        "save_recommendations" => {
            let req: SaveRecommendationsRequest = serde_json::from_value(args)
                .map_err(|e| CoreError::Validation(format!("Invalid recommendation payload: {e}")))?;
            let res = service.save_recommendations(req, caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "claim_research_task" => {
            let worker_id = args["worker_id"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("worker_id is required".to_string()))?;
            let lease_seconds = args["lease_seconds"].as_i64().unwrap_or(900);
            let res = service
                .claim_research_task(worker_id, lease_seconds, caller)
                .await?;
            Ok(serde_json::to_value(res)?)
        }
        "heartbeat_research_task" => {
            let task_id = args["task_id"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("task_id is required".to_string()))?;
            let lease_token = args["lease_token"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("lease_token is required".to_string()))?;
            let step = args["step"].as_str().unwrap_or("working");
            let progress_pct = args["progress_pct"].as_i64().unwrap_or(10);
            let res = service
                .heartbeat_research_task(task_id, lease_token, step, progress_pct, caller)
                .await?;
            Ok(serde_json::to_value(res)?)
        }
        "submit_research_report" => {
            let task_id = args["task_id"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("task_id is required".to_string()))?;
            let lease_token = args["lease_token"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("lease_token is required".to_string()))?;
            let report = args["report"].clone();
            let markdown = args["markdown"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("markdown is required".to_string()))?
                .to_string();
            let res = service
                .submit_research_report(task_id, lease_token, report, markdown, caller)
                .await?;
            Ok(serde_json::to_value(res)?)
        }
        "fail_research_task" => {
            let task_id = args["task_id"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("task_id is required".to_string()))?;
            let lease_token = args["lease_token"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("lease_token is required".to_string()))?;
            let code = args["code"].as_str().unwrap_or("UNKNOWN");
            let error = args["error"].as_str().unwrap_or("Unknown error");
            let retryable = args["retryable"].as_bool().unwrap_or(true);
            let status = service
                .fail_research_task(task_id, lease_token, code, error, retryable, caller)
                .await?;
            Ok(json!({ "ok": true, "status": status }))
        }
        "search_inventory" => {
            let query_zh = args["query_zh"].as_str();
            let query_ru = args["query_ru"].as_str();
            let query_en = args["query_en"].as_str();
            let category = args["category"].as_str();
            let image_url = args["image_url"].as_str();
            let limit = args["limit"].as_u64().unwrap_or(10) as usize;
            let res = service
                .search_inventory(query_zh, query_ru, query_en, category, image_url, limit, caller)
                .await?;
            Ok(serde_json::to_value(res)?)
        }
        "get_product_history" => {
            let product_key = args["product_key"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("product_key is required".to_string()))?;
            let days = args["days"].as_i64().unwrap_or(365);
            let res = service.get_product_history(product_key, days, caller).await?;
            Ok(serde_json::to_value(res)?)
        }
        "get_feedback_summary" => {
            let res = service.get_feedback_summary().await?;
            let _ = service
                .log_audit(caller, "get_feedback_summary", None, "ok", None)
                .await;
            Ok(serde_json::to_value(res)?)
        }
        "report_run_status" => {
            let run_type = args["run_type"].as_str().unwrap_or("daily");
            let run_date = args["run_date"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("run_date is required".to_string()))?;
            let status = args["status"]
                .as_str()
                .ok_or_else(|| CoreError::Validation("status is required".to_string()))?;
            let message = args["message"].as_str();
            service
                .report_run_status(run_type, run_date, status, message, caller)
                .await?;
            Ok(json!({ "ok": true }))
        }
        other => Err(CoreError::NotFound(format!("Unknown MCP tool: {other}"))),
    }
}
