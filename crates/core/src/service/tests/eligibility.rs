use super::setup_service;
use crate::models::AppSettings;
use crate::service::eligibility::{valid_key, Policy, Previous, ProductState, Reason};
use chrono::{Days, NaiveDate};
use serde_json::json;

fn policy() -> Policy {
    Policy {
        date: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        cooldown_days: 30,
        growth_pct: 50,
    }
}

fn history(days: u64, sales: Option<i64>) -> ProductState {
    ProductState {
        previous: Some(Previous {
            date: policy().date - Days::new(days),
            sales,
            historical_snapshot: false,
        }),
        ..Default::default()
    }
}

#[test]
fn exact_sales_and_calendar_boundaries() {
    let p = policy();
    assert_eq!(
        p.check(&ProductState::default(), false, None, false),
        Reason::New
    );
    assert_eq!(
        p.check(&history(30, None), false, None, false),
        Reason::WindowElapsed
    );
    assert_eq!(
        p.check(&history(0, Some(1)), true, Some(100), false),
        Reason::AlreadySelected
    );
    for days in [1, 29] {
        let state = history(days, Some(1000));
        assert_eq!(p.check(&state, false, Some(1499), false), Reason::Recent);
        assert_eq!(
            p.check(&state, false, Some(1500), false),
            Reason::SalesGrowth
        );
        assert_eq!(p.check(&state, false, None, false), Reason::MissingSales);
    }
    let custom = Policy {
        cooldown_days: 3,
        growth_pct: 25,
        ..p
    };
    assert_eq!(
        custom.check(&history(2, Some(100)), false, Some(125), false),
        Reason::SalesGrowth
    );
    assert_eq!(
        custom.check(&history(3, None), false, None, false),
        Reason::WindowElapsed
    );
    assert_eq!(
        p.check(&history(1, Some(i64::MAX)), false, Some(i64::MAX), false),
        Reason::Recent
    );
    for sales in [None, Some(0), Some(-1)] {
        assert_eq!(
            p.check(&history(1, sales), false, Some(9999), false),
            Reason::MissingSales
        );
    }
}

#[test]
fn decisions_and_exclusions_override_even_large_growth() {
    let mut state = history(365, Some(1));
    let reason = |s: &ProductState| policy().check(s, false, Some(9000), false);
    for (action, expected) in [
        ("pass", Reason::Passed),
        ("candidate", Reason::Candidate),
        ("watch", Reason::Watch),
        ("research", Reason::InResearch),
    ] {
        state.decision = Some(action.into());
        assert_eq!(reason(&state), expected);
        assert_eq!(policy().check(&state, true, Some(9999), false), expected);
    }
    state.decision = None;
    state.open_task = true;
    assert_eq!(reason(&state), Reason::InResearch);
    state.open_task = false;
    state.developed = true;
    assert_eq!(reason(&state), Reason::Developed);
    state.developed = false;
    assert_eq!(
        policy().check(&state, false, Some(9999), true),
        Reason::KeywordExcluded
    );
    assert!(valid_key("ozon:100", "100"));
    assert!(!valid_key("ozon:100", "101"));
    assert!(!valid_key("ozon:", ""));
    assert!(!valid_key("ozon: 1", " 1"));
}

#[tokio::test]
async fn old_and_damaged_dedup_settings_preserve_other_preferences() {
    let svc = setup_service().await;
    let mut raw = json!(AppSettings::default());
    raw["rec_count"] = json!(47);
    raw["resurface_sales_growth_pct"] = json!(25);
    raw["pass_cooldown_days"] = json!(17);
    raw.as_object_mut()
        .unwrap()
        .remove("recommendation_cooldown_days");
    raw.as_object_mut()
        .unwrap()
        .remove("recommendation_growth_pct");
    for damaged in [false, true] {
        if damaged {
            raw["recommendation_cooldown_days"] = json!("bad");
            raw["recommendation_growth_pct"] = json!(0);
        }
        sqlx::query("INSERT OR REPLACE INTO settings VALUES ('app_settings', ?, 'now')")
            .bind(raw.to_string())
            .execute(svc.db().pool())
            .await
            .unwrap();
        let mut settings = svc.get_settings().await.unwrap();
        assert_eq!(settings.rec_count, 47);
        assert_eq!(settings.pass_cooldown_days, 17);
        assert_eq!(settings.recommendation_cooldown_days, 30);
        assert_eq!(settings.recommendation_growth_pct, 50);
        settings.recommendation_cooldown_days = 500;
        settings.recommendation_growth_pct = 75;
        svc.update_settings(settings).await.unwrap();
        let ctx = svc.get_run_context("daily", "test").await.unwrap();
        assert_eq!(ctx.settings.recommendation_cooldown_days, 365);
        assert_eq!(ctx.settings.recommendation_growth_pct, 75);
    }
}
