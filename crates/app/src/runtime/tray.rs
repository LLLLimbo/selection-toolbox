use tokio::sync::mpsc;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    ShowWindow,
    BackupNow,
    Quit,
}

pub struct TrayHandle {
    _tray: TrayIcon,
    backup: MenuItem,
}

impl TrayHandle {
    pub fn enable_backup(&self, enabled: bool) {
        self.backup.set_enabled(enabled);
    }
}

const APP_ICON_PNG: &[u8] = include_bytes!("../../../../resources/icons/32x32.png");

fn load_tray_icon() -> anyhow::Result<Icon> {
    let decoded = image::load_from_memory(APP_ICON_PNG)?.into_rgba8();
    let (w, h) = decoded.dimensions();
    Ok(Icon::from_rgba(decoded.into_raw(), w, h)?)
}

pub fn init_tray() -> anyhow::Result<(TrayHandle, mpsc::UnboundedReceiver<TrayCommand>)> {
    let show_id = MenuId::new("show");
    let backup_id = MenuId::new("backup");
    let quit_id = MenuId::new("quit");

    let title = super::platform::app_title();
    let show_item = MenuItem::with_id(show_id.clone(), format!("打开 {title}"), true, None);
    let backup_item = MenuItem::with_id(backup_id.clone(), "立即备份到 Google Drive", false, None);
    let quit_item = MenuItem::with_id(quit_id.clone(), "退出客户端", true, None);

    let menu = Menu::new();
    menu.append(&show_item)?;
    menu.append(&backup_item)?;
    menu.append(&quit_item)?;

    let icon = load_tray_icon()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(title)
        .with_icon(icon)
        .build()?;

    let (tx, rx) = mpsc::unbounded_channel();

    {
        let tx_click = tx.clone();
        std::thread::Builder::new()
            .name("ozon-tray-icon-events".into())
            .spawn(move || {
                let receiver = TrayIconEvent::receiver();
                while let Ok(event) = receiver.recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if tx_click.send(TrayCommand::ShowWindow).is_err() {
                            break;
                        }
                    }
                }
            })?;
    }

    {
        let tx_menu = tx;
        std::thread::Builder::new()
            .name("ozon-tray-menu-events".into())
            .spawn(move || {
                let receiver = MenuEvent::receiver();
                while let Ok(event) = receiver.recv() {
                    let cmd = if event.id == show_id {
                        Some(TrayCommand::ShowWindow)
                    } else if event.id == backup_id {
                        Some(TrayCommand::BackupNow)
                    } else if event.id == quit_id {
                        Some(TrayCommand::Quit)
                    } else {
                        None
                    };
                    if let Some(c) = cmd {
                        if tx_menu.send(c).is_err() {
                            break;
                        }
                    }
                }
            })?;
    }

    Ok((
        TrayHandle {
            _tray: tray,
            backup: backup_item,
        },
        rx,
    ))
}
