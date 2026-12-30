//! Count each selected SKU once using this run's scope, including processed items.
use super::eligibility::Reason;
use crate::categories::category_id;
use crate::category_scope::{
    canonical_category_id, sanitize_target_categories, TargetCategoryRule, MAX_TOTAL_CATEGORY_QUOTA,
};
use crate::models::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scope {
    pub requested: i64,
    pub rules: Vec<TargetCategoryRule>,
}

impl Scope {
    pub fn new(settings: &AppSettings) -> Self {
        let mut rules = if settings.category_scope_enabled {
            sanitize_target_categories(settings.target_categories.clone())
        } else {
            vec![]
        };
        for rule in &mut rules {
            rule.id.make_ascii_lowercase();
        }
        if rules.is_empty() {
            Self::global(settings.rec_count)
        } else {
            Self {
                requested: rules.iter().map(|r| r.quota).sum(),
                rules,
            }
        }
    }

    pub fn global(count: i64) -> Self {
        Self {
            requested: count.clamp(1, MAX_TOTAL_CATEGORY_QUOTA),
            rules: vec![],
        }
    }

    /// Use a canonical ID or a verified category path. An explicitly supplied,
    /// invalid ID cannot be rescued by an unrelated free-form description.
    pub fn resolve(&self, id: Option<&str>, label: Option<&str>) -> Option<String> {
        let explicit = id.filter(|i| !i.trim().is_empty());
        let raw = explicit.or(label)?.trim();
        if let Some(found) = category_id(raw) {
            if let (Some(_), Some(path)) = (explicit, label.and_then(category_id)) {
                if path.split_once('/').is_some_and(|(root, _)| root == found) {
                    return Some(path.into());
                }
                if path != found && !found.split_once('/').is_some_and(|(root, _)| root == path) {
                    return None;
                }
            }
            return Some(found.into());
        }
        // An older taxonomy may include a configured ID no longer in the tree.
        let id = raw.to_ascii_lowercase();
        self.rules
            .iter()
            .find(|r| r.id == canonical_category_id(&id))
            .map(|r| r.id.clone())
    }

    /// Historical paths can contain retired subcategories. A verified root
    /// still excludes unrelated quotas from the ambiguity.
    pub fn historical_id(&self, raw: &str) -> Option<String> {
        self.resolve(None, Some(raw)).or_else(|| {
            let (parent, _) = raw.split_once(['/', '>', '›', '＞', '／'])?;
            category_id(parent)
                .filter(|id| !id.contains('/'))
                .map(str::to_owned)
        })
    }

    pub fn matching_rule(&self, id: &str) -> Option<&TargetCategoryRule> {
        self.rules.iter().find(|r| r.id == id).or_else(|| {
            let (root, _) = id.split_once('/')?;
            self.rules.iter().find(|r| r.id == root)
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyPlan {
    pub run_date: String,
    pub requested: i64,
    pub day_total: i64,
    pub selected_keys: BTreeSet<String>,
    pub scope_selected: i64,
    pub remaining: i64,
    pub selected_by_category: BTreeMap<String, i64>,
    pub remaining_by_category: BTreeMap<String, i64>,
    pub blocked_category_ids: BTreeSet<String>,
    pub limited_by_daily_cap: i64,
}

pub struct Quota<'a> {
    scope: &'a Scope,
    plan: DailyPlan,
}

impl<'a> Quota<'a> {
    pub fn empty(scope: &'a Scope, run_date: &str) -> Self {
        Self {
            scope,
            plan: DailyPlan {
                run_date: run_date.to_owned(),
                requested: scope.requested,
                day_total: 0,
                selected_keys: BTreeSet::new(),
                scope_selected: 0,
                remaining: scope.requested,
                selected_by_category: scope.rules.iter().map(|r| (r.id.clone(), 0)).collect(),
                remaining_by_category: scope
                    .rules
                    .iter()
                    .map(|r| (r.id.clone(), r.quota))
                    .collect(),
                blocked_category_ids: BTreeSet::new(),
                limited_by_daily_cap: 0,
            },
        }
    }

    pub fn plan(&self) -> &DailyPlan {
        &self.plan
    }

    /// Called for committed rows and for each new selection in rank order.
    pub fn record(&mut self, key: &str, id: Option<&str>) {
        let plan = &mut self.plan;
        if !plan.selected_keys.insert(key.to_owned()) {
            return;
        }
        plan.day_total += 1;
        let open = if self.scope.rules.is_empty() {
            plan.scope_selected = plan.day_total;
            (plan.requested - plan.day_total).max(0)
        } else {
            if let Some(rule) = id.and_then(|i| self.scope.matching_rule(i)) {
                plan.scope_selected += 1;
                *plan
                    .selected_by_category
                    .entry(rule.id.clone())
                    .or_default() += 1;
            }
            // An unknown row can belong to any rule. Root-only evidence only
            // affects children of that root, never an unrelated category.
            for rule in &self.scope.rules {
                if id.is_none()
                    || rule
                        .id
                        .split_once('/')
                        .is_some_and(|(root, _)| Some(root) == id)
                {
                    plan.blocked_category_ids.insert(rule.id.clone());
                }
                let left = (rule.quota - plan.selected_by_category[&rule.id]).max(0);
                if left == 0 {
                    plan.blocked_category_ids.remove(&rule.id);
                }
                let blocked = plan.blocked_category_ids.contains(&rule.id);
                plan.remaining_by_category
                    .insert(rule.id.clone(), if blocked { 0 } else { left });
            }
            plan.remaining_by_category.values().sum()
        };
        plan.remaining = open.min((MAX_TOTAL_CATEGORY_QUOTA - plan.day_total).max(0));
        plan.limited_by_daily_cap = open - plan.remaining;
    }

    /// On success return the one rule that will be charged for this SKU.
    pub fn admit(
        &self,
        id: Option<&str>,
        require_category: bool,
    ) -> Result<Option<String>, Reason> {
        if require_category && id.is_none() {
            return Err(Reason::UnknownCategory);
        }
        if self.plan.day_total >= MAX_TOTAL_CATEGORY_QUOTA {
            return Err(Reason::DailyLimit);
        }
        if self.scope.rules.is_empty() {
            return if self.plan.remaining > 0 {
                Ok(None)
            } else {
                Err(Reason::TargetFull)
            };
        }
        let rule = self
            .scope
            .matching_rule(id.ok_or(Reason::UnknownCategory)?)
            .ok_or(Reason::OutsideScope)?;
        if self.plan.blocked_category_ids.contains(&rule.id) {
            return Err(Reason::UnverifiedQuota);
        }
        if self.plan.remaining_by_category[&rule.id] <= 0 {
            return Err(Reason::CategoryFull);
        }
        Ok(Some(rule.id.clone()))
    }
}
