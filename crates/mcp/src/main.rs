use ozon_sel_core::credentials::{OsKeyringStore, SecretStore, KEY_MCP_TOKEN};
use ozon_sel_mcp::ipc::default_ipc_endpoint;
use ozon_sel_mcp::server::{IpcToolExecutor, OzonSelectionMcpServer};
use ozon_sel_mcp::stdio_compat::serve_stdio_compat;
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Log diagnostics strictly to stderr so stdout stays clean for MCP JSON-RPC stdio frames
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();

    let endpoint = std::env::var("OZON_SEL_IPC_ENDPOINT").unwrap_or_else(|_| default_ipc_endpoint());

    let executor = match std::env::var("OZON_SEL_IPC_TOKEN") {
        Ok(v) if !v.is_empty() => Arc::new(IpcToolExecutor::new(endpoint, v)),
        _ => {
            let store = Arc::new(OsKeyringStore::new());
            let initial = store
                .get_secret(KEY_MCP_TOKEN)
                .ok()
                .flatten()
                .unwrap_or_default();
            Arc::new(IpcToolExecutor::with_secret_store(endpoint, initial, store))
        }
    };
    let server = OzonSelectionMcpServer::new(executor);

    serve_stdio_compat(server, tokio::io::stdin(), tokio::io::stdout()).await?;

    Ok(())
}
