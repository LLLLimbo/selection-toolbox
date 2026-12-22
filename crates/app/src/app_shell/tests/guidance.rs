use super::sample;
use crate::onboarding::{guidance, Target};
use crate::runtime::assistants::AssistantOverview;
use crate::state::{navigation::NavTab, store::AppStore};
use ozon_sel_core::{
    integrations::{Assistant, SetupStatus},
    models::{ExploreCardItem, SystemHealthStatus},
    service::DriveLock,
};
use serde_json::json;

pub(super) fn product() -> ExploreCardItem {
    serde_json::from_value(json!({
        "product_key":"existing", "sku":"789", "title_ru":"Карточка", "image_urls":[], "cached_images":[],
        "is_watchlisted":false, "watch_overdue":false, "tier":"A", "total_score":76.0, "long_tail":[],
        "reasons":[], "risks":[], "precedents":[], "feedback_adjustments":[], "data_incomplete":false,
        "current_decision":"watch"
    })).unwrap()
}

pub(super) fn assistant(active: Assistant) -> AssistantOverview {
    let profiles = Assistant::ALL
        .into_iter()
        .map(|assistant| {
            let mut status = SetupStatus {
                assistant,
                config_dir: Default::default(),
                detected: true,
                bridge_available: true,
                connection_name: "example".into(),
                snippet: json!({}),
                mcp_configured: true,
                mcp_matches: true,
                skills_installed: true,
                skills_up_to_date: true,
                schedule: Default::default(),
                task_files: (!assistant.is_workbuddy()).then_some(2),
            };
            status.schedule.daily_hour = 9;
            status.schedule.daily_minute = 5;
            status.schedule.timezone = "Asia/Shanghai".into();
            (assistant, status)
        })
        .collect();
    AssistantOverview {
        active,
        profiles,
        last_contact: None,
        has_schedule: true,
    }
}

pub(super) fn health() -> SystemHealthStatus {
    serde_json::from_value(json!({
        "overall":"ok", "warnings":[], "crons":[{"job_type":"daily", "overdue":false, "last_status":"ok"}],
        "dxm_item_count":0, "drive_consecutive_failures":0
    })).unwrap()
}

#[test]
fn invitations_depend_on_creation_and_the_first_valid_empty_queue() {
    let mut existing = AppStore::for_workspace(false, false);
    existing.queue = sample().queue;
    assert!(!existing.show_invitation());
    let mut s = AppStore::for_workspace(true, true);
    assert!(!s.show_invitation());
    s.queue = existing.queue;
    s.loading = true;
    assert!(!s.show_invitation());
    s.loading = false;
    s.drive.status.lock = DriveLock::Checking;
    assert!(!s.show_invitation());
    assert!(guidance(&s).target.is_none());
    s.drive.status.lock = DriveLock::Local;
    assert!(s.show_invitation());
    assert_eq!(guidance(&s).target, Some(Target::Import));
    s.set_tab(NavTab::History);
    s.set_tab(NavTab::Explore);
    assert!(!s.show_invitation());
    assert!(s.can_import);
}

#[test]
fn arrival_of_a_run_beats_setup_including_zero_results_and_processed_cards() {
    let mut s = sample();
    s.queue.as_mut().unwrap().run_date = Some("2026-12-20".into());
    assert!(!s.show_invitation());
    assert_eq!(guidance(&s).target, Some(Target::Report));
    s.queue.as_mut().unwrap().funnel = Some(serde_json::from_value(json!({"selected":0})).unwrap());
    assert_eq!(guidance(&s).target, Some(Target::Funnel));
    s.queue.as_mut().unwrap().all_items.push(product());
    assert_eq!(guidance(&s).target, Some(Target::Today));
    let q = s.queue.as_mut().unwrap();
    q.items = std::mem::take(&mut q.all_items);
    q.run_date = None;
    assert!(!s.show_invitation());
    assert_eq!(guidance(&s).target, Some(Target::Today));
}

#[test]
fn unknown_data_does_not_prompt_users_to_reconfigure() {
    let mut s = sample();
    s.loading = true;
    assert_eq!(guidance(&s).target, None);
    s.loading = false;
    assert_eq!(guidance(&s).target, Some(Target::Seerfar));
    s.credentials[0].configured = true;
    s.checking_assistants = true;
    assert_eq!(guidance(&s).target, None);
    s.checking_assistants = false;
    assert_eq!(guidance(&s).target, Some(Target::RetryAssistant));
    s.credentials.clear();
    assert_eq!(guidance(&s).target, Some(Target::RetryQueue));
    s.queue = None;
    assert_eq!(guidance(&s).target, Some(Target::RetryQueue));
    assert!(!s.show_invitation());
}

#[test]
fn schedule_contact_and_daily_run_are_separate_for_every_assistant() {
    for active in Assistant::ALL {
        let mut s = sample();
        s.credentials[0].configured = true;
        let mut all = assistant(active);
        if active.is_workbuddy() {
            all.has_schedule = false;
            s.assistants = Some(all.clone());
            assert_eq!(guidance(&s).target, Some(Target::Configure));
            all.has_schedule = true;
        }
        s.assistants = Some(all);
        assert_eq!(guidance(&s).target, Some(Target::RetryQueue));
        s.health = Some(health());
        let tip = guidance(&s);
        assert_eq!(tip.target, Some(Target::Status));
        for text in [active.label(), "09:05", "Asia/Shanghai", "尚未收到助手调用"] {
            assert!(tip.message.contains(text));
        }
        s.assistants.as_mut().unwrap().last_contact = Some("2026-12-21".into());
        assert!(!guidance(&s).message.contains("尚未收到"));
        for (overdue, status, expected) in [
            (true, "ok", "已超时"),
            (false, "failed", "失败"),
            (false, "partial", "部分完成"),
        ] {
            let job = &mut s.health.as_mut().unwrap().crons[0];
            job.overdue = overdue;
            job.last_status = status.into();
            assert!(guidance(&s).message.contains(expected));
        }
        for profile in s.assistants.as_mut().unwrap().profiles.values_mut() {
            profile.mcp_matches = false;
            profile.detected = false;
        }
        assert_eq!(guidance(&s).target, Some(Target::Configure));
        assert!(guidance(&s).message.contains("安装并登录"));
    }
}
