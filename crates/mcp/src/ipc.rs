use crate::dispatcher::{dispatch_tool, login_required, McpAccess};
use ozon_sel_core::error::{CoreError, CoreResult};
use ozon_sel_core::integrations::Assistant;
#[cfg(test)]
use ozon_sel_core::service::AppService;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[cfg(unix)]
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub token: String,
    pub tool: String,
    pub args: Value,
    #[serde(default = "default_caller")]
    pub caller: String,
}

fn default_caller() -> String {
    Assistant::Antigravity.stdio_caller().to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub payload: Value,
}

/// Returns the platform-specific local IPC endpoint address:
/// - macOS / Linux: `<app_data_dir>/ozon-selection-mcp.sock` (0600 permissions)
/// - Windows: `\\.\pipe\ozon-selection-mcp-<username>`
pub fn default_ipc_endpoint() -> String {
    let suffix = if cfg!(debug_assertions) { "-dev" } else { "" };
    #[cfg(unix)]
    {
        if let Some(dirs) = directories::ProjectDirs::from("com", "OzonSelection", "Toolbox") {
            let p = dirs
                .data_local_dir()
                .join(format!("ozon-selection-mcp{suffix}.sock"));
            return p.to_string_lossy().to_string();
        }
        let mut p = std::env::temp_dir();
        p.push(format!("ozon-selection-mcp{suffix}.sock"));
        p.to_string_lossy().to_string()
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
        let safe_user: String = user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        format!(r"\\.\pipe\ozon-selection-mcp-{safe_user}{suffix}")
    }
}

async fn handle_ipc_stream<S>(stream: S, access: McpAccess, expected_token: String)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();

    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let mut admitted = None;
        let mut resp = match serde_json::from_str::<IpcRequest>(&line) {
            Ok(req) => {
                if !constant_time_eq(req.token.as_bytes(), expected_token.as_bytes()) {
                    if let Some(service) = access.current() {
                        let _ = service
                            .session()
                            .run(service.log_audit(
                                "ipc",
                                "authenticate",
                                None,
                                "denied",
                                Some("Invalid IPC token"),
                            ))
                            .await;
                    }
                    IpcResponse {
                        ok: false,
                        payload: json!({
                            "error": {
                                "code": "UNAUTHORIZED",
                                "message": "Invalid local IPC access token"
                            }
                        }),
                    }
                } else if let Some(service) = access.current() {
                    admitted = Some(service.session().clone());
                    let result = dispatch_tool(&service, &req.tool, req.args, &req.caller).await;
                    let is_ok = result.get("error").is_none();
                    IpcResponse {
                        ok: is_ok,
                        payload: result,
                    }
                } else {
                    IpcResponse {
                        ok: false,
                        payload: login_required(),
                    }
                }
            }
            Err(e) => IpcResponse {
                ok: false,
                payload: json!({
                    "error": { "code": "VALIDATION", "message": format!("Invalid IPC JSON: {e}") }
                }),
            },
        };

        if admitted.is_some_and(|s| !s.active()) {
            resp = IpcResponse {
                ok: false,
                payload: login_required(),
            };
        }
        if let Ok(mut encoded) = serde_json::to_string(&resp) {
            encoded.push('\n');
            if writer.write_all(encoded.as_bytes()).await.is_err() {
                break;
            }
            let _ = writer.flush().await;
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Runs the local IPC server inside the desktop app process.
#[cfg(unix)]
pub async fn run_ipc_server(
    endpoint: String,
    service: impl Into<McpAccess>,
    expected_token: String,
) -> CoreResult<()> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::UnixListener;

    let service = service.into();
    let path = PathBuf::from(&endpoint);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }

    let listener = UnixListener::bind(&path)?;
    // Section 8.2: Restrict socket permissions to owner read/write only (0600)
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    tracing::info!("MCP local Unix socket server listening at {}", endpoint);

    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let svc = service.clone();
                let tok = expected_token.clone();
                tokio::spawn(async move {
                    handle_ipc_stream(stream, svc, tok).await;
                });
            }
            Err(e) => {
                tracing::error!("IPC accept error: {}", e);
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
}

/// Runs the Windows Named Pipe IPC server inside the desktop app process.
#[cfg(windows)]
pub async fn run_ipc_server(
    endpoint: String,
    service: impl Into<McpAccess>,
    expected_token: String,
) -> CoreResult<()> {
    use tokio::net::windows::named_pipe::ServerOptions;

    let service = service.into();
    tracing::info!(
        "MCP local Windows Named Pipe server listening at {}",
        endpoint
    );
    let mut first = true;
    loop {
        let server = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create(&endpoint)?;
        first = false;

        if let Err(e) = server.connect().await {
            tracing::error!("Named pipe connect error: {}", e);
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            continue;
        }
        let svc = service.clone();
        let tok = expected_token.clone();
        tokio::spawn(async move {
            handle_ipc_stream(server, svc, tok).await;
        });
    }
}

/// Sends a single authenticated tool invocation over local IPC to the running desktop app.
pub async fn call_ipc_tool(
    endpoint: &str,
    token: &str,
    tool: &str,
    args: Value,
) -> CoreResult<Value> {
    call_ipc_tool_for(Assistant::Antigravity, endpoint, token, tool, args).await
}

pub async fn call_ipc_tool_for(
    assistant: Assistant,
    endpoint: &str,
    token: &str,
    tool: &str,
    args: Value,
) -> CoreResult<Value> {
    let req = IpcRequest {
        token: token.to_string(),
        tool: tool.to_string(),
        args,
        caller: assistant.stdio_caller().to_owned(),
    };
    let mut line = serde_json::to_string(&req)?;
    line.push('\n');

    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(endpoint)
        .await
        .map_err(|e| {
            CoreError::Internal(format!(
                "Cannot connect to Ozon Selection desktop app IPC ({endpoint}): {e}. Is the desktop app running?"
            ))
        })?;

    #[cfg(windows)]
    let stream = tokio::net::windows::named_pipe::ClientOptions::new()
        .open(endpoint)
        .map_err(|e| {
            CoreError::Internal(format!(
                "Cannot connect to Ozon Selection desktop app pipe ({endpoint}): {e}. Is the desktop app running?"
            ))
        })?;

    let (reader, mut writer) = tokio::io::split(stream);
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await?;

    let mut resp_line = String::new();
    let mut buf = BufReader::new(reader);
    buf.read_line(&mut resp_line).await?;
    if resp_line.trim().is_empty() {
        return Err(CoreError::Internal(
            "Empty response from desktop app IPC".to_string(),
        ));
    }
    let resp: IpcResponse = serde_json::from_str(&resp_line)?;
    Ok(resp.payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ozon_sel_core::credentials::MemorySecretStore;
    use ozon_sel_core::db::Database;
    use std::sync::Arc;

    #[tokio::test]
    async fn existing_stream_loses_access_across_logout_and_expiry() {
        let access = McpAccess::default();
        let (client, server) = tokio::io::duplex(8192);
        let handler = tokio::spawn(handle_ipc_stream(server, access.clone(), "local".into()));
        let (reader, mut writer) = tokio::io::split(client);
        let mut lines = BufReader::new(reader).lines();
        let db = Database::open_in_memory().await.unwrap();
        for phase in 0..5 {
            if phase == 1 || phase == 3 {
                access
                    .activate(AppService::new(
                        db.clone(),
                        Arc::new(MemorySecretStore::new()),
                        None,
                        ozon_sel_core::session::Session::until(
                            chrono::DateTime::<chrono::Utc>::MAX_UTC,
                        ),
                    ))
                    .unwrap();
            } else if phase == 2 {
                access.lock();
            } else if phase == 4 {
                access.current().unwrap().session().revoke();
            }
            let locked = phase % 2 == 0;
            for &tool in crate::dispatcher::TOOLS {
                let req = json!({"token":"local", "tool":tool, "args":{"system":"seerfar"}});
                writer
                    .write_all(format!("{req}\n").as_bytes())
                    .await
                    .unwrap();
                let reply: IpcResponse =
                    serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
                if locked {
                    assert!(!reply.ok);
                    assert_eq!(reply.payload["error"]["code"], "AUTH_REQUIRED", "{tool}");
                } else {
                    assert!(reply.ok);
                    break;
                }
            }
        }
        drop(writer);
        drop(lines);
        handler.await.unwrap();
    }

    #[tokio::test]
    async fn test_ipc_roundtrip_and_token_rejection() {
        let db = Database::open_in_memory().await.unwrap();
        let secrets = Arc::new(MemorySecretStore::new());
        let service = AppService::new(
            db,
            secrets,
            None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC),
        );

        #[cfg(unix)]
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let endpoint = dir.path().join("test.sock").to_string_lossy().to_string();

        #[cfg(windows)]
        let endpoint = format!(r"\\.\pipe\ozon-sel-test-{}", uuid::Uuid::new_v4().simple());

        let token = "test_secret_token_12345".to_string();
        let ep_srv = endpoint.clone();
        let tok_srv = token.clone();
        let srv_handle = tokio::spawn(async move {
            let _ = run_ipc_server(ep_srv, service, tok_srv).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(120)).await;

        // Valid token succeeds
        let ok_res = call_ipc_tool(&endpoint, &token, "ping", json!({}))
            .await
            .unwrap();
        assert_eq!(ok_res["ok"], true);

        // Wrong token rejected
        let bad_res = call_ipc_tool(&endpoint, "wrong_token", "ping", json!({}))
            .await
            .unwrap();
        assert_eq!(bad_res["error"]["code"], "UNAUTHORIZED");

        srv_handle.abort();
    }
}
