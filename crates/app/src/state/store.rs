use crate::runtime::background::{
    run_drive_snapshot_backup, takeover_device_lock, trigger_dxm_sync, AppRuntime, GlobalRuntime,
};
use crate::runtime::assistants::AssistantOverview;
use crate::runtime::platform::apply_autostart;
use crate::runtime::tokio_bridge::TokioBridge;
use crate::state::navigation::{NavTab, SettingsSection};
use gpui_kit::*;
use ozon_sel_core::integrations::Assistant;
use ozon_sel_core::models::*;
use ozon_sel_core::service::AppEvent;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct ToastNotice {
    pub message: String,
    pub is_error: bool,
    pub allow_undo: bool,
}

#[derive(Clone, Default)]
pub struct AppStore {
    pub active_tab: NavTab,
    pub settings_section: SettingsSection,
    pub focus_explore_key: Option<String>,
    pub focus_research_key: Option<String>,
    pub setup_banner_dismissed: bool,
    pub loading: bool,
    refresh_generation: u64,

    pub settings: AppSettings,
    pub queue: Option<TodayQueueResponse>,
    pub tasks: Vec<ResearchTaskView>,
    pub latest_reports: Vec<ResearchReportView>,
    pub runs: Vec<RecRunSummary>,
    pub insights: Vec<InsightHistoryEntry>,
    pub watch_pool: Vec<WatchPoolItem>,
    pub candidate_pool: Vec<CandidatePoolItem>,
    pub passed_pool: Vec<PassedPoolItem>,
    pub developed_summary: Option<DevelopedPoolSummary>,
    pub feedback: Option<FeedbackSummary>,
    pub credentials: Vec<CredentialStatusItem>,
    pub health: Option<SystemHealthStatus>,
    pub assistants: Option<AssistantOverview>,
    pub toast: Option<ToastNotice>,
}

#[derive(Clone)]
pub struct GlobalAppStore(pub Entity<AppStore>);
impl Global for GlobalAppStore {}

struct LoadedSnapshot {
    queue: Option<TodayQueueResponse>,
    tasks: Vec<ResearchTaskView>,
    latest_reports: Vec<ResearchReportView>,
    runs: Vec<RecRunSummary>,
    insights: Vec<InsightHistoryEntry>,
    watch_pool: Vec<WatchPoolItem>,
    candidate_pool: Vec<CandidatePoolItem>,
    passed_pool: Vec<PassedPoolItem>,
    developed_summary: Option<DevelopedPoolSummary>,
    feedback: Option<FeedbackSummary>,
    settings: Option<AppSettings>,
    credentials: Vec<CredentialStatusItem>,
    health: Option<SystemHealthStatus>,
}

impl AppStore {
    pub fn all_today_products(&self) -> &[ExploreCardItem] {
        match &self.queue {
            Some(q) if !q.all_items.is_empty() => &q.all_items,
            Some(q) => &q.items,
            None => &[],
        }
    }

    pub fn known_product_titles(&self) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        let mut insert_pair = |pk: &str, sku: &str, zh: Option<&str>, ru: &str| {
            let title = zh
                .filter(|s| !s.is_empty())
                .unwrap_or(ru)
                .trim()
                .to_string();
            if title.is_empty() {
                return;
            }
            if !pk.is_empty() {
                map.entry(pk.to_string()).or_insert_with(|| title.clone());
            }
            if !sku.is_empty() {
                map.entry(sku.to_string()).or_insert_with(|| title.clone());
                map.entry(format!("ozon:{sku}")).or_insert_with(|| title);
            }
        };
        for p in self.all_today_products() {
            insert_pair(&p.product_key, &p.sku, p.title_zh.as_deref(), &p.title_ru);
        }
        for w in &self.watch_pool {
            insert_pair(&w.product_key, &w.sku, w.title_zh.as_deref(), &w.title_ru);
        }
        for c in &self.candidate_pool {
            insert_pair(&c.product_key, &c.sku, c.title_zh.as_deref(), &c.title_ru);
        }
        for p in &self.passed_pool {
            insert_pair(&p.product_key, &p.sku, p.title_zh.as_deref(), &p.title_ru);
        }
        if let Some(dev) = &self.developed_summary {
            for d in &dev.items {
                insert_pair(&d.product_key, "", d.title_zh.as_deref(), &d.title_ru);
            }
        }
        for t in &self.tasks {
            insert_pair(&t.product_key, &t.sku, t.title_zh.as_deref(), &t.title_ru);
        }
        map
    }

    pub fn pools_total_count(&self) -> usize {
        self.watch_pool.len()
            + self.candidate_pool.len()
            + self
                .developed_summary
                .as_ref()
                .map(|d| d.items.len())
                .unwrap_or(0)
    }

    pub fn read_only_lock(&self) -> Option<&DeviceLockInfo> {
        self.health
            .as_ref()
            .and_then(|h| h.read_only_lock.as_ref())
            .filter(|l| l.is_other_device)
    }

    pub fn set_tab(&mut self, tab: NavTab) {
        self.active_tab = tab;
        if tab == NavTab::Settings {
            self.settings_section = SettingsSection::General;
        }
    }

    pub fn open_wizard(&mut self) {
        self.settings_section = SettingsSection::Wizard;
        self.active_tab = NavTab::Settings;
    }

    pub fn jump_to_product(&mut self, product_key: String) {
        self.focus_explore_key = Some(product_key);
        self.active_tab = NavTab::Explore;
    }

    pub fn jump_to_research(&mut self, product_key: Option<String>) {
        self.focus_research_key = product_key;
        self.active_tab = NavTab::Research;
    }

    pub fn show_toast(&mut self, message: impl Into<String>, is_error: bool, allow_undo: bool) {
        self.toast = Some(ToastNotice {
            message: message.into(),
            is_error,
            allow_undo,
        });
    }

    pub fn clear_toast(&mut self) {
        self.toast = None;
    }
}

async fn load_all_from_runtime(rt: Arc<AppRuntime>) -> LoadedSnapshot {
    let svc = &rt.service;
    let (
        queue,
        tasks,
        latest_reports,
        runs,
        insights,
        watch_pool,
        candidate_pool,
        passed_pool,
        developed_summary,
        feedback,
        settings,
        credentials,
        health,
    ) = tokio::join!(
        svc.get_today_queue(),
        svc.list_research_tasks(),
        svc.list_latest_research_reports(),
        svc.list_rec_runs(60),
        svc.list_insight_history(30),
        svc.list_watch_pool(),
        svc.list_candidate_pool(),
        svc.list_passed_pool(200),
        svc.get_developed_pool_summary(),
        svc.get_feedback_summary(),
        svc.get_settings(),
        svc.list_credential_statuses(),
        svc.get_system_health(),
    );

    LoadedSnapshot {
        queue: queue.ok(),
        tasks: tasks.unwrap_or_default(),
        latest_reports: latest_reports.unwrap_or_default(),
        runs: runs.unwrap_or_default(),
        insights: insights.unwrap_or_default(),
        watch_pool: watch_pool.unwrap_or_default(),
        candidate_pool: candidate_pool.unwrap_or_default(),
        passed_pool: passed_pool.unwrap_or_default(),
        developed_summary: developed_summary.ok(),
        feedback: feedback.ok(),
        settings: settings.ok(),
        credentials: credentials.unwrap_or_default(),
        health: health.ok(),
    }
}

pub fn refresh_store(store: Entity<AppStore>, cx: &mut App) {
    if cx.try_global::<GlobalAppStore>().is_none_or(|current| current.0 != store) { return; }
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();

    let generation = store.update(cx, |s, cx| {
        s.loading = true;
        s.refresh_generation = s.refresh_generation.wrapping_add(1);
        cx.notify();
        s.refresh_generation
    });

    let rx = tokio.spawn_for_ui(async move { load_all_from_runtime(rt).await });
    cx.spawn(async move |cx| {
        if let Ok(loaded) = rx.await {
            store.update(cx, |s, cx| {
                // A snapshot started before an assistant switch must not restore old heartbeats.
                if generation != s.refresh_generation {
                    return;
                }
                s.loading = false;
                s.queue = loaded.queue;
                s.tasks = loaded.tasks;
                s.latest_reports = loaded.latest_reports;
                s.runs = loaded.runs;
                s.insights = loaded.insights;
                s.watch_pool = loaded.watch_pool;
                s.candidate_pool = loaded.candidate_pool;
                s.passed_pool = loaded.passed_pool;
                s.developed_summary = loaded.developed_summary;
                s.feedback = loaded.feedback;
                if let Some(settings) = loaded.settings {
                    s.settings = settings;
                }
                s.credentials = loaded.credentials;
                s.health = loaded.health;
                cx.notify();
            });
        }
    })
    .detach();
}

pub fn subscribe_store_events(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let mut rx = rt.service.subscribe();
    let session = rt.service.session().clone();

    cx.spawn(async move |cx| {
        loop {
            let event = tokio::select! {
                _ = session.revoked() => break,
                ev = rx.recv() => ev,
            };
            let ev = match event {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => AppEvent::DeviceLockChanged,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };
            if !session.active() { break; }
            if matches!(&ev, AppEvent::DeviceLockChanged) {
                cx.update(|cx| crate::update_tray(cx));
            }
            let mut should_refresh = false;
            match ev {
                AppEvent::McpToolCalled { caller, tool_name, result, ts } if result == "ok" => {
                    store.update(cx, |s, cx| {
                        if let Some(assistants) = &mut s.assistants {
                            if Assistant::from_caller(&caller) == Some(assistants.active) {
                                assistants.last_contact = Some(ts);
                                should_refresh = tool_name == "claim_research_task";
                                cx.notify();
                            }
                        }
                    });
                }
                AppEvent::RecommendationsUpdated { .. }
                | AppEvent::DeviceLockChanged
                | AppEvent::ResearchTaskUpdated { .. }
                | AppEvent::ResearchReportSubmitted { .. }
                | AppEvent::RunStatusReported { .. }
                | AppEvent::GoogleDriveConnected { .. } => {
                    should_refresh = true;
                }
                _ => {}
            }
            if should_refresh {
                let store_clone = store.clone();
                cx.update(|cx| refresh_store(store_clone, cx));
            }
        }
    })
    .detach();
}

pub fn dispatch_decision(
    store: Entity<AppStore>,
    input: DecisionInput,
    toast_label: String,
    cx: &mut App,
) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let rx = tokio.spawn_for_ui(async move { rt.service.submit_decision(input).await });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(_) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(toast_label, false, true);
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("提交决策失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}

pub fn dispatch_undo(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let rx = tokio.spawn_for_ui(async move { rt.service.undo_last_decision().await });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(Some(_)) => {
                    store.update(cx, |s, cx| {
                        s.show_toast("已撤销上一步选品操作", false, false);
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Ok(None) => {
                    store.update(cx, |s, cx| {
                        s.show_toast("没有可撤销的近期操作", false, false);
                        cx.notify();
                    });
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("撤销失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}

pub fn dispatch_save_settings(store: Entity<AppStore>, next: AppSettings, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let autostart = next.autostart;
    let changed = store.read(cx).settings.autostart != autostart;
    let rx = tokio.spawn_for_ui(async move {
        let saved = rt.service.update_settings(next).await?;
        if changed {
            rt.service.session().check()?;
            apply_autostart(autostart)?;
        }
        Ok::<AppSettings, anyhow::Error>(saved)
    });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(saved) => {
                    store.update(cx, |s, cx| {
                        s.settings = saved;
                        s.show_toast("系统设置已保存", false, false);
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("保存设置失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}

pub fn dispatch_dxm_sync(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let rx = tokio.spawn_for_ui(async move { trigger_dxm_sync(&rt).await });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(rep) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(
                            format!(
                                "店小秘同步完成：{} 店铺 · {} SKU",
                                rep.shops_synced, rep.products_synced
                            ),
                            false,
                            false,
                        );
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("店小秘同步失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}

pub fn dispatch_drive_backup(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let rx = tokio.spawn_for_ui(async move { run_drive_snapshot_backup(&rt, "manual").await });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(_) => {
                    store.update(cx, |s, cx| {
                        s.show_toast("Google Drive 快照备份成功", false, false);
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("云端备份失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}

pub fn dispatch_takeover_lock(store: Entity<AppStore>, cx: &mut App) {
    let Some(rt) = GlobalRuntime::active(cx) else { return; };
    let tokio = cx.global::<TokioBridge>().clone();
    let retry = rt.service.drive_unverified();
    let rx = tokio.spawn_for_ui(async move {
        if retry {
            crate::runtime::background::check_drive_lock(&rt, false).await;
            if let Some(lock) = rt.service.get_read_only_lock().filter(|l| l.device_id.is_empty()) {
                anyhow::bail!("{}", lock.hostname);
            }
            Ok(())
        } else {
            takeover_device_lock(&rt).await
        }
    });

    cx.spawn(async move |cx| {
        if let Ok(res) = rx.await {
            cx.update(|cx| match res {
                Ok(()) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(if retry {"已更新设备状态"} else {"设备接管请求已完成"}, false, false);
                        cx.notify();
                    });
                    refresh_store(store, cx);
                }
                Err(e) => {
                    store.update(cx, |s, cx| {
                        s.show_toast(format!("设备状态更新失败：{e}"), true, false);
                        cx.notify();
                    });
                }
            });
        }
    })
    .detach();
}
