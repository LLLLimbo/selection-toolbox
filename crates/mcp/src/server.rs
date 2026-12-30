use crate::dispatcher::dispatch_tool;
use crate::ipc::{call_bound, BIND};
use ozon_sel_core::error::CoreError;
use ozon_sel_core::integrations::Assistant;
use async_trait::async_trait;
use ozon_sel_core::service::AppService;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, Content, Implementation, ServerCapabilities, ServerInfo};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::OnceCell;

#[async_trait]
pub trait ToolExecutor: Send + Sync {
    async fn execute(&self, tool_name: &str, args: Value) -> Value;
}

/// A process is pinned to the first session that grants access. A stale
/// call must neither refresh its credentials nor be replayed in a new session.
pub struct IpcToolExecutor {
    assistant: Assistant,
    endpoint: String,
    token: String,
    connection: String,
    ticket: OnceCell<String>,
}

impl IpcToolExecutor {
    pub fn new(endpoint: String, assistant: Assistant, connection: String, token: String) -> Self {
        Self {assistant,endpoint,token,connection,ticket: OnceCell::new()}
    }

    async fn send(&self, grant: &str, name: &str, args: Value) -> Value {
        call_bound(self.assistant, &self.endpoint, &self.token, &self.connection, grant, name, args)
            .await.unwrap_or_else(|err| json!(err.to_envelope()))
    }
}

#[async_trait]
impl ToolExecutor for IpcToolExecutor {
    async fn execute(&self, tool_name: &str, args: Value) -> Value {
        if self.connection.is_empty() || self.token.is_empty() || tool_name == BIND {
            return json!(CoreError::AuthRequired.to_envelope());
        }
        let ticket = self.ticket.get_or_try_init(|| async {
            let reply = self.send("", BIND, json!({})).await;
            if let Some(ticket) = reply["grant"].as_str().filter(|s| !s.is_empty()) {
                Ok(ticket.to_owned())
            } else if reply.get("error").is_some() {
                Err(reply)
            } else {
                Err(json!(CoreError::AuthRequired.to_envelope()))
            }
        }).await;
        match ticket {
            Ok(ticket) => self.send(ticket, tool_name, args).await,
            Err(e) => e,
        }
    }
}

/// Executes MCP tools directly against an in-process `AppService` (used in tests).
pub struct DirectToolExecutor {
    service: AppService,
}

impl DirectToolExecutor {
    pub fn new(service: AppService) -> Self {
        Self { service }
    }
}

#[async_trait]
impl ToolExecutor for DirectToolExecutor {
    async fn execute(&self, tool_name: &str, args: Value) -> Value {
        dispatch_tool(&self.service, tool_name, args, Assistant::Antigravity.stdio_caller()).await
    }
}

// ============================================================
// Tool Parameter Schemas (matching references/mcp-contract.md)
// ============================================================

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetRunContextParams {
    /// Context purpose: "daily" or "research"
    pub purpose: String,
    /// Daily only. [] starts a run. A list with attempt_id previews these SKUs without saving.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<Vec<DailyCandidateParams>>,
    /// Reuse the ID from the initial daily context for every preview and save in this run.
    pub attempt_id: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct DailyCandidateParams {
    /// Exact ozon:<sku>
    pub product_key: String,
    pub sku: String,
    pub sales_30d: Option<i64>,
    /// Canonical product category ID, preferably a child.
    pub category_id: Option<String>,
    /// Exact category path if no ID is available.
    pub category: Option<String>,
    pub core_keyword_ru: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetCredentialParams {
    /// Target system (v1 allowlist: "seerfar" only)
    pub system: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct AcquireSessionLockParams {
    /// System name, fixed to "seerfar"
    pub system: String,
    /// Unique worker/run holder identifier
    pub holder: String,
    /// Lease duration in seconds
    pub ttl_seconds: i64,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ReleaseSessionLockParams {
    /// System name, fixed to "seerfar"
    pub system: String,
    /// Holder identifier that acquired the lock
    pub holder: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SaveSnapshotsParams {
    /// Date in YYYY-MM-DD format
    pub run_date: String,
    /// Array of watchlist product snapshots
    pub items: Vec<Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SaveRecommendationsParams {
    /// ID issued by get_run_context for this daily selection.
    pub attempt_id: Option<String>,
    /// Stable across identical retries. Use a new ID for a supplement.
    pub batch_id: Option<String>,
    /// Date in YYYY-MM-DD format
    pub run_date: String,
    /// Skill version string (e.g. "2.0")
    pub skill_version: String,
    /// Requested number of recommendations N
    pub requested: i64,
    /// RecItem objects with product_key, sku, sales_30d, canonical category_id, scores and tier.
    pub items: Vec<Value>,
    /// Rejected hot categories/products
    #[serde(default)]
    pub rejected_hot: Vec<Value>,
    /// Funnel statistics object
    pub funnel: Option<Value>,
    /// Run notes array
    #[serde(default)]
    pub notes: Vec<String>,
    /// Optional periodic market insight payload
    pub insight: Option<Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ClaimResearchTaskParams {
    /// Worker identifier. In WorkBuddy reuse the current Seerfar lock holder for up to five sequential tasks.
    pub worker_id: String,
    /// Lease duration in seconds (recommended: 900)
    pub lease_seconds: i64,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct HeartbeatResearchTaskParams {
    pub task_id: String,
    pub lease_token: String,
    pub step: String,
    pub progress_pct: i64,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SubmitResearchReportParams {
    pub task_id: String,
    pub lease_token: String,
    /// Structured report JSON matching references/report-schema.md
    pub report: Value,
    /// Human-readable markdown report for Google Drive archive
    pub markdown: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct FailResearchTaskParams {
    pub task_id: String,
    pub lease_token: String,
    pub code: String,
    pub error: String,
    pub retryable: bool,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct SearchInventoryParams {
    pub query_zh: Option<String>,
    pub query_ru: Option<String>,
    pub query_en: Option<String>,
    pub category: Option<String>,
    pub image_url: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetProductHistoryParams {
    pub product_key: String,
    pub days: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ReportRunStatusParams {
    /// Must match the attempt that saved today's report.
    pub attempt_id: Option<String>,
    pub run_type: String,
    pub run_date: String,
    pub status: String,
    pub message: Option<String>,
}

// ============================================================
// rmcp ServerHandler Implementation
// ============================================================

#[derive(Clone)]
pub struct OzonSelectionMcpServer {
    executor: Arc<dyn ToolExecutor>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl OzonSelectionMcpServer {
    pub fn new(executor: Arc<dyn ToolExecutor>) -> Self {
        Self {
            executor,
            tool_router: Self::tool_router(),
        }
    }

    async fn call_and_wrap(&self, tool_name: &str, args: Value) -> CallToolResult {
        let out = self.executor.execute(tool_name, args).await;
        let is_err = out.get("error").is_some();
        let text = serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_string());
        if is_err {
            CallToolResult::error(vec![Content::text(text)])
        } else {
            CallToolResult::success(vec![Content::text(text)])
        }
    }
}

#[tool_router]
impl OzonSelectionMcpServer {
    #[tool(description = "Check whether the Ozon Selection desktop client and SQLite database are online.")]
    async fn ping(&self) -> CallToolResult {
        self.call_and_wrap("ping", json!({})).await
    }

    #[tool(description = "For daily selection start with candidates=[] for attempt_id and daily_plan. Preview candidates with attempt_id. Fetch run context including settings.scoring, effective_scoring_weights, exclusions, watchlist, already selling items, economics, calibration, feedback, and insight_due. Use these effective percentages for the entire run without further weight adjustments.")]
    async fn get_run_context(
        &self,
        Parameters(params): Parameters<GetRunContextParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("get_run_context", args).await
    }

    #[tool(description = "Fetch selection preferences including scoring mode and seven percentage weights, category scope whitelist, per-category quotas, and custom preference instructions.")]
    async fn get_selection_preferences(&self) -> CallToolResult {
        self.call_and_wrap("get_selection_preferences", json!({})).await
    }

    #[tool(description = "Read allowlisted login credential (Seerfar only). Every call is recorded in audit_log.")]
    async fn get_credential(
        &self,
        Parameters(params): Parameters<GetCredentialParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("get_credential", args).await
    }

    #[tool(description = "Acquire or renew the exclusive Seerfar session lock to prevent concurrent login kick-outs.")]
    async fn acquire_session_lock(
        &self,
        Parameters(params): Parameters<AcquireSessionLockParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("acquire_session_lock", args).await
    }

    #[tool(description = "Release the Seerfar session lock held by this worker.")]
    async fn release_session_lock(
        &self,
        Parameters(params): Parameters<ReleaseSessionLockParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("release_session_lock", args).await
    }

    #[tool(description = "Save today's refreshed metric snapshots for watchlisted products (idempotent on product_key + run_date).")]
    async fn save_snapshots(
        &self,
        Parameters(params): Parameters<SaveSnapshotsParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("save_snapshots", args).await
    }

    #[tool(description = "Save recommendations with attempt_id and batch_id. Returns item_results, added_count, updated_count and remaining capacity in daily_plan. Retry only with identical content.")]
    async fn save_recommendations(
        &self,
        Parameters(params): Parameters<SaveRecommendationsParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("save_recommendations", args).await
    }

    #[tool(description = "Atomically claim the highest-priority queued deep research task with a lease token. Returns null when queue is empty or concurrency limit is reached.")]
    async fn claim_research_task(
        &self,
        Parameters(params): Parameters<ClaimResearchTaskParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("claim_research_task", args).await
    }

    #[tool(description = "Extend the lease of an active research task and report step progress.")]
    async fn heartbeat_research_task(
        &self,
        Parameters(params): Parameters<HeartbeatResearchTaskParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("heartbeat_research_task", args).await
    }

    #[tool(description = "Submit a structured deep research report and markdown archive for a leased task.")]
    async fn submit_research_report(
        &self,
        Parameters(params): Parameters<SubmitResearchReportParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("submit_research_report", args).await
    }

    #[tool(description = "Report failure of a leased deep research task. LOCK_BUSY does not consume retry attempts.")]
    async fn fail_research_task(
        &self,
        Parameters(params): Parameters<FailResearchTaskParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("fail_research_task", args).await
    }

    #[tool(description = "Search the local Dianxiaomi warehouse inventory mirror for similar products, prioritizing slow-moving and clearance stock.")]
    async fn search_inventory(
        &self,
        Parameters(params): Parameters<SearchInventoryParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("search_inventory", args).await
    }

    #[tool(description = "Retrieve historical snapshots, recommendations, decisions, and prior research reports for a product.")]
    async fn get_product_history(
        &self,
        Parameters(params): Parameters<GetProductHistoryParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("get_product_history", args).await
    }

    #[tool(description = "Retrieve aggregated feedback hit rates by tier, category, price band, and 30-day pass reason distribution.")]
    async fn get_feedback_summary(&self) -> CallToolResult {
        self.call_and_wrap("get_feedback_summary", json!({})).await
    }

    #[tool(description = "Report final status (ok, partial, failed) with this daily run’s attempt_id.")]
    async fn report_run_status(
        &self,
        Parameters(params): Parameters<ReportRunStatusParams>,
    ) -> CallToolResult {
        let args = serde_json::to_value(params).unwrap_or_else(|_| json!({}));
        self.call_and_wrap("report_run_status", args).await
    }
}

#[tool_handler]
impl ServerHandler for OzonSelectionMcpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "ozon-selection",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "Ozon Smart Product Selection MCP bridge (ozon-selection). All data and credentials live securely in the desktop client.",
            )
    }
}
