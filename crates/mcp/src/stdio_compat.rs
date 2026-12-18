use rmcp::{ServerHandler, ServiceExt};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandshakeState {
    WaitingInitialize,
    WaitingInitialized,
    Ready,
}

/// Runs an `rmcp` server over line-delimited JSON-RPC stdio while gracefully handling
/// pre-handshake discovery probes (such as Antigravity's `server/discover` request)
/// that `rmcp`'s strict initialization state machine would otherwise reject with EOF.
pub async fn serve_stdio_compat<S, R, W>(server: S, reader: R, mut writer: W) -> anyhow::Result<()>
where
    S: ServerHandler + Send + 'static,
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (to_rmcp_write, rmcp_read) = tokio::io::duplex(64 * 1024);
    let (rmcp_write, from_rmcp_read) = tokio::io::duplex(64 * 1024);

    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();

    // Task 1: serialized stdout writer (prevents frame interleaving)
    let writer_task = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if writer.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if !line.ends_with('\n') && writer.write_all(b"\n").await.is_err() {
                break;
            }
            let _ = writer.flush().await;
        }
    });

    // Task 2: forward rmcp's outbound JSON-RPC frames to serialized writer
    let out_tx_rmcp = out_tx.clone();
    let outbound_task = tokio::spawn(async move {
        let mut lines = BufReader::new(from_rmcp_read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if out_tx_rmcp.send(line).is_err() {
                break;
            }
        }
    });

    // Task 3: inbound filter handling pre-handshake probes like `server/discover`
    let out_tx_compat = out_tx.clone();
    let inbound_task = tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        let mut to_rmcp = to_rmcp_write;
        let mut state = HandshakeState::WaitingInitialize;

        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if state == HandshakeState::Ready {
                if write_line(&mut to_rmcp, trimmed).await.is_err() {
                    break;
                }
                continue;
            }

            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                // Non-JSON garbage before init: ignore instead of killing handshake
                continue;
            };
            let method = val.get("method").and_then(|m| m.as_str()).unwrap_or("");
            let id = val.get("id").cloned();

            match state {
                HandshakeState::WaitingInitialize => {
                    if method == "initialize" {
                        if write_line(&mut to_rmcp, trimmed).await.is_err() {
                            break;
                        }
                        state = HandshakeState::WaitingInitialized;
                    } else if method == "ping" {
                        if let Some(req_id) = id {
                            let reply = json!({
                                "jsonrpc": "2.0",
                                "id": req_id,
                                "result": {}
                            });
                            let _ = out_tx_compat.send(reply.to_string());
                        }
                    } else if let Some(req_id) = id {
                        let reply = json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": {
                                "code": -32601,
                                "message": format!("Method not found: {method}")
                            }
                        });
                        let _ = out_tx_compat.send(reply.to_string());
                    }
                }
                HandshakeState::WaitingInitialized => {
                    if method == "notifications/initialized" {
                        if write_line(&mut to_rmcp, trimmed).await.is_err() {
                            break;
                        }
                        state = HandshakeState::Ready;
                    } else if method == "ping" {
                        if let Some(req_id) = id {
                            let reply = json!({
                                "jsonrpc": "2.0",
                                "id": req_id,
                                "result": {}
                            });
                            let _ = out_tx_compat.send(reply.to_string());
                        }
                    } else if method.starts_with("server/") {
                        if let Some(req_id) = id {
                            let reply = json!({
                                "jsonrpc": "2.0",
                                "id": req_id,
                                "error": {
                                    "code": -32601,
                                    "message": format!("Method not found: {method}")
                                }
                            });
                            let _ = out_tx_compat.send(reply.to_string());
                        }
                    } else {
                        // Client skipped `notifications/initialized` and sent an operational request;
                        // synthesize `notifications/initialized` first so rmcp transitions cleanly.
                        let synth = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
                        if write_line(&mut to_rmcp, synth).await.is_err() {
                            break;
                        }
                        state = HandshakeState::Ready;
                        if write_line(&mut to_rmcp, trimmed).await.is_err() {
                            break;
                        }
                    }
                }
                HandshakeState::Ready => {}
            }
        }
    });

    // Run rmcp server on the duplex transport
    let running = server.serve((rmcp_read, rmcp_write)).await?;
    let _ = running.waiting().await;

    drop(out_tx);
    let _ = inbound_task.await;
    let _ = outbound_task.await;
    let _ = writer_task.await;
    Ok(())
}

async fn write_line<W: AsyncWrite + Unpin>(w: &mut W, line: &str) -> std::io::Result<()> {
    w.write_all(line.as_bytes()).await?;
    w.write_all(b"\n").await?;
    w.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{DirectToolExecutor, OzonSelectionMcpServer};
    use ozon_sel_core::credentials::MemorySecretStore;
    use ozon_sel_core::db::Database;
    use std::sync::Arc;

    #[tokio::test]
    async fn test_antigravity_server_discover_before_and_after_initialize() {
        let db = Database::open_in_memory().await.unwrap();
        let secrets = Arc::new(MemorySecretStore::new());
        let service = ozon_sel_core::service::AppService::new(db, secrets, None,
            ozon_sel_core::session::Session::until(chrono::DateTime::<chrono::Utc>::MAX_UTC));
        let server = OzonSelectionMcpServer::new(Arc::new(DirectToolExecutor::new(service)));

        let (mut client_write, srv_read) = tokio::io::duplex(64 * 1024);
        let (srv_write, client_read) = tokio::io::duplex(64 * 1024);

        let srv_handle = tokio::spawn(async move {
            let _ = serve_stdio_compat(server, srv_read, srv_write).await;
        });

        let mut lines = BufReader::new(client_read).lines();

        // 1. Antigravity sends `server/discover` BEFORE `initialize`
        write_line(
            &mut client_write,
            r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}"#,
        )
        .await
        .unwrap();
        let r1: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r1["id"], 1);
        assert_eq!(r1["error"]["code"], -32601);

        // 2. Client proceeds to `initialize`
        write_line(
            &mut client_write,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"antigravity","version":"1.0"}}}"#,
        )
        .await
        .unwrap();
        let r2: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r2["id"], 2);
        assert_eq!(r2["result"]["serverInfo"]["name"], "ozon-selection");

        // 3. Antigravity sends `server/discover` AGAIN before `notifications/initialized`
        write_line(
            &mut client_write,
            r#"{"jsonrpc":"2.0","id":3,"method":"server/discover","params":{}}"#,
        )
        .await
        .unwrap();
        let r3: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r3["id"], 3);
        assert_eq!(r3["error"]["code"], -32601);

        // 4. Client sends `notifications/initialized` + `tools/list`
        write_line(
            &mut client_write,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        )
        .await
        .unwrap();
        write_line(
            &mut client_write,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/list","params":{}}"#,
        )
        .await
        .unwrap();
        let r4: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(r4["id"], 4);
        assert_eq!(r4["result"]["tools"].as_array().unwrap().len(), 16);

        drop(client_write);
        let _ = srv_handle.await;
    }
}
