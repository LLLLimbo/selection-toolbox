use ozon_sel_core::drive::{GoogleDriveClient, PkceChallenge};
use ozon_sel_core::service::AppService;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone)]
pub struct PendingOAuth {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub redirect_uri: String,
    pub pkce: PkceChallenge,
}

pub struct AppState {
    pub service: AppService,
    pub drive: GoogleDriveClient,
    pub device_id: String,
    pub hostname: String,
    pub data_dir: PathBuf,
    pub bundled_skills_dir: PathBuf,
    pub bridge_binary_path: PathBuf,
    pub vibrancy_mode: String,
    pub pending_oauth: Mutex<Option<PendingOAuth>>,
}
