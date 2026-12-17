use ozon_sel_core::credentials::{OsKeyringStore, SecretStore, KEY_MCP_TOKEN};
use ozon_sel_core::integrations::Assistant;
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

    let assistant = parse_assistant(std::env::args().skip(1))?;
    let endpoint = std::env::var("OZON_SEL_IPC_ENDPOINT").unwrap_or_else(|_| default_ipc_endpoint());

    let executor = match std::env::var("OZON_SEL_IPC_TOKEN") {
        Ok(v) if !v.is_empty() => IpcToolExecutor::new(endpoint, v),
        _ => {
            let store = Arc::new(OsKeyringStore::new());
            let initial = store.get_secret(KEY_MCP_TOKEN).ok().flatten().unwrap_or_default();
            IpcToolExecutor::with_secret_store(endpoint, initial, store)
        }
    };
    let server = OzonSelectionMcpServer::new(Arc::new(executor.for_assistant(assistant)));

    serve_stdio_compat(server, tokio::io::stdin(), tokio::io::stdout()).await?;

    Ok(())
}

fn parse_assistant(mut args: impl Iterator<Item = String>) -> anyhow::Result<Assistant> {
    let mut assistant = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => {}
            "--assistant" if assistant.is_none() => {
                let id = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("Missing assistant ID"))?;
                assistant = Some(
                    Assistant::ALL
                        .into_iter()
                        .find(|a| a.id() == id)
                        .ok_or_else(|| anyhow::anyhow!("Unknown assistant ID"))?,
                );
            }
            _ => anyhow::bail!("Usage: ozon-sel-mcp --stdio [--assistant <id>]"),
        }
    }
    Ok(assistant.unwrap_or_default())
}

#[test]
fn legacy_launch_and_unknown_assistants() {
    let parse = |s: &str| parse_assistant(s.split_whitespace().map(String::from));
    assert_eq!(parse("").unwrap(), Assistant::Antigravity);
    assert_eq!(parse("--stdio").unwrap(), Assistant::Antigravity);
    assert_eq!(
        parse("--stdio --assistant workbuddy-cn").unwrap(),
        Assistant::WorkBuddyCn
    );
    assert_eq!(
        parse("--stdio --assistant workbuddy-intl").unwrap(),
        Assistant::WorkBuddyIntl
    );
    assert!(parse("--assistant").is_err());
    assert!(parse("--assistant workbuddy").is_err());
    assert!(parse("--assistant workbuddy-cn --assistant antigravity").is_err());
}
