use ozon_sel_core::credentials::{OsKeyringStore, SecretStore, KEY_MCP_TOKEN};
use ozon_sel_mcp::ipc::default_ipc_endpoint;
use ozon_sel_mcp::server::{IpcToolExecutor, OzonSelectionMcpServer};
use rmcp::ServiceExt;
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Log diagnostics strictly to stderr so stdout stays clean for MCP JSON-RPC stdio frames
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();

    let endpoint = std::env::var("OZON_SEL_IPC_ENDPOINT").unwrap_or_else(|_| default_ipc_endpoint());

    let token = match std::env::var("OZON_SEL_IPC_TOKEN") {
        Ok(v) if !v.is_empty() => v,
        _ => {
            let store = OsKeyringStore::new();
            store
                .get_secret(KEY_MCP_TOKEN)?
                .unwrap_or_default()
        }
    };

    let executor = Arc::new(IpcToolExecutor::new(endpoint, token));
    let server = OzonSelectionMcpServer::new(executor);

    let transport = (tokio::io::stdin(), tokio::io::stdout());
    let running = server.serve(transport).await?;
    running.waiting().await?;

    Ok(())
}
