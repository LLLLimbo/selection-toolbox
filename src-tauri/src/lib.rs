mod background;
mod bundled_skills;
mod commands;
mod state;

use background::{resolve_data_dir, run_drive_snapshot_backup, spawn_background_services};
use ozon_sel_core::credentials::OsKeyringStore;
use ozon_sel_core::db::Database;
use ozon_sel_core::drive::GoogleDriveClient;
use ozon_sel_core::images::ImageCache;
use ozon_sel_core::init_rolling_logging;
use ozon_sel_core::service::AppService;
use state::AppState;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = resolve_data_dir();
    let logs_dir = data_dir.join("logs");
    let _log_guard = init_rolling_logging(&logs_dir);

    // Record any unexpected panic to logs/panic.log (critical on Windows GUI subsystem builds)
    let panic_log_path = logs_dir.join("panic.log");
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("[{}] PANIC: {}\n", chrono::Utc::now().to_rfc3339(), info);
        tracing::error!("{}", msg.trim());
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&panic_log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
    }));

    tracing::info!("Starting OzonSelection desktop client, data_dir={}", data_dir.display());

    let db_path = data_dir.join("ozon_selection.db");
    let images_dir = data_dir.join("images");

    // Open SQLite pool on Tauri's managed Tokio runtime so background pool tasks stay alive
    let db = tauri::async_runtime::block_on(Database::open(&db_path))
        .expect("Failed to open SQLite database");
    let image_cache = ImageCache::new(&images_dir).ok();
    let secrets = Arc::new(OsKeyringStore::new());
    let service = AppService::new(db, secrets, image_cache);

    let device_id = load_or_create_device_id(&data_dir);
    let hostname = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Desktop".to_string());

    let bridge_binary_path = resolve_bridge_binary_path();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let window = app
                .get_webview_window("main")
                .expect("main window must exist");

            // Section 11.2.3: Cross-platform native frosted glass with Win10 graceful fallback
            let vibrancy_mode = apply_platform_vibrancy(&window);

            let bundled_skills_dir = resolve_bundled_skills_dir(app.path().resource_dir().ok());

            let app_state = Arc::new(AppState {
                service: service.clone(),
                drive: GoogleDriveClient::new(),
                device_id: device_id.clone(),
                hostname: hostname.clone(),
                data_dir: data_dir.clone(),
                bundled_skills_dir,
                bridge_binary_path: bridge_binary_path.clone(),
                vibrancy_mode,
                pending_oauth: Mutex::new(None),
            });

            app.manage(app_state.clone());

            // Resident System Tray (Section 6.2 & 11.4.3)
            setup_tray(app.handle(), app_state.clone())?;

            // Spawn background IPC server, lease reaper, DXM sync, and Drive backup
            spawn_background_services(app.handle().clone(), app_state);

            Ok(())
        })
        .on_window_event(|window, event| {
            // Hide to system tray on close so MCP & background tasks stay resident
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
            #[cfg(target_os = "windows")]
            if let WindowEvent::ThemeChanged(theme) = event {
                use window_vibrancy::apply_mica;
                let is_dark = matches!(theme, tauri::Theme::Dark);
                let _ = apply_mica(window, Some(is_dark));
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_today_queue,
            commands::submit_decision,
            commands::undo_last_decision,
            commands::list_rec_runs,
            commands::get_rec_run_detail,
            commands::list_insight_history,
            commands::list_passed_pool,
            commands::restore_passed_item,
            commands::list_latest_research_reports,
            commands::export_run_html_report,
            commands::open_local_path,
            commands::list_research_tasks,
            commands::enqueue_research_task,
            commands::boost_research_task,
            commands::cancel_research_task,
            commands::retry_research_task,
            commands::list_reports_for_product,
            commands::list_watch_pool,
            commands::list_candidate_pool,
            commands::update_candidate_stage,
            commands::link_developed_product,
            commands::get_developed_pool_summary,
            commands::get_feedback_summary,
            commands::get_settings,
            commands::update_settings,
            commands::get_system_health,
            commands::list_audit_log,
            commands::get_platform_vibrancy_mode,
            commands::list_credential_statuses,
            commands::save_seerfar_credential,
            commands::save_dianxiaomi_credential,
            commands::test_dianxiaomi_connection,
            commands::trigger_dxm_sync,
            commands::delete_credential,
            commands::connect_google_drive,
            commands::start_google_drive_oauth,
            commands::complete_google_drive_oauth,
            commands::trigger_drive_backup,
            commands::list_drive_snapshots,
            commands::restore_drive_snapshot,
            commands::takeover_device_lock,
            commands::get_antigravity_templates,
            commands::apply_antigravity_mcp_config,
            commands::export_antigravity_skills,
            commands::inspect_antigravity_setup,
            commands::write_antigravity_automations,
            commands::run_antigravity_one_click_setup,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Ozon Selection desktop application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                if let Some(w) = app_handle.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}

fn apply_platform_vibrancy(window: &tauri::WebviewWindow) -> String {
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
        if apply_vibrancy(window, NSVisualEffectMaterial::HudWindow, None, None).is_ok() {
            return "macos-vibrancy".to_string();
        }
    }
    #[cfg(target_os = "windows")]
    {
        use window_vibrancy::apply_mica;
        // On Windows 11 apply_mica succeeds; on Windows 10 it returns Err and we gracefully
        // fall back to CSS backdrop-filter over L0 ambient canvas (never Acrylic).
        let is_dark = window
            .theme()
            .ok()
            .map(|t| matches!(t, tauri::Theme::Dark));
        if apply_mica(window, is_dark).is_ok() {
            return "windows-mica".to_string();
        }
    }
    let _ = window;
    "css-fallback".to_string()
}

fn setup_tray(app: &tauri::AppHandle, state: Arc<AppState>) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "打开 Ozon 智能选品", true, None::<&str>)?;
    let backup_item = MenuItem::with_id(app, "backup", "立即备份到 Google Drive", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出客户端", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &backup_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Ozon 智能选品 · 运行中")
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "backup" => {
                let st = state.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = run_drive_snapshot_backup(&st, "manual").await;
                });
            }
            "quit" => {
                let st = state.clone();
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    // Best-effort snapshot backup on exit (Section 8.3)
                    let _ = run_drive_snapshot_backup(&st, "daily").await;
                    app_handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn load_or_create_device_id(data_dir: &std::path::Path) -> String {
    let id_file = data_dir.join("device_id");
    if let Ok(existing) = std::fs::read_to_string(&id_file) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let _ = std::fs::create_dir_all(data_dir);
    let new_id = format!("dev_{}", uuid::Uuid::new_v4().simple());
    let _ = std::fs::write(&id_file, &new_id);
    new_id
}

fn resolve_bundled_skills_dir(resource_dir: Option<PathBuf>) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(res) = resource_dir {
        candidates.push(res.join("resources").join("skills"));
        candidates.push(res.join("skills"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("skills"));
            candidates.push(dir.join("skills"));
        }
    }
    #[cfg(debug_assertions)]
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("skills"),
    );
    candidates.push(PathBuf::from("src-tauri/resources/skills"));

    for path in &candidates {
        if path.join("seerfar-ozon-product-selection").exists() {
            return path.clone();
        }
    }
    for path in candidates {
        if path.exists() {
            return path;
        }
    }
    PathBuf::from("src-tauri/resources/skills")
}

fn resolve_bridge_binary_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(windows)]
            let candidate = dir.join("ozon-sel-mcp.exe");
            #[cfg(not(windows))]
            let candidate = dir.join("ozon-sel-mcp");
            return candidate;
        }
    }
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\Program Files\OzonSelection\ozon-sel-mcp.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/Applications/OzonSelection.app/Contents/MacOS/ozon-sel-mcp")
    }
}
