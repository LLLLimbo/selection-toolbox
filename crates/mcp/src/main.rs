use ozon_sel_core::credentials::OsKeyringStore;
use ozon_sel_core::integrations::{Assistant, ConnectorId};
use ozon_sel_mcp::ipc::default_ipc_endpoint;
use ozon_sel_mcp::server::{IpcToolExecutor, OzonSelectionMcpServer};
use ozon_sel_mcp::stdio_compat::serve_stdio_compat;
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Log diagnostics strictly to stderr so stdout stays clean for MCP JSON-RPC stdio frames
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::WARN)
        .with_ansi(false)
        .try_init();

    let (assistant, connection) = parse_launch(std::env::args().skip(1))?;
    let endpoint =
        std::env::var("OZON_SEL_IPC_ENDPOINT").unwrap_or_else(|_| default_ipc_endpoint());
    let token = match std::env::var("OZON_SEL_IPC_TOKEN") {
        Ok(v) if !v.is_empty() => v,
        _ if endpoint == default_ipc_endpoint() => connection
            .as_ref()
            .and_then(|id| id.credential(&OsKeyringStore::new()).ok().flatten())
            .unwrap_or_default(),
        _ => String::new(),
    };
    let id = connection
        .as_ref()
        .map(ConnectorId::as_str)
        .unwrap_or_default();
    let executor = IpcToolExecutor::new(endpoint, assistant, id.to_owned(), token);
    let server = OzonSelectionMcpServer::new(Arc::new(executor));

    serve_stdio_compat(server, tokio::io::stdin(), tokio::io::stdout()).await?;

    Ok(())
}

fn parse_launch(
    mut args: impl Iterator<Item = String>,
) -> anyhow::Result<(Assistant, Option<ConnectorId>)> {
    let mut connection = None;
    let mut assistant = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => {}
            "--connection" if connection.is_none() => {
                connection = Some(ConnectorId::parse(
                    &args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("Missing connection ID"))?,
                )?);
            }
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
            _ => {
                anyhow::bail!("Usage: ozon-sel-mcp --stdio [--assistant <id>] [--connection <id>]")
            }
        }
    }
    Ok((assistant.unwrap_or_default(), connection))
}

#[test]
fn legacy_launch_and_unknown_assistants() {
    let parse = |s: &str| parse_launch(s.split_whitespace().map(String::from)).map(|v| v.0);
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
    assert!(parse("--connection 0123456789abcdef").is_ok());
    assert!(parse("--connection ../other").is_err());
    assert!(parse("--connection 0123456789abcdef --connection 0123456789abcdef").is_err());
    assert!(parse("--assistant").is_err());
    assert!(parse("--assistant workbuddy").is_err());
    assert!(parse("--assistant workbuddy-cn --assistant antigravity").is_err());
}
