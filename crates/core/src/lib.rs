pub mod antigravity;
pub mod antigravity_skills;
pub mod category_scope;
pub mod credentials;
pub mod db;
pub mod dianxiaomi;
pub mod drive;
pub mod economics;
pub mod error;
pub mod html_export;
pub mod images;
pub mod integrations;
pub mod models;
pub mod service;
pub mod session;
pub mod workspace;

use std::fs;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

/// Initializes 14-day rolling file logging (secrets are never logged).
pub fn init_rolling_logging(log_dir: &Path) -> Option<WorkerGuard> {
    let _ = fs::create_dir_all(log_dir);
    prune_old_logs(log_dir, 14);

    let file_appender = tracing_appender::rolling::daily(log_dir, "ozon-selection.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn,reqwest=warn"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .try_init();

    Some(guard)
}

fn prune_old_logs(log_dir: &Path, keep_days: u64) {
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(keep_days * 86400))
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);

    if let Ok(entries) = fs::read_dir(log_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if modified < cutoff {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
}
