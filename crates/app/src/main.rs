#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_shell;
mod components;
mod runtime;
mod state;
mod views;

use app_shell::AppShell;
use components::product_image::{GlobalImageRegistry, ImageFetchRegistry};
use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use ozon_sel_core::init_rolling_logging;
use runtime::background::{init_runtime, run_drive_snapshot_backup, GlobalRuntime};
use runtime::platform::resolve_data_dir;
use runtime::tokio_bridge::TokioBridge;
use runtime::tray::{init_tray, TrayCommand, TrayHandle};
use state::store::{
    dispatch_drive_backup, refresh_store, subscribe_store_events, AppStore, GlobalAppStore,
};
use std::cell::RefCell;
use std::rc::Rc;

struct GlobalTray(#[allow(dead_code)] Option<TrayHandle>);
impl Global for GlobalTray {}

#[derive(Clone, Default)]
struct ActiveMainWindow(Rc<RefCell<Option<AnyWindowHandle>>>);
impl Global for ActiveMainWindow {}

fn default_material() -> WindowBackgroundAppearance {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        // Real OS-level frosted glass backdrop (Acrylic on Windows / Vibrancy on macOS)
        WindowBackgroundAppearance::Blurred
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        WindowBackgroundAppearance::Opaque
    }
}

fn open_or_focus_main_window(cx: &mut App) {
    let slot = cx.global::<ActiveMainWindow>().0.clone();

    if let Some(handle) = *slot.borrow() {
        let ok = cx
            .update_window(handle, |_, window, cx| {
                window.activate_window();
                cx.activate(true);
            })
            .is_ok();
        if ok {
            return;
        }
        *slot.borrow_mut() = None;
    }

    let store = cx.global::<GlobalAppStore>().0.clone();
    let material = default_material();
    let bounds = Bounds::centered(None, size(px(1220.), px(780.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(960.), px(620.))),
        window_background: material,
        ..gpui_kit::component::TitleBar::window_options()
    };

    let slot_task = slot.clone();
    gpui_kit::open_window(options, cx, move |window, cx| {
        Theme::sync_system_appearance(Some(window), cx);
        let slot_close = slot.clone();
        window.on_window_should_close(cx, move |_, _| {
            // Release GPU surface while keeping background MCP IPC, Tokio & Tray resident
            *slot_close.borrow_mut() = None;
            true
        });
        cx.new(|cx| AppShell::new(store, window, cx))
    })
    .detach_and_log_err(cx);

    cx.spawn(async move |cx| {
        cx.update(|cx| {
            if let Some(win) = cx.windows().last().copied() {
                *slot_task.borrow_mut() = Some(win);
            }
            cx.activate(true);
        });
    })
    .detach();
}

fn main() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let data_dir = resolve_data_dir();
    let logs_dir = data_dir.join("logs");
    let _log_guard = init_rolling_logging(&logs_dir);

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

    tracing::info!(
        "Starting OzonSelection GPUI desktop client v{}, data_dir={}",
        env!("CARGO_PKG_VERSION"),
        data_dir.display()
    );

    let tokio = TokioBridge::new().expect("Failed to create Tokio runtime");
    let runtime = init_runtime(&tokio).expect("Failed to initialize OzonSelection runtime");

    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.on_reopen(|cx| {
        open_or_focus_main_window(cx);
    });

    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        views::explore::bind_explore_keys(cx);

        cx.set_global(tokio.clone());
        cx.set_global(GlobalRuntime(runtime.clone()));
        cx.set_global(ActiveMainWindow::default());

        let img_reg = cx.new(|_| ImageFetchRegistry::default());
        cx.set_global(GlobalImageRegistry(img_reg));

        let store = cx.new(|_| AppStore::default());
        cx.set_global(GlobalAppStore(store.clone()));

        subscribe_store_events(store.clone(), cx);
        refresh_store(store.clone(), cx);

        let (tray_handle, tray_rx) = match init_tray() {
            Ok((h, rx)) => (Some(h), Some(rx)),
            Err(e) => {
                tracing::error!("Failed to initialize system tray: {}", e);
                (None, None)
            }
        };
        cx.set_global(GlobalTray(tray_handle));

        if let Some(mut rx) = tray_rx {
            let store_tray = store.clone();
            let rt_quit = runtime.clone();
            let tokio_quit = tokio.clone();
            cx.spawn(async move |cx| {
                while let Some(cmd) = rx.recv().await {
                    match cmd {
                        TrayCommand::ShowWindow => {
                            cx.update(open_or_focus_main_window);
                        }
                        TrayCommand::BackupNow => {
                            let st = store_tray.clone();
                            cx.update(|cx| dispatch_drive_backup(st, cx));
                        }
                        TrayCommand::Quit => {
                            // Best-effort snapshot backup on exit before quitting
                            let rt = rt_quit.clone();
                            let done = tokio_quit.spawn_for_ui(async move {
                                let _ = run_drive_snapshot_backup(&rt, "daily").await;
                            });
                            let _ = done.await;
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        }

        if !start_minimized {
            open_or_focus_main_window(cx);
        }
    });
}
