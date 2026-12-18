use gpui_kit::Global;
use ozon_sel_core::session::Session;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::oneshot;

/// Dedicated multi-thread Tokio runtime shared across GPUI foreground views.
///
/// All SQLx, Reqwest, MCP IPC, and background tasks execute here so GPUI's
/// 120 FPS foreground UI thread is never blocked.
#[derive(Clone)]
pub struct TokioBridge {
    runtime: Arc<Runtime>,
    session: Option<Session>,
}

impl Global for TokioBridge {}

impl TokioBridge {
    pub fn new() -> anyhow::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("ozon-tokio")
            .enable_all()
            .build()?;
        Ok(Self {
            runtime: Arc::new(runtime),
            session: None,
        })
    }

    pub fn handle(&self) -> Handle {
        self.runtime.handle().clone()
    }

    pub fn for_session(&self, session: &Session) -> Self {
        Self {
            runtime: self.runtime.clone(),
            session: Some(session.clone()),
        }
    }

    /// Spawns a Tokio future and returns a runtime-agnostic `oneshot::Receiver`
    /// that can be `.await`ed directly inside GPUI's `cx.spawn(...)`.
    pub fn spawn_for_ui<F, T>(&self, future: F) -> oneshot::Receiver<T>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = oneshot::channel();
        let Some(session) = self.session.clone() else {
            return rx;
        };
        self.runtime.spawn(async move {
            if let Ok(output) = session.run(future).await {
                let _ = tx.send(output);
            }
        });
        rx
    }
}
