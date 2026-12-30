//! One set of daily admission rules shared by the assistant's preview and the writer.
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    New,
    WindowElapsed,
    SalesGrowth,
    AlreadySelected,
    InvalidSku,
    DuplicateInBatch,
    Passed,
    Watch,
    Candidate,
    InResearch,
    Developed,
    AlreadySelling,
    KeywordExcluded,
    Recent,
    MissingSales,
    UnknownCategory,
    OutsideScope,
    UnverifiedQuota,
    CategoryFull,
    TargetFull,
    DailyLimit,
}

impl Reason {
    pub fn admits_new(self) -> bool {
        matches!(self, Self::New | Self::WindowElapsed | Self::SalesGrowth)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Previous {
    pub date: NaiveDate,
    pub sales: Option<i64>,
    pub historical_snapshot: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ProductState {
    pub decision: Option<String>,
    pub developed: bool,
    pub already_selling: bool,
    pub known_keyword_ru: Option<String>,
    pub open_task: bool,
    pub previous: Option<Previous>,
}

#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub date: NaiveDate,
    pub cooldown_days: i64,
    pub growth_pct: i64,
}

pub fn valid_key(key: &str, sku: &str) -> bool {
    !sku.is_empty()
        && sku.bytes().all(|v| v.is_ascii_digit())
        && key.strip_prefix("ozon:") == Some(sku)
}

impl Policy {
    pub fn check(
        self,
        state: &ProductState,
        selected_today: bool,
        sales: Option<i64>,
        keyword_excluded: bool,
    ) -> Reason {
        match state.decision.as_deref() {
            Some("pass") => return Reason::Passed,
            Some("watch") => return Reason::Watch,
            Some("candidate") => return Reason::Candidate,
            Some(_) => return Reason::InResearch,
            None => {}
        }
        if state.developed {
            return Reason::Developed;
        }
        if state.already_selling {
            return Reason::AlreadySelling;
        }
        if state.open_task {
            return Reason::InResearch;
        }
        if keyword_excluded {
            return Reason::KeywordExcluded;
        }
        if selected_today {
            return Reason::AlreadySelected;
        }
        let Some(previous) = state.previous else {
            return Reason::New;
        };
        let age = (self.date - previous.date).num_days();
        if age >= self.cooldown_days {
            return Reason::WindowElapsed;
        }
        let Some((old, new)) = previous
            .sales
            .zip(sales)
            .filter(|(old, new)| *old > 0 && *new >= 0)
        else {
            return Reason::MissingSales;
        };
        // No rounding before the boundary and no overflow, even for i64::MAX.
        if age > 0 && i128::from(new) * 100 >= i128::from(old) * (100 + i128::from(self.growth_pct))
        {
            Reason::SalesGrowth
        } else {
            Reason::Recent
        }
    }
}
