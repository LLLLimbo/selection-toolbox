use super::eligibility::{valid_key, Policy, Previous, ProductState, Reason};
use super::quota::{Quota, Scope};
use super::*;
use sqlx::SqliteConnection;
use std::collections::VecDeque;

// Sessions are local to this desktop workspace. A restart or account change
// requires a fresh context, never a persisted copy of an assistant session.
pub(super) type Attempts = Arc<RwLock<VecDeque<Arc<Attempt>>>>;

pub(super) struct Attempt {
    pub id: String,
    caller: String,
    pub policy: Policy,
    pub scope: Scope,
    pub weights: Option<crate::scoring::ScoreWeights>,
    pub economics: EconomicsConfig,
    pub calibration: CalibrationData,
}

fn principal(caller: &str) -> &str {
    Assistant::from_caller(caller).map_or(caller, |a| a.stdio_caller())
}

pub(super) fn parse_date(raw: &str) -> CoreResult<NaiveDate> {
    raw.parse::<NaiveDate>()
        .ok()
        .filter(|d| d.to_string() == raw)
        .ok_or_else(|| CoreError::Validation("选品日期须为有效的 YYYY-MM-DD".into()))
}

impl Attempt {
    pub async fn legacy(svc: &AppService, req: &SaveRecommendationsRequest) -> CoreResult<Self> {
        let settings = svc.get_settings().await?;
        let mut scope = Scope::new(&settings);
        if scope.rules.is_empty() {
            scope = Scope::global(if req.requested > 0 {
                req.requested.min(settings.rec_count)
            } else {
                settings.rec_count
            });
        } else if req.requested != scope.requested {
            // Old clients can retry an earlier global run after the user has enabled a whitelist.
            let original: Option<String> = sqlx::query_scalar(
                "SELECT scope_json FROM rec_runs
                 WHERE run_date=? AND requested=? AND latest_attempt_id IS NULL",
            )
            .bind(&req.run_date)
            .bind(req.requested)
            .fetch_optional(svc.db.pool())
            .await?
            .flatten();
            if let Some(global) = original
                .and_then(|s| serde_json::from_str::<Scope>(&s).ok())
                .filter(|s| s.rules.is_empty())
            {
                scope = global;
            }
        }
        Ok(Self {
            id: String::new(),
            caller: String::new(),
            scope,
            weights: None,
            policy: Policy {
                date: parse_date(&req.run_date)?,
                cooldown_days: settings.recommendation_cooldown_days,
                growth_pct: settings.recommendation_growth_pct,
            },
            economics: settings.economics,
            calibration: svc.get_calibration().await?,
        })
    }
}

impl AppService {
    pub(super) fn attempt(&self, id: &str, caller: &str) -> CoreResult<Arc<Attempt>> {
        self.session.check()?;
        self.selection_attempts
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|a| a.id == id && a.caller == principal(caller))
            .cloned()
            .ok_or_else(|| CoreError::Conflict("本轮选品上下文已失效，请重新读取每日配置".into()))
    }

    pub async fn daily_context(
        &self,
        caller: &str,
        attempt_id: Option<&str>,
        candidates: &[SelectionCandidate],
    ) -> CoreResult<DailyContext> {
        self.session.check()?;
        let (attempt, context) = match attempt_id {
            None if candidates.is_empty() => {
                let id = Uuid::now_v7().to_string();
                let settings = self.get_settings().await?;
                let scope = Scope::new(&settings);
                let mut ctx = self.build_context("daily", caller, settings, true).await?;
                ctx.settings.category_scope_enabled = !scope.rules.is_empty();
                ctx.settings.target_categories = scope.rules.clone();
                let policy = Policy {
                    date: parse_date(&ctx.run_date)?,
                    cooldown_days: ctx.settings.recommendation_cooldown_days,
                    growth_pct: ctx.settings.recommendation_growth_pct,
                };
                let attempt = Arc::new(Attempt {
                    id,
                    caller: principal(caller).into(),
                    policy,
                    scope,
                    weights: Some(ctx.effective_scoring_weights),
                    economics: ctx.economics.clone(),
                    calibration: ctx.calibration.clone(),
                });
                (attempt, Some(ctx))
            }
            Some(id) => (self.attempt(id, caller)?, None),
            None => return Err(CoreError::Validation("批量预检须提供 attempt_id".into())),
        };
        let mut tx = self.db.pool().begin().await?;
        let mut check = LiveCheck::load(&mut tx, &attempt, candidates).await?;
        let item_results = candidates
            .iter()
            .enumerate()
            .map(|(i, c)| check.evaluate(i, c))
            .collect();
        let daily_plan = check.quota.plan().clone();
        tx.commit().await?;
        self.session.check()?;
        if context.is_some() {
            let mut attempts = self
                .selection_attempts
                .write()
                .unwrap_or_else(|e| e.into_inner());
            attempts.push_front(attempt.clone());
            attempts.truncate(32);
        }
        Ok(DailyContext {
            dedup_version: 1,
            attempt_id: attempt.id.clone(),
            context,
            daily_plan,
            item_results,
        })
    }
}

pub(super) struct LiveCheck<'a> {
    attempt: &'a Attempt,
    pub quota: Quota<'a>,
    states: HashMap<String, ProductState>,
    keywords: Vec<String>,
    seen: HashSet<String>,
    selected: HashMap<String, (Option<String>, Option<String>)>,
}

fn normalized_keyword(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl<'a> LiveCheck<'a> {
    pub async fn load(
        conn: &mut SqliteConnection,
        attempt: &'a Attempt,
        candidates: &[SelectionCandidate],
    ) -> CoreResult<Self> {
        let date = attempt.policy.date.to_string();
        let mut quota = Quota::empty(&attempt.scope, &date);
        let mut selected = HashMap::new();
        let daily_rows = sqlx::query(
            "SELECT product_key,category_id,category_at_selection,target_rule_id
             FROM recommendations WHERE run_date=?",
        )
        .bind(&date)
        .fetch_all(&mut *conn)
        .await?;
        for row in daily_rows {
            let key: String = row.get("product_key");
            let id: Option<String> = row.get::<Option<String>, _>("category_id").or_else(|| {
                row.get::<Option<&str>, _>("category_at_selection")
                    .and_then(|path| attempt.scope.historical_id(path))
            });
            let rule: Option<String> = row.get("target_rule_id");
            quota.record(&key, id.as_deref().or(rule.as_deref()));
            selected.insert(key, (id, rule));
        }
        let mut states = HashMap::new();
        let mut keywords = Vec::new();
        if !candidates.is_empty() {
            let keys: HashSet<&str> = candidates.iter().map(|c| c.product_key.as_str()).collect();
            let rows = sqlx::query(
                "WITH keys AS (SELECT value AS k FROM json_each(?))
                 SELECT k, r.run_date,r.sales_30d_at_selection,r.baseline_source,
                   (SELECT action FROM decisions WHERE product_key=k AND undone=0
                      ORDER BY decided_at DESC,rowid DESC LIMIT 1) AS decision,
                   EXISTS(SELECT 1 FROM developed_products WHERE product_key=k) AS developed,
                   EXISTS(SELECT 1 FROM dxm_ozon_listings WHERE sku=substr(k,6)) AS already_selling,
                   (SELECT core_keyword_json FROM recommendations
                      WHERE product_key=k AND run_date<=? AND core_keyword_json IS NOT NULL
                      ORDER BY run_date DESC LIMIT 1) AS known_keyword,
                   EXISTS(SELECT 1 FROM research_tasks WHERE product_key=k AND status IN ('queued','running')) AS open_task
                 FROM keys LEFT JOIN recommendations r
                   ON r.product_key=k AND r.run_date=(
                       SELECT MAX(run_date) FROM recommendations WHERE product_key=k AND run_date<?)",
            )
            .bind(serde_json::to_string(&keys)?)
            .bind(&date)
            .bind(&date)
            .fetch_all(&mut *conn)
            .await?;
            for r in rows {
                let previous = match r.get::<Option<&str>, _>("run_date") {
                    Some(d) => Some(Previous {
                        date: parse_date(d)?,
                        sales: r.get("sales_30d_at_selection"),
                        historical_snapshot: r.get::<&str, _>("baseline_source") == "snapshot",
                    }),
                    None => None,
                };
                states.insert(
                    r.get("k"),
                    ProductState {
                        decision: r.get("decision"),
                        developed: r.get("developed"),
                        already_selling: r.get("already_selling"),
                        known_keyword_ru: r
                            .get::<Option<&str>, _>("known_keyword")
                            .and_then(|s| serde_json::from_str::<CoreKeyword>(s).ok())
                            .map(|k| k.ru),
                        open_task: r.get("open_task"),
                        previous,
                    },
                );
            }
            let rows: Vec<String> =
                sqlx::query_scalar("SELECT keyword_ru FROM exclude_keywords WHERE until_date >= ?")
                    .bind(date)
                    .fetch_all(&mut *conn)
                    .await?;
            keywords = rows
                .iter()
                .map(|kw| normalized_keyword(kw))
                .filter(|s| !s.is_empty())
                .collect();
        }
        Ok(Self {
            attempt,
            quota,
            states,
            keywords,
            seen: HashSet::new(),
            selected,
        })
    }

    /// Preview never records candidates as selected. The writer calls record
    /// only for items that pass this same check inside its write transaction.
    pub fn evaluate(&mut self, index: usize, c: &SelectionCandidate) -> CandidateCheck {
        let state = &self.states[&c.product_key];
        let scope = &self.attempt.scope;
        let mut category_id = scope.resolve(c.category_id.as_deref(), c.category.as_deref());
        let legacy = self.attempt.id.is_empty();
        // A legacy single-rule request without a recognized product path
        // supplies evidence for the charged rule only, not an actual category.
        let legacy_rule = (legacy && c.category_id.is_none() && scope.rules.len() == 1)
            .then(|| scope.rules[0].id.as_str());
        let mut target_rule_id = None;
        let mut reason = if !valid_key(&c.product_key, &c.sku) {
            Reason::InvalidSku
        } else if !self.seen.insert(c.product_key.clone()) {
            Reason::DuplicateInBatch
        } else {
            // Older clients can omit the keyword. Keep enforcing any active
            // keyword exclusion on the most recent known value for that SKU.
            let keyword = c
                .core_keyword_ru
                .as_deref()
                .filter(|word| !word.trim().is_empty())
                .or(state.known_keyword_ru.as_deref());
            let excluded = keyword.is_some_and(|raw| {
                let kw = normalized_keyword(raw);
                self.keywords.iter().any(|blocked| kw.contains(blocked))
            });
            self.attempt.policy.check(
                state,
                self.quota.plan().selected_keys.contains(&c.product_key),
                c.sales_30d,
                excluded,
            )
        };
        if reason.admits_new() {
            match self
                .quota
                .admit(category_id.as_deref().or(legacy_rule), !legacy)
            {
                Ok(rule) => target_rule_id = rule,
                Err(why) => reason = why,
            }
        }
        if reason == Reason::AlreadySelected {
            if let Some((actual, charged)) = self.selected.get(&c.product_key) {
                category_id = actual.clone();
                target_rule_id = charged.clone();
            }
        }
        CandidateCheck {
            index,
            product_key: c.product_key.clone(),
            eligible: reason.admits_new(),
            reason,
            category_id,
            target_rule_id,
            previous_run_date: state.previous.map(|p| p.date.to_string()),
            previous_sales_30d: state.previous.and_then(|p| p.sales),
            previous_from_snapshot: state.previous.is_some_and(|p| p.historical_snapshot),
        }
    }
}
