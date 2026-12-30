use chrono::{Days, NaiveDate, Utc};
use ozon_sel_core::models::{ExploreCardItem, RejectedHotItem, SelectionFunnel, TodayQueueResponse};
use ozon_sel_core::service::{selection_date, SelectionArchive};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DateFilter {
    #[default]
    All,
    Today,
    Yesterday,
    Week,
    On(NaiveDate),
}

impl DateFilter {
    pub fn single_day(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            Self::Today => Some(today),
            Self::Yesterday => today.pred_opt(),
            Self::On(day) => Some(day),
            Self::All | Self::Week => None,
        }
    }

    fn bounds(self, today: NaiveDate) -> (NaiveDate, NaiveDate) {
        match self {
            Self::All => (NaiveDate::MIN, NaiveDate::MAX),
            Self::Week => (today - Days::new(6), today),
            _ => {
                let date = self.single_day(today).unwrap_or(today);
                (date, date)
            }
        }
    }

    pub fn contains(self, day: Option<NaiveDate>, today: NaiveDate) -> bool {
        let (first, last) = self.bounds(today);
        day.map_or(self == Self::All, |d| (first..=last).contains(&d))
    }

    pub fn label(self, today: NaiveDate) -> String {
        match self {
            Self::All => "全部日期".to_owned(),
            Self::Week => format!("{} 至 {today}", today - Days::new(6)),
            _ => self.single_day(today).unwrap_or(today).to_string(),
        }
    }
}

pub(super) fn selection_today(archive: &SelectionArchive, fallback: &str) -> NaiveDate {
    let timezone = if archive.timezone.is_empty() {
        fallback
    } else {
        &archive.timezone
    };
    let now = Utc::now();
    selection_date(now, timezone).unwrap_or_else(|_| now.date_naive())
}

pub(super) struct Batch<'a> {
    pub day: NaiveDate,
    pub funnel: Option<&'a SelectionFunnel>,
    pub rejected: &'a [RejectedHotItem],
    pub notes: &'a [String],
    pub outcome: Option<(&'a str, usize, i64)>,
    pub stats: Option<&'a ozon_sel_core::models::RunOutcome>,
}

pub(super) struct Selection<'a> {
    pub all: Vec<&'a ExploreCardItem>,
    pub pending: Vec<&'a ExploreCardItem>,
    watch_only: Vec<&'a ExploreCardItem>,
    pub batch: Option<Batch<'a>>,
}

impl<'a> Selection<'a> {
    pub fn new(
        queue: Option<&'a TodayQueueResponse>,
        archive: &'a SelectionArchive,
        filter: DateFilter,
        today: NaiveDate,
    ) -> Self {
        let latest = queue.and_then(|q| q.run_date.as_deref()?.parse().ok());
        let recent = queue.map(|q| q.all_items.as_slice()).unwrap_or_default();
        // Apply the date condition before taking the newest occurrence of each
        // SKU. An older score must still be accessible on its original day.
        let (first, last) = filter.bounds(today);
        let all: Vec<_> = if filter == DateFilter::All {
            recent.iter().chain(archive.newest_older_cards()).collect()
        } else {
            let mut seen = HashSet::new();
            recent
                .iter()
                .filter(|c| filter.contains(c.run_date.or(latest), today))
                .chain(archive.cards_between(first, last))
                .filter(|c| first == last || seen.insert(&c.product_key))
                .collect()
        };
        let pending = all
            .iter()
            .copied()
            .filter(|c| c.current_decision.is_none())
            .collect();
        let batch =
            if let (Some(q), Some(day)) = (queue, latest.filter(|day| filter.contains(Some(*day), today))) {
                Some(Batch {
                    day,
                    funnel: q.funnel.as_ref(),
                    rejected: &q.rejected_hot,
                    notes: &q.notes,
                    outcome: q.outcome.as_ref().map(|_| {
                        (q.status.as_str(), q.all_items.len(), q.requested)
                    }),
                    stats: q.outcome.as_ref(),
                })
            } else {
                archive
                    .batches
                    .range(first..=last)
                    .next_back()
                    .map(|(day, b)| Batch {
                        day: *day,
                        funnel: b.funnel.as_ref(),
                        rejected: &b.rejected_hot,
                        notes: &b.notes,
                        outcome: Some((&b.status, b.count, b.requested)),
                        stats: b.outcome.as_ref(),
                    })
            };
        // Unassociated watch cards remain reviewable without affecting counts.
        let watch_only = if filter == DateFilter::All && all.is_empty() {
            queue
                .iter()
                .flat_map(|q| &q.items)
                .filter(|p| p.is_watchlisted)
                .collect()
        } else {
            Vec::new()
        };
        Self {
            all,
            pending,
            batch,
            watch_only,
        }
    }

    pub fn deck(&self, show_all: bool) -> &[&'a ExploreCardItem] {
        if self.all.is_empty() {
            &self.watch_only
        } else if show_all {
            &self.all
        } else {
            &self.pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn week_includes_today_and_six_previous_dates_across_new_year() {
        let now = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        let week = DateFilter::Week;
        assert!(week.contains(Some(now), now));
        assert!(week.contains(Some(now - Days::new(6)), now));
        assert!(!week.contains(Some(now - Days::new(7)), now));
        assert!(!week.contains(now.succ_opt(), now));
        assert!(!week.contains(None, now));
        assert_eq!(week.label(now), "2026-12-28 至 2027-01-03");
        assert!(DateFilter::Yesterday.contains(now.pred_opt(), now));
        let march = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
        assert_eq!(DateFilter::Yesterday.label(march), "2024-02-29");
        assert!(DateFilter::All.contains(None, now));
    }
}
