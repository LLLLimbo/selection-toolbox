use crate::dispatcher::{dispatch_tool, login_required, McpAccess};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;
use subtle::ConstantTimeEq;

#[derive(Clone)]
pub struct HttpMcpState {
    pub access: McpAccess,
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
    let Some(header) = headers.get("origin") else {
        // Non-browser local clients (CLI/Antigravity) may omit Origin
        return true;
    };
    let Ok(origin) = header.to_str() else {
        return false;
    };
    let Ok(uri) = origin.parse::<axum::http::Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("http")
        && matches!(uri.host(), Some("127.0.0.1" | "localhost"))
        && uri.path() == "/"
        && uri.query().is_none()
        && !origin.contains('@')
}

/// Validates `Authorization: Bearer <token>`.
fn is_authorized(headers: &HeaderMap, expected: &str) -> bool {
    let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(provided) = auth.strip_prefix("Bearer ") else {
        return false;
    };
    !expected.is_empty() && bool::from(provided.as_bytes().ct_eq(expected.as_bytes()))
}

async fn handle_mcp_http(
    State(state): State<HttpMcpState>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> (StatusCode, HeaderMap, Json<JsonRpcResponse>) {
    let mut response_headers = HeaderMap::new();
    let id = req.id.unwrap_or(Value::Null);
    if !is_origin_allowed(&headers) {
        return (
            StatusCode::FORBIDDEN,
            response_headers,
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
            response_headers,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(json!({"code": -32002, "message": "Missing or invalid Bearer token"})),
            }),
        );
    }

    let _ = req.jsonrpc;
    let header = |key: &'static str| {
        headers
            .get(key)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let connection = header("x-ozon-connection");
    let proof = header("x-ozon-credential");
    let caller = "antigravity-http";
    if req.method == "initialize" {
        if let Ok(grant) = state.access.bind(caller, connection, proof) {
            if let Ok(value) = grant.parse() {
                response_headers.insert("mcp-session-id", value);
            }
        }
    }
    match req.method.as_str() {
        "initialize" => (
            StatusCode::OK,
            response_headers,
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
            let output =
                match state
                    .access
                    .admit(caller, connection, proof, header("mcp-session-id"))
                {
                    Ok(service) => {
                        let value = dispatch_tool(&service, name, args, caller).await;
                        if service.session().active() {
                            value
                        } else {
                            login_required()
                        }
                    }
                    Err(e) => json!(e.to_envelope()),
                };
            let is_err = output.get("error").is_some();
            (
                StatusCode::OK,
                response_headers,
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
            response_headers,
            Json(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(
                    json!({"code": -32601, "message": format!("Method not found: {other}")}),
                ),
            }),
        ),
    }
}

/// Optional localhost-only (`127.0.0.1`) Streamable HTTP fallback server (Section 6.2 & 8.2).
pub async fn run_http_fallback_server(
    port: u16,
    service: McpAccess,
    bearer_token: String,
) -> anyhow::Result<()> {
    let state = HttpMcpState {
        access: service,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bearer_auth_precedes_login_gate_on_every_tool() {
        let state = HttpMcpState {
            access: McpAccess::default(),
            bearer_token: "local".into(),
        };
        let mut headers = HeaderMap::new();
        let call = |name: &str, h| {
            handle_mcp_http(
                State(state.clone()),
                h,
                Json(JsonRpcRequest {
                    jsonrpc: None,
                    id: Some(json!(1)),
                    method: "tools/call".into(),
                    params: json!({"name":name, "arguments": {}}),
                }),
            )
        };
        assert_eq!(
            call("ping", headers.clone()).await.0,
            StatusCode::UNAUTHORIZED
        );
        headers.insert("authorization", "Bearer local".parse().unwrap());
        headers.insert("origin", "http://localhost.example.com".parse().unwrap());
        assert_eq!(call("ping", headers.clone()).await.0, StatusCode::FORBIDDEN);
        headers.insert("origin", "http://127.0.0.1:1234".parse().unwrap());
        let a = crate::test_links("a");
        for phase in 0..5 {
            if phase == 1 {
                state
                    .access
                    .activate(crate::service().await, a.0.clone())
                    .unwrap();
                let unbound = call("ping", headers.clone()).await.2 .0.result.unwrap();
                assert_eq!(unbound["isError"], true);
                headers.insert("x-ozon-connection", a.1.parse().unwrap());
                headers.insert("x-ozon-credential", a.2.parse().unwrap());
                let (_, response, _) = handle_mcp_http(
                    State(state.clone()),
                    headers.clone(),
                    Json(JsonRpcRequest {
                        jsonrpc: None,
                        id: Some(json!(1)),
                        method: "initialize".into(),
                        params: json!({}),
                    }),
                )
                .await;
                headers.insert("mcp-session-id", response["mcp-session-id"].clone());
                assert_eq!(
                    call("ping", headers.clone()).await.2 .0.result.unwrap()["isError"],
                    false
                );
                state.access.lock();
                continue;
            }
            if phase >= 3 {
                let links = if phase == 3 {
                    crate::test_links("b").0
                } else {
                    a.0.clone()
                };
                state
                    .access
                    .activate(crate::service().await, links)
                    .unwrap();
            }
            for &tool in crate::dispatcher::TOOLS {
                let reply = call(tool, headers.clone()).await.2 .0.result.unwrap();
                assert_eq!(reply["isError"], true);
                let body: Value =
                    serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap();
                assert_eq!(body["error"]["code"], "AUTH_REQUIRED", "{tool}");
            }
            state.access.lock();
        }
    }
}
