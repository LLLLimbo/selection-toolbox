use crate::dispatcher::dispatch_tool;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use ozon_sel_core::service::AppService;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;

#[derive(Clone)]
pub struct HttpMcpState {
    pub service: AppService,
    pub bearer_token: String,
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: String,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

/// Validates Origin header to prevent DNS rebinding (Section 8.2).
fn is_origin_allowed(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok()) else {
        // Non-browser local clients (CLI/Antigravity) may omit Origin
        return true;
    };
    origin.starts_with("http://127.0.0.1")
        || origin.starts_with("http://localhost")
        || origin.starts_with("tauri://localhost")
}

/// Validates `Authorization: Bearer <token>`.
fn is_authorized(headers: &HeaderMap, expected: &str) -> bool {
    let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(provided) = auth.strip_prefix("Bearer ") else {
        return false;
    };
    provided == expected
}

async fn handle_mcp_http(
    State(state): State<HttpMcpState>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> (StatusCode, Json<JsonRpcResponse>) {
    let id = req.id.unwrap_or(Value::Null);
    if !is_origin_allowed(&headers) {
        return (
            StatusCode::FORBIDDEN,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(json!({"code": -32001, "message": "Forbidden Origin header"})),
            }),
        );
    }
    if !is_authorized(&headers, &state.bearer_token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(json!({"code": -32002, "message": "Missing or invalid Bearer token"})),
            }),
        );
    }

    let _ = req.jsonrpc;
    match req.method.as_str() {
        "initialize" => (
            StatusCode::OK,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: Some(json!({
                    "protocolVersion": "2025-03-26",
                    "serverInfo": { "name": "ozon-selection", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "tools": {} }
                })),
                error: None,
            }),
        ),
        "tools/call" => {
            let name = req.params["name"].as_str().unwrap_or("");
            let args = req.params["arguments"].clone();
            let output = dispatch_tool(&state.service, name, args, "antigravity-http").await;
            let is_err = output.get("error").is_some();
            (
                StatusCode::OK,
                Json(JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id,
                    result: Some(json!({
                        "content": [{ "type": "text", "text": output.to_string() }],
                        "isError": is_err
                    })),
                    error: None,
                }),
            )
        }
        other => (
            StatusCode::OK,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(json!({"code": -32601, "message": format!("Method not found: {other}")})),
            }),
        ),
    }
}

/// Optional localhost-only (`127.0.0.1`) Streamable HTTP fallback server (Section 6.2 & 8.2).
pub async fn run_http_fallback_server(
    port: u16,
    service: AppService,
    bearer_token: String,
) -> anyhow::Result<()> {
    let state = HttpMcpState {
        service,
        bearer_token,
    };
    let app = Router::new()
        .route("/mcp", post(handle_mcp_http))
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("MCP localhost HTTP fallback listening on http://{}", addr);
    axum::serve(listener, app).await?;
    Ok(())
}
