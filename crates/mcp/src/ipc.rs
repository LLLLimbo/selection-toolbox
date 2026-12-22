use crate::dispatcher::{dispatch_tool, login_required, McpAccess};
use ozon_sel_core::error::{CoreError, CoreResult};
use ozon_sel_core::integrations::Assistant;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[cfg(unix)]
use std::path::PathBuf;
use subtle::ConstantTimeEq;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

#[derive(Serialize, Deserialize)]
pub struct IpcRequest {
    #[serde(default)]
    pub connection: String,
    #[serde(default)]
    pub grant: String,
    pub token: String,
    pub tool: String,
    pub args: Value,
    #[serde(default = "default_caller")]
    pub caller: String,
}

fn default_caller() -> String {
    Assistant::Antigravity.stdio_caller().to_owned()
}

#[derive(Serialize, Deserialize)]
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
                let payload = if req.connection.is_empty() {
                    // Legacy transport authentication can report lock state, never grant access.
                    if bool::from(req.token.as_bytes().ct_eq(expected_token.as_bytes())) {
                        login_required()
                    } else {
                        json!(CoreError::Unauthorized("本机连接凭据无效".into()).to_envelope())
                    }
                } else if req.tool == BIND {
                    match access.bind(&req.caller, &req.connection, &req.token) {
                        Ok(ticket) => json!({"grant":ticket}),
                        Err(e) => json!(e.to_envelope()),
                    }
                } else {
                    match access.admit(&req.caller, &req.connection, &req.token, &req.grant) {
                        Ok(service) => {
                            admitted = Some(service.session().clone());
                            dispatch_tool(&service, &req.tool, req.args, &req.caller).await
                        }
                        Err(e) => json!(e.to_envelope()),
                    }
                };
                IpcResponse {
                    ok: payload.get("error").is_none(),
                    payload,
                }
            }
            Err(_) => IpcResponse {
                ok: false,
                payload: json!({
                    "error": { "code": "VALIDATION", "message": "无效的本机连接请求" }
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

pub(crate) const BIND: &str = "_workspace_session";

/// Runs the local IPC server inside the desktop app process.
#[cfg(unix)]
pub async fn run_ipc_server(
    endpoint: String,
    service: McpAccess,
    expected_token: String,
) -> CoreResult<()> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::UnixListener;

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
    tracing::info!("MCP local Unix socket server listening");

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
    service: McpAccess,
    expected_token: String,
) -> CoreResult<()> {
    use tokio::net::windows::named_pipe::ServerOptions;

    tracing::info!("MCP local Windows Named Pipe server listening");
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
    call_bound(assistant, endpoint, token, "", "", tool, args).await
}

pub async fn call_bound(
    assistant: Assistant,
    endpoint: &str,
    token: &str,
    connection: &str,
    grant: &str,
    tool: &str,
    args: Value,
) -> CoreResult<Value> {
    let req = IpcRequest {
        connection: connection.to_owned(),
        grant: grant.to_owned(),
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
    let stream = {
        // Binding and the first call use separate pipe instances. Wait only
        // for a busy pipe before sending anything. Never replay an invocation.
        let mut retries = 0;
        loop {
            match tokio::net::windows::named_pipe::ClientOptions::new().open(endpoint) {
                Ok(stream) => break stream,
                Err(e) if e.raw_os_error() == Some(231) && retries < 10 => {
                    retries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                Err(_) => {
                    return Err(CoreError::Internal(
                        "无法连接选品工具箱，请检查客户端是否正在运行。".into(),
                    ))
                }
            }
        }
    };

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
    use crate::server::{IpcToolExecutor, ToolExecutor};

    #[tokio::test]
    async fn existing_stream_loses_access_across_logout_switch_and_relogin() {
        let access = McpAccess::default();
        let (client, server) = tokio::io::duplex(8192);
        let handler = tokio::spawn(handle_ipc_stream(server, access.clone(), "local".into()));
        let (reader, mut writer) = tokio::io::split(client);
        let mut lines = BufReader::new(reader).lines();
        let (a, id, proof) = crate::test_links("a");
        let mut ticket = String::new();
        for phase in 0..6 {
            let service = crate::service().await;
            if phase == 1 || phase >= 3 {
                let links = if phase == 3 {
                    crate::test_links("b").0
                } else {
                    a.clone()
                };
                access.activate(service.clone(), links).unwrap();
                if phase == 1 || phase == 5 {
                    ticket = access.bind("antigravity-stdio", &id, &proof).unwrap();
                }
                if phase == 5 {
                    service.session().revoke();
                }
            }
            for &tool in crate::dispatcher::TOOLS {
                let req = json!({"token":proof,"connection":id,"grant":ticket, "tool":tool, "args":{"system":"seerfar"}});
                writer
                    .write_all(format!("{req}\n").as_bytes())
                    .await
                    .unwrap();
                let reply: IpcResponse =
                    serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
                if phase == 1 {
                    assert!(reply.ok);
                    break;
                }
                assert!(!reply.ok);
                assert_eq!(reply.payload["error"]["code"], "AUTH_REQUIRED", "{tool}");
            }
            if phase == 3 {
                assert!(service.list_audit_log(None, 100).await.unwrap().is_empty());
                assert!(access.bind("antigravity-stdio", &id, &proof).is_err());
            }
            access.lock();
        }
        drop(writer);
        drop(lines);
        handler.await.unwrap();
    }

    #[tokio::test]
    async fn test_ipc_roundtrip_and_token_rejection() {
        let access = McpAccess::default();
        let (a, id, proof) = crate::test_links("a");
        access.activate(crate::service().await, a.clone()).unwrap();
        #[cfg(unix)]
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let endpoint = dir.path().join("test.sock").to_string_lossy().to_string();
        #[cfg(windows)]
        let endpoint = format!(r"\\.\pipe\ozon-sel-test-{}", uuid::Uuid::new_v4().simple());
        let token = "test_secret_token_12345".to_string();
        let srv = tokio::spawn(run_ipc_server(
            endpoint.clone(),
            access.clone(),
            token.clone(),
        ));
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;

        let legacy = call_ipc_tool(&endpoint, &token, "ping", json!({}))
            .await
            .unwrap();
        assert_eq!(legacy["error"]["code"], "AUTH_REQUIRED");
        let bad = call_ipc_tool(&endpoint, "wrong_token", "ping", json!({}))
            .await
            .unwrap();
        assert_eq!(bad["error"]["code"], "UNAUTHORIZED");
        let new_bridge = || {
            IpcToolExecutor::new(
                endpoint.clone(),
                Assistant::Antigravity,
                id.clone(),
                proof.clone(),
            )
        };
        let old = new_bridge();
        assert_eq!(old.execute("ping", json!({})).await["ok"], true);
        access.lock();
        access
            .activate(crate::service().await, crate::test_links("b").0)
            .unwrap();
        for &name in crate::dispatcher::TOOLS {
            assert_eq!(
                old.execute(name, json!({})).await["error"]["code"],
                "AUTH_REQUIRED",
                "{name}"
            );
        }
        assert_eq!(
            new_bridge().execute("ping", json!({})).await["error"]["code"],
            "AUTH_REQUIRED"
        );
        access.lock();
        access.activate(crate::service().await, a).unwrap();
        assert_eq!(
            old.execute("ping", json!({})).await["error"]["code"],
            "AUTH_REQUIRED"
        );
        assert_eq!(new_bridge().execute("ping", json!({})).await["ok"], true);
        srv.abort();
    }
}
