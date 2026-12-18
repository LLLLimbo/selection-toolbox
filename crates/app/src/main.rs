#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_shell;
mod components;
mod login;
mod runtime;
mod state;
mod views;

use components::product_image::{GlobalImageRegistry, ImageFetchRegistry};
use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use login::{LoginScreen, Screen};
use ozon_sel_core::init_rolling_logging;
use runtime::auth::{Command, Login, LoginState};
use runtime::background::{is_read_only, GlobalRuntime};
use runtime::platform::resolve_data_dir;
use runtime::tokio_bridge::TokioBridge;
use runtime::tray::{init_tray, TrayCommand, TrayHandle};
use state::store::{dispatch_drive_backup, subscribe_store_events, AppStore, GlobalAppStore};
use std::cell::RefCell;
use std::rc::Rc;

struct GlobalTray(Option<TrayHandle>);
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

    let active = *slot.borrow();
    if let Some(handle) = active {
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
        window.set_window_title(runtime::platform::app_title());
        Theme::sync_system_appearance(Some(window), cx);
        let slot_close = slot.clone();
        window.on_window_should_close(cx, move |_, _| {
            // Release GPU surface while keeping background MCP IPC, Tokio & Tray resident
            *slot_close.borrow_mut() = None;
            true
        });
        cx.new(|cx| LoginScreen::new(window, cx))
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
    let Ok(_instance) = acquire_instance(&data_dir) else {
        runtime::platform::send_desktop_notification(
            "Ozon 选品工具箱",
            "请从系统托盘打开已运行的工具箱，或检查数据目录权限。",
        );
        return;
    };
    let logs_dir = data_dir.join("logs");
    let _log_guard = init_rolling_logging(&logs_dir);

    let panic_log_path = logs_dir.join("panic.log");
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!(
            "[{}] PANIC at {:?}\n",
            chrono::Utc::now().to_rfc3339(),
            info.location()
        );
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
    let login = Login::start(tokio.handle(), data_dir);

    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.on_reopen(|cx| {
        open_or_focus_main_window(cx);
    });

    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        views::explore::bind_explore_keys(cx);

        cx.set_global(tokio.clone());
        cx.set_global(login.clone());
        cx.set_global(Screen(LoginState::Checking));
        cx.set_global(ActiveMainWindow::default());

        let (tray_handle, tray_rx) = match init_tray() {
            Ok((h, rx)) => (Some(h), Some(rx)),
            Err(e) => {
                tracing::error!("Failed to initialize system tray: {}", e);
                (None, None)
            }
        };
        let tray_available = tray_handle.is_some();
        cx.set_global(GlobalTray(tray_handle));
        watch_login(
            login.clone(),
            tokio.clone(),
            start_minimized && tray_available,
            cx,
        );

        if let Some(mut rx) = tray_rx {
            cx.spawn(async move |cx| {
                while let Some(cmd) = rx.recv().await {
                    match cmd {
                        TrayCommand::ShowWindow => cx.update(open_or_focus_main_window),
                        TrayCommand::BackupNow => cx.update(|cx| {
                            if let Some(rt) = GlobalRuntime::active(cx) {
                                if !is_read_only(&rt.service) {
                                    let store = cx.global::<GlobalAppStore>().0.clone();
                                    dispatch_drive_backup(store, cx);
                                }
                            }
                        }),
                        TrayCommand::Quit => {
                            login.send(Command::Quit);
                            break;
                        }
                    }
                }
            })
            .detach();
        }
        if !start_minimized || !tray_available {
            open_or_focus_main_window(cx);
        }
    });
}

fn acquire_instance(dir: &std::path::Path) -> anyhow::Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("desktop.lock"))?;
    file.try_lock()?;
    Ok(file)
}

fn watch_login(login: Login, bridge: TokioBridge, minimized: bool, cx: &mut App) {
    let mut states = login.state.clone();
    cx.spawn(async move |cx| {
        let mut notify = minimized;
        loop {
            let state = states.borrow_and_update().clone();
            if matches!(&state, LoginState::Stopped) {
                cx.update(|cx| cx.quit());
                break;
            }
            if notify && matches!(&state, LoginState::SignedOut(_)) {
                bridge.handle().spawn_blocking(|| {
                    runtime::platform::send_desktop_notification(
                        runtime::platform::app_title(),
                        "请从托盘打开工具箱并登录，恢复自动选品。",
                    )
                });
                notify = false;
            }
            if matches!(&state, LoginState::Ready { .. }) {
                notify = false;
            }
            cx.update(|cx| display_state(state, &bridge, cx));
            if states.changed().await.is_err() {
                cx.update(|cx| cx.quit());
                break;
            }
        }
    })
    .detach();
}

fn display_state(state: LoginState, bridge: &TokioBridge, cx: &mut App) {
    if let LoginState::Ready { ref runtime, .. } = state {
        if !runtime.service.session().active() {
            return;
        }
        if GlobalRuntime::active(cx)
            .is_none_or(|old| !old.service.session().same(runtime.service.session()))
        {
            cx.set_global(bridge.for_session(runtime.service.session()));
            cx.set_global(GlobalRuntime(runtime.clone()));
            let images = cx.new(|_| ImageFetchRegistry::default());
            cx.set_global(GlobalImageRegistry(images));
            let store = cx.new(|_| AppStore::default());
            cx.set_global(GlobalAppStore(store.clone()));
            subscribe_store_events(store, cx);
        }
    } else {
        cx.set_global(bridge.clone());
        if cx.try_global::<GlobalRuntime>().is_some() {
            cx.remove_global::<GlobalRuntime>();
            cx.remove_global::<GlobalAppStore>();
            cx.remove_global::<GlobalImageRegistry>();
        }
    }
    update_tray(cx);
    cx.set_global(Screen(state));
    cx.refresh_windows();
}

fn update_tray(cx: &App) {
    if let Some(tray) = &cx.global::<GlobalTray>().0 {
        tray.enable_backup(GlobalRuntime::active(cx).is_some_and(|rt| !is_read_only(&rt.service)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn instance_lock_is_exclusive_and_released_on_exit() {
        let temp = tempfile::tempdir().unwrap();
        let first = super::acquire_instance(temp.path()).unwrap();
        assert!(super::acquire_instance(temp.path()).is_err());
        drop(first);
        assert!(super::acquire_instance(temp.path()).is_ok());
    }
}
