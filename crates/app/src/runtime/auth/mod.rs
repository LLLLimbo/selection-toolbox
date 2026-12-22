mod controller;
mod profile;
mod provider;
mod vault;

use crate::runtime::background::{serve_mcp, AppRuntime};
use ozon_sel_core::credentials::OsKeyringStore;
use ozon_sel_mcp::dispatcher::McpAccess;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{mpsc, watch};

use crate::runtime::callback::CallbackError;
use chrono::{DateTime, Utc};
use ozon_sel_core::workspace::Owner;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, thiserror::Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("此安装包缺少有效的登录配置，请联系发布者。")]
    Config,
    #[error("暂时无法连接登录服务，请检查网络后重试。")]
    Network,
    #[error("登录信息校验失败，请重新登录。")]
    Invalid,
    #[error("登录已失效，请重新登录。")]
    Expired,
    #[error("无法打开系统浏览器，请检查默认浏览器设置。")]
    Browser,
    #[error(transparent)]
    Callback(#[from] CallbackError),
    #[error("无法核对工作区归属，已有数据已保留。请核对账号后重试。")]
    Mismatch,
    #[error("当前工作区已有数据或连接，无法导入旧库。原有数据已保留。")]
    NotEmpty,
    #[error("缺少可核对的账号信息，请重新登录或联系管理员。")]
    MissingIdentifier,
    #[error("无法访问系统钥匙串，请解锁后重试。")]
    Keyring,
    #[error("无法打开本机工作区，请检查存储空间和文件权限后重试。")]
    Workspace,
    #[error("工作区已锁定，登录凭据尚未清理，请重试。")]
    Cleanup,
}

#[derive(Clone, Serialize, Deserialize)]
struct Refresh {
    issuer: String,
    client: String,
    owner: String,
    nonce: String,
    token: String,
}

/// Only presentation data crosses the UI boundary. Never store it in the vault.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    pub label: String,
    pub password_page: Option<url::Url>,
    identifiable: bool,
}

struct Verified {
    owner: Owner,
    account: Account,
    expires: DateTime<Utc>,
    refresh: Option<Refresh>,
}

#[derive(Clone)]
pub enum LoginState {
    Checking,
    SignedOut(Option<AuthError>),
    Browser,
    Confirm {
        label: String,
        can_skip: bool,
    },
    Opening,
    Ready {
        runtime: Arc<AppRuntime>,
        account: Account,
        new_workspace: bool,
    },
    Closing,
    Stopped,
}

#[derive(Clone, Copy)]
pub enum Command {
    SignIn,
    Retry,
    Confirm,
    StartEmpty,
    Switch,
    ImportLegacy,
    Cancel,
    SignOut,
    Quit,
}

#[derive(Clone)]
pub struct Login {
    tx: mpsc::UnboundedSender<Command>,
    pub state: watch::Receiver<LoginState>,
}
impl gpui_kit::Global for Login {}

impl Login {
    pub fn start(handle: tokio::runtime::Handle, dir: PathBuf) -> Self {
        let store = Arc::new(OsKeyringStore::new());
        let access = McpAccess::default();
        let (tx, rx) = mpsc::unbounded_channel();
        let (changes, state) = watch::channel(LoginState::Checking);
        handle.spawn(serve_mcp(store.clone(), access.clone()));
        let mut controller = controller::Controller {
            vault: vault::Vault { dir, store },
            rx,
            changes,
            access,
            provider: provider::Provider::configured(),
        };
        handle.spawn(async move {
            controller.run().await;
        });
        Self { tx, state }
    }

    pub fn send(&self, cmd: Command) {
        let current = self.state.borrow().clone();
        let logout = matches!(
            cmd,
            Command::SignOut | Command::Switch | Command::ImportLegacy
        );
        let _ = self.tx.send(cmd);
        if logout {
            if let LoginState::Ready { runtime, .. } = current {
                runtime.service.session().revoke();
            }
        }
    }
}
