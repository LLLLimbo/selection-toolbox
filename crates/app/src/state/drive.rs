use super::store::{refresh_store, AppStore};
use crate::runtime::{
    background::{
        check_drive_lock, run_drive_snapshot_backup, takeover_device_lock, GlobalRuntime,
    },
    oauth::{connect_google_drive, DriveConfirmation},
    tokio_bridge::TokioBridge,
};
use gpui_kit::{App, Entity};
use ozon_sel_core::service::{DriveAuthorization, DriveLock, DriveStatus};
use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Authorize,
    Retry,
    Takeover,
}

#[derive(Clone, Default)]
pub struct DriveUi {
    pub status: DriveStatus,
    pub authorizing: bool,
    pub checking: bool,
    pub backing_up: bool,
    pub confirmation: Option<DriveConfirmation>,
    pub snapshot_revision: u64,
}

impl DriveUi {
    pub fn apply(&mut self, next: DriveStatus) {
        if self.status.can_backup() != next.can_backup()
            || self.status.remote().is_some() != next.remote().is_some()
            || self.status.authorization != next.authorization
        {
            self.snapshot_revision = self.snapshot_revision.wrapping_add(1);
        }
        self.status = next;
    }

    pub fn busy(&self) -> bool {
        self.authorizing || self.checking || matches!(self.status.lock, DriveLock::Checking)
    }

    pub fn can_backup(&self) -> bool {
        self.status.can_backup() && !self.backing_up && !self.busy()
    }

    pub fn can_list(&self) -> bool {
        self.status.can_backup() || self.status.remote().is_some()
    }

    pub fn linked(&self) -> bool {
        self.status.authorization != DriveAuthorization::Disconnected
    }

    pub fn label(&self) -> &'static str {
        if self.authorizing {
            return "正在授权";
        }
        if self.checking || self.status.lock == DriveLock::Checking {
            return "正在检查";
        }
        if self.status.remote().is_some() {
            return "其他设备使用中";
        }
        if self.status.needs_authorization() {
            return "需重新授权";
        }
        if self.status.read_only() {
            return "暂时只读";
        }
        if self.status.can_backup() {
            "已连接"
        } else {
            "未授权"
        }
    }

    pub fn action(&self) -> Option<Action> {
        if self.busy() {
            None
        } else if self.status.remote().is_some() {
            Some(Action::Takeover)
        } else if self.status.needs_authorization() {
            Some(Action::Authorize)
        } else if self.status.read_only() {
            Some(Action::Retry)
        } else if self.status.warning().is_some() {
            Some(Action::Authorize)
        } else {
            None
        }
    }
}

pub fn backup_time(raw: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| "时间未知".into())
}

pub fn authorize(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else {
        return;
    };
    if store.read(cx).drive.busy() || store.read(cx).drive.status.remote().is_some() {
        return;
    }
    store.update(cx, |s, cx| {
        s.drive.authorizing = true;
        s.clear_toast();
        cx.notify();
    });
    let (request, prompt) = oneshot::channel();
    let session = rt.service.session().clone();
    let rx = cx
        .global::<TokioBridge>()
        .spawn_for_ui(connect_google_drive(rt, request));
    let pending = store.clone();
    cx.spawn(async move |cx| {
        if let Ok(confirmation) = prompt.await {
            if session.active() {
                pending.update(cx, |s, cx| {
                    if s.drive.authorizing {
                        s.drive.confirmation = Some(confirmation);
                        cx.notify();
                    }
                });
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        if let Ok(result) = rx.await {
            cx.update(|cx| {
                store.update(cx, |s, cx| {
                    s.drive.confirmation = None;
                    s.drive.authorizing = false;
                    match result {
                        Ok(status) if status.can_backup() => {
                            s.show_toast("Google Drive 已连接，本机可写入并备份。", false, false);
                        }
                        Ok(status) if status.authorization == DriveAuthorization::Authorized => {
                            s.show_toast("云盘授权已保存，当前工作区仍为只读。", false, false);
                        }
                        Ok(_) => s.clear_toast(),
                        Err(e) => s.show_toast(e.to_string(), true, false),
                    }
                    cx.notify();
                });
                refresh_store(store, cx);
            });
        }
    })
    .detach();
}

pub fn dispatch(store: Entity<AppStore>, action: Action, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else {
        return;
    };
    if store.read(cx).drive.action() != Some(action) {
        return;
    }
    if action == Action::Authorize {
        return authorize(store, cx);
    }
    store.update(cx, |s, cx| {
        s.drive.checking = true;
        s.clear_toast();
        cx.notify();
    });
    let rx = cx.global::<TokioBridge>().spawn_for_ui(async move {
        if action == Action::Takeover {
            takeover_device_lock(&rt).await?;
        } else {
            check_drive_lock(&rt, None).await;
        }
        Ok::<_, anyhow::Error>(rt.service.drive_status().can_backup())
    });
    cx.spawn(async move |cx| {
        if let Ok(result) = rx.await {
            store.update(cx, |s, cx| {
                s.drive.checking = false;
                match result {
                    Ok(true) => s.show_toast("已确认设备状态，本机可写入。", false, false),
                    Err(e) => s.show_toast(e.to_string(), true, false),
                    Ok(false) => {}
                }
                cx.notify();
            });
        }
    })
    .detach();
}

pub fn dispatch_drive_backup(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else {
        return;
    };
    if !store.read(cx).drive.can_backup() {
        return;
    }
    store.update(cx, |s, cx| {
        s.drive.backing_up = true;
        cx.notify();
    });
    let rx = cx
        .global::<TokioBridge>()
        .spawn_for_ui(async move { run_drive_snapshot_backup(&rt, "manual").await });
    cx.spawn(async move |cx| {
        if let Ok(result) = rx.await {
            store.update(cx, |s, cx| {
                s.drive.backing_up = false;
                match result {
                    Ok(_) => s.show_toast("Google Drive 快照备份成功。", false, false),
                    Err(e) if !s.drive.status.read_only() => {
                        s.show_toast(format!("云端备份失败：{e}"), true, false)
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};
    use ozon_sel_core::{drive::DriveIssue, models::DeviceLockInfo};

    #[test]
    fn backup_timestamps_use_the_same_local_clock_for_all_drive_views() {
        assert_eq!(
            backup_time("2026-12-22T05:45:00Z"),
            backup_time("2026-12-22T13:45:00+08:00")
        );
        assert_eq!(backup_time(""), "时间未知");
    }

    #[test]
    fn banner_actions_are_exclusive_and_match_the_cause() {
        let mut ui = DriveUi::default();
        assert_eq!(ui.action(), None);
        assert!(!ui.can_backup() && !ui.can_list());
        for (issue, action) in [
            (DriveIssue::Keyring, Action::Retry),
            (DriveIssue::LegacyLock, Action::Retry),
            (DriveIssue::LockInvalid, Action::Retry),
            (DriveIssue::Server, Action::Retry),
            (DriveIssue::GrantExpired, Action::Authorize),
            (DriveIssue::MissingRefresh, Action::Authorize),
            (DriveIssue::Unauthorized, Action::Authorize),
            (DriveIssue::Permissions, Action::Authorize),
        ] {
            ui.apply(DriveStatus::default().failed(issue));
            assert_eq!(ui.action(), Some(action));
            assert!(!ui.can_backup() && !ui.can_list());
            assert!(ui.status.remote().is_none());
            assert_ne!(ui.label(), "已连接");
        }
        let now = Utc::now();
        let mut remote = DeviceLockInfo {
            device_id: "other".into(),
            hostname: "test".into(),
            heartbeat_at: now.to_rfc3339(),
            is_other_device: true,
        };
        ui.apply(DriveStatus::checked(Some(remote.clone()), now, None));
        assert_eq!(ui.action(), Some(Action::Takeover));
        assert!(ui.can_list() && !ui.can_backup());
        remote.heartbeat_at = (now - Duration::minutes(16)).to_rfc3339();
        ui.apply(DriveStatus::checked(Some(remote), now, None));
        assert_eq!(ui.action(), Some(Action::Retry));
        assert!(ui.status.remote().is_none());
    }

    #[test]
    fn lease_and_refresh_expiry_gate_writes_and_heartbeat_does_not_reload_snapshots() {
        let mut ui = DriveUi::default();
        let now = Utc::now();
        ui.apply(DriveStatus::checked(None, now, None));
        assert!(ui.can_backup() && ui.can_list());
        assert_eq!(ui.label(), "已连接");
        let current = ui.snapshot_revision;
        ui.apply(DriveStatus::checked(None, now + Duration::minutes(1), None));
        assert_eq!(ui.snapshot_revision, current);
        assert_eq!(ui.action(), None);
        ui.apply(DriveStatus::checked(
            None,
            now,
            Some(now + Duration::days(2)),
        ));
        assert_eq!(ui.action(), Some(Action::Authorize));
        assert!(ui.can_backup());
        ui.authorizing = true;
        assert!(!ui.can_backup() && ui.action().is_none());
        ui.authorizing = false;
        ui.apply(DriveStatus::checked(
            None,
            now - Duration::minutes(16),
            None,
        ));
        assert!(!ui.can_backup() && ui.status.read_only());
        assert_eq!(ui.action(), Some(Action::Retry));
        ui.apply(DriveStatus::checked(
            None,
            now,
            Some(now - Duration::seconds(1)),
        ));
        assert!(!ui.can_backup() && ui.status.read_only());
        assert_eq!(ui.action(), Some(Action::Authorize));
        ui.checking = true;
        assert!(ui.action().is_none());
    }
}
