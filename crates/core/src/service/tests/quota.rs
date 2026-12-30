use super::super::eligibility::Reason;
use super::super::quota::{Quota, Scope};
use crate::{category_scope::TargetCategoryRule, models::AppSettings};

const PET: &str = "pet-products";
const PET_CHILD: &str = "pet-products/walks-and-training-accessories";
const LIGHT: &str = "construction-and-renovation/household-lighting";

fn scope(ids: &[&str]) -> Scope {
    Scope::new(&AppSettings {
        category_scope_enabled: true,
        target_categories: ids
            .iter()
            .map(|id| TargetCategoryRule {
                id: id.to_string(),
                name_zh: id.to_string(),
                path_zh: String::new(),
                name_ru: String::new(),
                name_en: String::new(),
                quota: 5,
            })
            .collect(),
        ..Default::default()
    })
}

#[test]
fn coverage_uses_current_rules_with_exact_and_most_specific_matches() {
    let scope = scope(&[PET, "PET-PRODUCTS"]);
    assert_eq!(scope.requested, 5);
    assert_eq!(
        scope
            .resolve(None, Some("建筑和装修 / 家用照明"))
            .as_deref(),
        Some(LIGHT)
    );
    assert_eq!(
        scope
            .resolve(None, Some("宠物用品 > 步行和训练配件"))
            .as_deref(),
        Some(PET_CHILD)
    );
    assert_eq!(scope.resolve(None, Some("宠物用品和其他")).as_deref(), None);
    assert_eq!(
        scope
            .resolve(
                Some("pet-products/pet-products/walks-and-training-accessories"),
                None
            )
            .as_deref(),
        Some(PET_CHILD)
    );
    assert_eq!(
        scope
            .resolve(Some(PET), Some("宠物用品 / 步行和训练配件"))
            .as_deref(),
        Some(PET_CHILD)
    );
    assert_eq!(
        scope.resolve(Some(PET), Some("建筑和装修 / 家用照明")),
        None
    );
    assert_eq!(
        scope.historical_id("宠物用品 / 已下线的子类").as_deref(),
        Some(PET)
    );
    let mut q = Quota::empty(&scope, "2026-08-01");
    for i in 0..8 {
        q.record(&format!("ozon:{i}"), Some(LIGHT));
    }
    assert_eq!((q.plan().day_total, q.plan().remaining), (8, 5));
    assert_eq!(q.admit(Some(LIGHT), true), Err(Reason::OutsideScope));
    for i in 8..10 {
        q.record(&format!("ozon:{i}"), Some(PET_CHILD));
    }
    q.record("ozon:9", Some(PET));
    assert_eq!((q.plan().scope_selected, q.plan().remaining), (2, 3));
    for i in 10..13 {
        q.record(&format!("ozon:{i}"), Some(PET));
    }
    assert_eq!((q.plan().day_total, q.plan().remaining), (13, 0));
    assert_eq!(q.admit(Some(PET_CHILD), true), Err(Reason::CategoryFull));
}

#[test]
fn uncertain_membership_pauses_only_related_children_and_no_double_charge() {
    let scope = scope(&[PET_CHILD, LIGHT, PET]);
    let mut q = Quota::empty(&scope, "2026-08-01");
    q.record("ozon:1", Some(PET_CHILD));
    assert_eq!(q.plan().remaining_by_category[PET_CHILD], 4);
    assert_eq!(q.plan().remaining_by_category[PET], 5);
    q.record("ozon:2", Some(PET));
    assert_eq!(q.admit(Some(PET_CHILD), true), Err(Reason::UnverifiedQuota));
    assert_eq!(q.admit(Some(LIGHT), true), Ok(Some(LIGHT.into())));
    assert_eq!(q.plan().remaining, 9);
    q.record("ozon:3", None);
    assert_eq!(q.plan().remaining, 0);
}

#[test]
fn global_mode_and_daily_cap_include_other_categories() {
    let scope = scope(&[PET]);
    let mut q = Quota::empty(&scope, "2026-08-01");
    for i in 0..98 {
        q.record(&format!("ozon:{i}"), Some(LIGHT));
    }
    assert_eq!((q.plan().remaining, q.plan().limited_by_daily_cap), (2, 3));
    for i in 98..100 {
        q.record(&format!("ozon:{i}"), Some(PET));
    }
    assert_eq!(q.admit(Some(PET), true), Err(Reason::DailyLimit));
    for (count, remaining) in [(20, 0), (40, 15)] {
        let all = Scope::new(&AppSettings {
            rec_count: count,
            category_scope_enabled: false,
            target_categories: scope.rules.clone(),
            ..Default::default()
        });
        let mut q = Quota::empty(&all, "2026-08-01");
        for i in 0..25 {
            q.record(&format!("ozon:{i}"), None);
        }
        assert_eq!(q.plan().remaining, remaining);
        assert_eq!(q.plan().scope_selected, 25);
    }
}
