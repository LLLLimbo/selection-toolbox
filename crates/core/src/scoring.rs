//! Whole percentages, in the same order and with the same keys as DimensionScores.
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoringMode {
    #[default]
    Default,
    Custom,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoringConfig {
    pub mode: ScoringMode,
    /// Retain the last custom mix when the user switches back to default mode.
    pub weights: ScoreWeights,
}

impl ScoringConfig {
    /// Both MCP reads expose the active base mix, never a dormant custom mix.
    pub fn for_selection(self) -> Self {
        match self.mode {
            ScoringMode::Default => Self::default(),
            ScoringMode::Custom => self,
        }
    }

    /// Apply the daily selection strategy once, to the feedback snapshot for this run.
    pub(crate) fn effective_weights(
        self,
        reasons: &[crate::models::PassReasonStat],
    ) -> ScoreWeights {
        if self.mode == ScoringMode::Custom {
            return self.weights;
        }
        let mut weights = ScoreWeights::default();
        let total = reasons.iter().map(|reason| reason.n).sum::<i64>();
        let competition = reasons
            .iter()
            .find(|reason| reason.code == "competition")
            .map_or(0, |reason| reason.n);
        if competition >= 10 && competition * 10 >= total * 3 {
            weights.comp += 5;
            weights.window -= 5;
        }
        weights
    }
}

/// A damaged scoring field must not reset unrelated account settings.
pub(crate) fn read_setting<'de, D: Deserializer<'de>>(d: D) -> Result<ScoringConfig, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<ScoringConfig>(raw)
        .ok()
        .filter(|config| config.weights.is_valid())
        .unwrap_or_default())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreWeights {
    pub demand: u8,
    pub trend: u8,
    pub comp: u8,
    pub proof: u8,
    pub after: u8,
    pub window: u8,
    pub ship: u8,
}

impl Default for ScoreWeights {
    fn default() -> Self {
        Self::from_values([15, 15, 20, 20, 15, 10, 5])
    }
}

impl ScoreWeights {
    fn from_values([demand, trend, comp, proof, after, window, ship]: [u8; 7]) -> Self {
        Self {
            demand,
            trend,
            comp,
            proof,
            after,
            window,
            ship,
        }
    }

    pub fn values(self) -> [u8; 7] {
        [
            self.demand,
            self.trend,
            self.comp,
            self.proof,
            self.after,
            self.window,
            self.ship,
        ]
    }

    pub fn is_valid(self) -> bool {
        self.values().into_iter().map(u16::from).sum::<u16>() == 100
    }

    /// Reuse the same starting mix throughout a drag or a single text edit.
    /// Largest remainders get the spare points, in display order on ties.
    pub fn adjusted(self, index: usize, percent: u8) -> Option<Self> {
        let mut basis = self.values();
        if index >= basis.len() || percent > 100 || !self.is_valid() {
            return None;
        }
        if basis[index] == 100 {
            basis = Self::default().values();
        }
        let denominator = u16::from(100 - basis[index]);
        let available = u16::from(100 - percent);
        let mut result = [0; 7];
        result[index] = percent;
        let mut spare = available;
        let mut others = Vec::with_capacity(6);
        for (i, value) in basis.into_iter().enumerate() {
            if i != index {
                let numerator = available * u16::from(value);
                result[i] = (numerator / denominator) as u8;
                spare -= numerator / denominator;
                others.push((i, numerator % denominator));
            }
        }
        others.sort_by_key(|&(_, remainder)| std::cmp::Reverse(remainder));
        for (i, _) in others.into_iter().take(usize::from(spare)) {
            result[i] += 1;
        }
        Some(Self::from_values(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AppSettings;
    use serde_json::json;

    #[test]
    fn only_default_mode_calibrates_at_ten_competition_passes_and_thirty_percent() {
        use crate::models::PassReasonStat;
        let config = ScoringConfig::default();
        for (competition, other, calibrated) in [
            (9, 1, false),
            (10, 24, false),
            (12, 28, true),
            (12, 8, true),
        ] {
            let reasons = [
                PassReasonStat {
                    code: "competition".into(),
                    n: competition,
                },
                PassReasonStat {
                    code: "other".into(),
                    n: other,
                },
            ];
            let expected = if calibrated {
                [15, 15, 25, 20, 15, 5, 5]
            } else {
                config.weights.values()
            };
            assert_eq!(config.effective_weights(&reasons).values(), expected);
            let custom = ScoringConfig {
                mode: ScoringMode::Custom,
                ..config
            };
            assert_eq!(custom.effective_weights(&reasons), config.weights);
        }
    }

    #[test]
    fn adjusts_one_dimension_and_distributes_whole_points() {
        let weights = ScoreWeights::default();
        let adjusted = weights.adjusted(2, 30).unwrap();
        assert_eq!(adjusted.values(), [13, 13, 30, 18, 13, 9, 4]);
        assert_eq!(
            weights.adjusted(2, 100).unwrap().adjusted(2, 30),
            Some(adjusted)
        );
        assert_eq!(weights.adjusted(7, 10), None);
        assert_eq!(weights.adjusted(0, 101), None);
        let tied = ScoreWeights::from_values([10, 10, 40, 10, 10, 10, 10]);
        assert_eq!(
            tied.adjusted(2, 98).unwrap().values(),
            [1, 1, 98, 0, 0, 0, 0]
        );
        for i in 0..7 {
            for n in 0..=100 {
                for mix in [weights, adjusted, weights.adjusted(i, 100).unwrap()] {
                    let next = mix.adjusted(i, n).unwrap();
                    assert_eq!(next.values()[i], n);
                    assert!(next.is_valid());
                    assert_eq!(next.adjusted(i, n), Some(next));
                }
            }
        }
    }

    #[test]
    fn malformed_scoring_does_not_reset_preferences() {
        let mut raw = serde_json::to_value(AppSettings::default()).unwrap();
        raw["rec_count"] = json!(42);
        raw["custom_preferences"] = json!("轻小件");
        for bad in [json!(-1), json!(101), json!(20.5), json!(null)] {
            raw["scoring"]["weights"]["demand"] = bad;
            let settings: AppSettings = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(settings.scoring, ScoringConfig::default());
            assert_eq!(settings.rec_count, 42);
            assert_eq!(settings.custom_preferences, "轻小件");
        }
    }
}
