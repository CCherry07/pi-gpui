//! `pi-plugin-budget` configuration store (`<agent_dir>/budget.json`),
//! calendar/IANA cycle engine, strictly read-only `budget.db` aggregator, and
//! `/budget sync` invoice calibration runner.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, LocalResult, Months, NaiveDate, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};

use crate::pi::Installation;
use crate::pi_config::lock::{overwrite_json_object_file, patch_json_file, read_json_value};

pub const DEFAULT_WARN_AT: f64 = 0.8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnpricedPolicy {
    #[default]
    Warn,
    Ignore,
    Block,
}

impl UnpricedPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Ignore => "ignore",
            Self::Block => "block",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "warn" => Ok(Self::Warn),
            "ignore" => Ok(Self::Ignore),
            "block" => Ok(Self::Block),
            other => Err(format!(
                "invalid unpricedModels '{other}': expected 'warn', 'ignore', or 'block'"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurationUnit {
    Hours,
    Days,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowDuration {
    pub amount: u64,
    pub unit: DurationUnit,
}

impl WindowDuration {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.len() < 2 {
            return Err(format!(
                "invalid window duration '{raw}': expected '<N>h' or '<N>d'"
            ));
        }
        let (digits, unit_str) = trimmed.split_at(trimmed.len() - 1);
        let unit = match unit_str {
            "h" | "H" => DurationUnit::Hours,
            "d" | "D" => DurationUnit::Days,
            _ => {
                return Err(format!(
                    "invalid window duration '{raw}': unit must be 'h' or 'd'"
                ));
            }
        };
        let amount: u64 = digits.parse().map_err(|_| {
            format!("invalid window duration '{raw}': amount must be a positive integer")
        })?;
        if amount == 0 {
            return Err(format!(
                "invalid window duration '{raw}': amount must be greater than zero"
            ));
        }
        let unit_ms: i64 = match unit {
            DurationUnit::Hours => 3_600_000,
            DurationUnit::Days => 86_400_000,
        };
        let amount_i64 =
            i64::try_from(amount).map_err(|_| format!("window duration '{raw}' is too large"))?;
        if amount_i64.checked_mul(unit_ms).is_none() {
            return Err(format!("window duration '{raw}' overflows milliseconds"));
        }
        Ok(Self { amount, unit })
    }

    pub fn ms(self) -> i64 {
        let unit_ms: i64 = match self.unit {
            DurationUnit::Hours => 3_600_000,
            DurationUnit::Days => 86_400_000,
        };
        (self.amount as i64) * unit_ms
    }
}

impl fmt::Display for WindowDuration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let suffix = match self.unit {
            DurationUnit::Hours => "h",
            DurationUnit::Days => "d",
        };
        write!(f, "{}{suffix}", self.amount)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowRule {
    pub length: WindowDuration,
    pub limit_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetRule {
    pub start: String,
    pub end: String,
    pub auto_renew: bool,
    pub limit_usd: f64,
    pub window: Option<WindowRule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetConfig {
    pub enabled: bool,
    pub track_usage: bool,
    pub warn_at: f64,
    pub timezone: Option<String>,
    pub unpriced_models: UnpricedPolicy,
    pub global: Option<BudgetRule>,
    pub providers: BTreeMap<String, BudgetRule>,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            track_usage: false,
            warn_at: DEFAULT_WARN_AT,
            timezone: None,
            unpriced_models: UnpricedPolicy::Warn,
            global: None,
            providers: BTreeMap::new(),
        }
    }
}

impl BudgetConfig {
    pub fn has_rules(&self) -> bool {
        self.global.is_some() || !self.providers.is_empty()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.warn_at.is_finite() || self.warn_at <= 0.0 || self.warn_at > 1.0 {
            return Err(format!(
                "warnAt must be a finite number in (0.0, 1.0], got {}",
                self.warn_at
            ));
        }
        let tz = resolve_timezone(self.timezone.as_deref())?;
        if let Some(rule) = &self.global {
            validate_rule("global", rule, tz)?;
        }
        for (provider_id, rule) in &self.providers {
            if provider_id.trim().is_empty() {
                return Err("providers keys must not be empty".to_string());
            }
            validate_rule(&format!("providers.{provider_id}"), rule, tz)?;
        }
        Ok(())
    }

    pub fn from_json_value(value: &Value) -> Result<Self, String> {
        let obj = value
            .as_object()
            .ok_or_else(|| "budget.json must contain a top-level JSON object".to_string())?;

        let enabled = match obj.get("enabled") {
            None | Some(Value::Null) => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => return Err("enabled must be a boolean".to_string()),
        };
        let track_usage = match obj.get("trackUsage") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("trackUsage must be a boolean".to_string()),
        };
        let warn_at = match obj.get("warnAt") {
            None | Some(Value::Null) => DEFAULT_WARN_AT,
            Some(v) => v
                .as_f64()
                .ok_or_else(|| "warnAt must be a number".to_string())?,
        };
        let timezone = match obj.get("timezone") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => return Err("timezone must be a string".to_string()),
        };
        let unpriced_models = match obj.get("unpricedModels") {
            None | Some(Value::Null) => UnpricedPolicy::Warn,
            Some(Value::String(s)) => UnpricedPolicy::parse(s)?,
            Some(_) => return Err("unpricedModels must be a string".to_string()),
        };
        let global = match obj.get("global") {
            None | Some(Value::Null) => None,
            Some(v) => Some(parse_rule("global", v)?),
        };
        let mut providers = BTreeMap::new();
        match obj.get("providers") {
            None | Some(Value::Null) => {}
            Some(Value::Object(map)) => {
                for (id, val) in map {
                    providers.insert(id.clone(), parse_rule(&format!("providers.{id}"), val)?);
                }
            }
            Some(_) => return Err("providers must be an object".to_string()),
        }

        let has_rules = global.is_some() || !providers.is_empty();
        let cfg = Self {
            enabled: enabled.unwrap_or(has_rules),
            track_usage,
            warn_at,
            timezone,
            unpriced_models,
            global,
            providers,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_json_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        self.write_into_map(&mut map);
        map
    }

    fn write_into_map(&self, map: &mut Map<String, Value>) {
        map.insert("enabled".into(), Value::Bool(self.enabled));
        if self.track_usage {
            map.insert("trackUsage".into(), Value::Bool(true));
        } else {
            map.remove("trackUsage");
        }
        map.insert("warnAt".into(), json!(self.warn_at));
        if let Some(tz) = &self.timezone {
            map.insert("timezone".into(), Value::String(tz.clone()));
        } else {
            map.remove("timezone");
        }
        map.insert(
            "unpricedModels".into(),
            Value::String(self.unpriced_models.as_str().to_string()),
        );
        if let Some(global) = &self.global {
            map.insert("global".into(), rule_to_json(global));
        } else {
            map.remove("global");
        }
        if !self.providers.is_empty() {
            let mut providers = Map::new();
            for (id, rule) in &self.providers {
                providers.insert(id.clone(), rule_to_json(rule));
            }
            map.insert("providers".into(), Value::Object(providers));
        } else {
            map.remove("providers");
        }
    }
}

fn parse_rule(scope: &str, value: &Value) -> Result<BudgetRule, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| format!("{scope} must be a JSON object"))?;
    let start = obj
        .get("start")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{scope}.start must be a string"))?
        .to_string();
    let end = obj
        .get("end")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{scope}.end must be a string"))?
        .to_string();
    let auto_renew = match obj.get("autoRenew") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{scope}.autoRenew must be a boolean")),
    };
    let limit_usd = obj
        .get("limitUsd")
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{scope}.limitUsd must be a number"))?;
    let window = match obj.get("window") {
        None | Some(Value::Null) => None,
        Some(Value::Object(win)) => {
            let len_raw = win
                .get("length")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{scope}.window.length must be a string"))?;
            let length = WindowDuration::parse(len_raw)?;
            let win_limit = win
                .get("limitUsd")
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("{scope}.window.limitUsd must be a number"))?;
            Some(WindowRule {
                length,
                limit_usd: win_limit,
            })
        }
        Some(_) => return Err(format!("{scope}.window must be an object")),
    };
    Ok(BudgetRule {
        start,
        end,
        auto_renew,
        limit_usd,
        window,
    })
}

fn rule_to_json(rule: &BudgetRule) -> Value {
    let mut map = Map::new();
    map.insert("start".into(), Value::String(rule.start.clone()));
    map.insert("end".into(), Value::String(rule.end.clone()));
    map.insert("autoRenew".into(), Value::Bool(rule.auto_renew));
    map.insert("limitUsd".into(), json!(rule.limit_usd));
    if let Some(window) = &rule.window {
        map.insert(
            "window".into(),
            json!({
                "length": window.length.to_string(),
                "limitUsd": window.limit_usd,
            }),
        );
    }
    Value::Object(map)
}

fn validate_rule(scope: &str, rule: &BudgetRule, tz: BudgetTimezone) -> Result<(), String> {
    if !rule.limit_usd.is_finite() || rule.limit_usd < 0.0 {
        return Err(format!(
            "{scope}.limitUsd must be a finite non-negative number, got {}",
            rule.limit_usd
        ));
    }
    if let Some(window) = &rule.window {
        if !window.limit_usd.is_finite() || window.limit_usd < 0.0 {
            return Err(format!(
                "{scope}.window.limitUsd must be a finite non-negative number, got {}",
                window.limit_usd
            ));
        }
        if window.length.ms() <= 0 {
            return Err(format!("{scope}.window.length must be positive"));
        }
    }
    resolve_rule_cycle_tz(rule, tz, 0).map_err(|err| format!("{scope}: {err}"))?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub enum BudgetConfigState {
    Inactive,
    TrackingOnly(BudgetConfig),
    GateActive(BudgetConfig),
    ConfigError(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetTimezone {
    Local,
    Iana(chrono_tz::Tz),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveCycle {
    pub start_ms: i64,
    pub end_exclusive_ms: i64,
    pub start_label: String,
    pub end_label: String,
    pub window_bounds: Option<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCycle {
    Scheduled {
        starts_at_ms: i64,
        start_label: String,
    },
    Active(ActiveCycle),
    Expired {
        starts_at_ms: i64,
        ended_label: String,
    },
}

pub fn budget_config_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("budget.json")
}

pub fn budget_db_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("budget.db")
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BudgetTimeRange {
    #[default]
    CurrentCycle,
    Days7,
    Days30,
    All,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BreakdownDimension {
    #[default]
    Provider,
    Model,
    Origin,
    Daily,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenBreakdown {
    pub uncached_input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    pub total: u64,
    pub cache_hit_pct: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuleSpendCard {
    pub scope_key: String,
    pub label: String,
    pub provider_id: Option<String>,
    pub cycle_start_label: String,
    pub cycle_end_label: String,
    pub days_remaining: i64,
    pub raw_spend_usd: f64,
    pub calibration_delta_usd: f64,
    pub effective_spend_usd: f64,
    pub limit_usd: f64,
    pub percent: f64,
    pub warn_at: f64,
    pub window_length_label: Option<String>,
    pub window_spend_usd: Option<f64>,
    pub window_limit_usd: Option<f64>,
    pub tokens: TokenBreakdown,
    pub calls: u64,
    pub cycle_status: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionSummary {
    pub calls: u64,
    pub tokens: TokenBreakdown,
    pub estimated_usd: f64,
    pub providers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BreakdownRow {
    pub key: String,
    pub calls: u64,
    pub cost_usd: f64,
    pub tokens: TokenBreakdown,
    pub share_cost: f64,
    pub share_tokens: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationRecord {
    pub timestamp_ms: i64,
    pub scope_key: String,
    pub delta_usd: f64,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetDashboardSnapshot {
    pub config_state: BudgetConfigState,
    pub saved_config: Option<BudgetConfig>,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
    pub db_exists: bool,
    pub db_error: Option<String>,
    pub period_cost_usd: f64,
    pub period_calls: u64,
    pub period_tokens: TokenBreakdown,
    pub rule_cards: Vec<RuleSpendCard>,
    pub subscription: Option<SubscriptionSummary>,
    pub unpriced_calls: u64,
    pub by_provider: Vec<BreakdownRow>,
    pub by_model: Vec<BreakdownRow>,
    pub by_origin: Vec<BreakdownRow>,
    pub daily: Vec<BreakdownRow>,
    pub recent_calibrations: Vec<CalibrationRecord>,
}

impl TokenBreakdown {
    pub fn from_counts(
        uncached_input: u64,
        cache_read: u64,
        cache_write: u64,
        output: u64,
    ) -> Self {
        let total = uncached_input
            .saturating_add(cache_read)
            .saturating_add(cache_write)
            .saturating_add(output);
        let input_denom = uncached_input.saturating_add(cache_read);
        let cache_hit_pct = if input_denom > 0 {
            (cache_read as f64 / input_denom as f64) * 100.0
        } else {
            0.0
        };
        Self {
            uncached_input,
            cache_read,
            cache_write,
            output,
            total,
            cache_hit_pct,
        }
    }

    fn accumulate(&mut self, input: u64, cache_read: u64, cache_write: u64, output: u64) {
        self.uncached_input = self.uncached_input.saturating_add(input);
        self.cache_read = self.cache_read.saturating_add(cache_read);
        self.cache_write = self.cache_write.saturating_add(cache_write);
        self.output = self.output.saturating_add(output);
        *self = Self::from_counts(
            self.uncached_input,
            self.cache_read,
            self.cache_write,
            self.output,
        );
    }
}

pub fn load_dashboard(
    agent_dir: &Path,
    range: BudgetTimeRange,
    now_ms: i64,
) -> BudgetDashboardSnapshot {
    let config_path = budget_config_file(agent_dir);
    let db_path = budget_db_file(agent_dir);
    let raw_config = load_budget_config_raw(agent_dir);
    let (config_state, saved_config) = match raw_config {
        Ok(None) => (BudgetConfigState::Inactive, None),
        Ok(Some(cfg)) => {
            let state = if cfg.enabled && cfg.has_rules() {
                BudgetConfigState::GateActive(cfg.clone())
            } else if cfg.track_usage {
                BudgetConfigState::TrackingOnly(cfg.clone())
            } else {
                BudgetConfigState::Inactive
            };
            (state, Some(cfg))
        }
        Err(err) => (BudgetConfigState::ConfigError(err), None),
    };

    let tz = saved_config
        .as_ref()
        .and_then(|c| resolve_timezone(c.timezone.as_deref()).ok())
        .unwrap_or(BudgetTimezone::Local);

    let mut snap = BudgetDashboardSnapshot {
        config_state,
        saved_config: saved_config.clone(),
        config_path,
        db_path: db_path.clone(),
        db_exists: false,
        db_error: None,
        period_cost_usd: 0.0,
        period_calls: 0,
        period_tokens: TokenBreakdown::default(),
        rule_cards: Vec::new(),
        subscription: None,
        unpriced_calls: 0,
        by_provider: Vec::new(),
        by_model: Vec::new(),
        by_origin: Vec::new(),
        daily: Vec::new(),
        recent_calibrations: Vec::new(),
    };

    let conn_opt = match open_budget_db_readonly(&db_path) {
        Ok(None) => {
            snap.db_exists = false;
            None
        }
        Ok(Some(conn)) => {
            snap.db_exists = true;
            Some(conn)
        }
        Err(err) => {
            snap.db_exists = std::fs::symlink_metadata(&db_path).is_ok();
            snap.db_error = Some(err);
            None
        }
    };

    let mut global_active_bounds: Option<(i64, i64)> = None;
    let mut provider_active_bounds: Option<(i64, i64)> = None;

    if let Some(cfg) = &saved_config {
        if let Some(global) = &cfg.global {
            let (card, bounds) = build_rule_card(
                conn_opt.as_ref(),
                "global",
                "Global",
                None,
                global,
                cfg.warn_at,
                tz,
                now_ms,
                &mut snap.db_error,
            );
            global_active_bounds = bounds;
            snap.rule_cards.push(card);
        }
        for (provider_id, rule) in &cfg.providers {
            let scope_key = format!("provider:{provider_id}");
            let (card, bounds) = build_rule_card(
                conn_opt.as_ref(),
                &scope_key,
                provider_id,
                Some(provider_id.as_str()),
                rule,
                cfg.warn_at,
                tz,
                now_ms,
                &mut snap.db_error,
            );
            if let Some((s, e)) = bounds {
                provider_active_bounds = Some(match provider_active_bounds {
                    Some((ps, pe)) => (ps.min(s), pe.max(e)),
                    None => (s, e),
                });
            }
            snap.rule_cards.push(card);
        }
    }

    let Some(conn) = conn_opt else {
        return snap;
    };

    let (range_start_ms, range_end_excl_ms) = resolve_range_bounds(
        range,
        global_active_bounds.or(provider_active_bounds),
        tz,
        now_ms,
    );

    if let Err(err) = aggregate_breakdowns(&conn, range_start_ms, range_end_excl_ms, tz, &mut snap)
        && snap.db_error.is_none()
    {
        snap.db_error = Some(err);
    }

    match query_recent_calibrations(&conn) {
        Ok(records) => snap.recent_calibrations = records,
        Err(err) if snap.db_error.is_none() => snap.db_error = Some(err),
        Err(_) => {}
    }

    snap
}

fn sqlite_companion_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn open_budget_db_readonly(db_path: &Path) -> Result<Option<Connection>, String> {
    let meta = match std::fs::symlink_metadata(db_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!(
                "failed inspecting budget ledger {}: {err}",
                db_path.display()
            ));
        }
    };
    if meta.file_type().is_symlink() {
        return Err(format!(
            "budget ledger {} must not be a symbolic link",
            db_path.display()
        ));
    }
    if !meta.is_file() {
        return Err(format!(
            "budget ledger {} is not a regular file",
            db_path.display()
        ));
    }
    for suffix in ["-wal", "-shm"] {
        let companion = sqlite_companion_path(db_path, suffix);
        match std::fs::symlink_metadata(&companion) {
            Ok(cmeta) => {
                if cmeta.file_type().is_symlink() {
                    return Err(format!(
                        "budget ledger {} must not be a symbolic link",
                        companion.display()
                    ));
                }
                if !cmeta.is_file() {
                    return Err(format!(
                        "budget ledger {} is not a regular file",
                        companion.display()
                    ));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "failed inspecting budget ledger {}: {err}",
                    companion.display()
                ));
            }
        }
    }

    let conn = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|err| format!("failed to open budget ledger {}: {err}", db_path.display()))?;
    conn.busy_timeout(Duration::from_millis(1000))
        .map_err(|err| format!("failed to configure SQLite busy_timeout: {err}"))?;
    let quick_check: String = conn
        .query_row("PRAGMA quick_check;", [], |row| row.get(0))
        .map_err(|err| format!("SQLite quick_check failed on {}: {err}", db_path.display()))?;
    if !quick_check.eq_ignore_ascii_case("ok") {
        return Err(format!(
            "SQLite quick_check failed on {}: {quick_check}",
            db_path.display()
        ));
    }

    let has_tables: bool = conn
        .query_row(
            "SELECT (
                EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'spend_events')
                AND EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'calibrations')
            );",
            [],
            |row| row.get::<_, i64>(0).map(|v| v != 0),
        )
        .map_err(|err| format!("failed inspecting budget schema in {}: {err}", db_path.display()))?;
    if !has_tables {
        return Err(format!(
            "budget ledger {} is missing expected tables (`spend_events`, `calibrations`)",
            db_path.display()
        ));
    }

    Ok(Some(conn))
}

#[allow(clippy::too_many_arguments)]
fn build_rule_card(
    conn: Option<&Connection>,
    scope_key: &str,
    label: &str,
    provider_id: Option<&str>,
    rule: &BudgetRule,
    warn_at: f64,
    tz: BudgetTimezone,
    now_ms: i64,
    db_error: &mut Option<String>,
) -> (RuleSpendCard, Option<(i64, i64)>) {
    match resolve_rule_cycle_tz(rule, tz, now_ms) {
        Ok(ResolvedCycle::Active(cycle)) => {
            let days_remaining =
                ((cycle.end_exclusive_ms.saturating_sub(now_ms)).max(0) + 86_399_999) / 86_400_000;
            let mut raw_spend_usd = 0.0;
            let mut calibration_delta_usd = 0.0;
            let mut tokens = TokenBreakdown::default();
            let mut calls = 0_u64;
            let mut window_spend_usd = rule.window.as_ref().map(|_| 0.0);

            if let Some(conn) = conn {
                match query_scope_totals(conn, provider_id, cycle.start_ms, cycle.end_exclusive_ms)
                {
                    Ok((cost, c, tok)) => {
                        raw_spend_usd = cost;
                        calls = c;
                        tokens = tok;
                    }
                    Err(err) if db_error.is_none() => *db_error = Some(err),
                    Err(_) => {}
                }
                match query_calibration_sum(conn, scope_key, cycle.start_ms) {
                    Ok(delta) => calibration_delta_usd = delta,
                    Err(err) if db_error.is_none() => *db_error = Some(err),
                    Err(_) => {}
                }
                if let Some((ws, we)) = cycle.window_bounds {
                    let we_excl = we.saturating_add(1).min(cycle.end_exclusive_ms);
                    match query_scope_spend_only(conn, provider_id, ws, we_excl) {
                        Ok(w_spend) => window_spend_usd = Some(w_spend),
                        Err(err) if db_error.is_none() => *db_error = Some(err),
                        Err(_) => {}
                    }
                }
            }

            let effective_spend_usd = (raw_spend_usd + calibration_delta_usd).max(0.0);
            let percent = if rule.limit_usd > 0.0 {
                effective_spend_usd / rule.limit_usd
            } else if effective_spend_usd > 0.0 {
                1.0
            } else {
                0.0
            };

            let bounds = (cycle.start_ms, cycle.end_exclusive_ms);
            (
                RuleSpendCard {
                    scope_key: scope_key.to_string(),
                    label: label.to_string(),
                    provider_id: provider_id.map(str::to_string),
                    cycle_start_label: cycle.start_label,
                    cycle_end_label: cycle.end_label,
                    days_remaining,
                    raw_spend_usd,
                    calibration_delta_usd,
                    effective_spend_usd,
                    limit_usd: rule.limit_usd,
                    percent,
                    warn_at,
                    window_length_label: rule.window.as_ref().map(|w| w.length.to_string()),
                    window_spend_usd,
                    window_limit_usd: rule.window.as_ref().map(|w| w.limit_usd),
                    tokens,
                    calls,
                    cycle_status: "active".to_string(),
                },
                Some(bounds),
            )
        }
        Ok(ResolvedCycle::Scheduled { start_label, .. }) => (
            RuleSpendCard {
                scope_key: scope_key.to_string(),
                label: label.to_string(),
                provider_id: provider_id.map(str::to_string),
                cycle_start_label: start_label,
                cycle_end_label: rule.end.clone(),
                days_remaining: 0,
                raw_spend_usd: 0.0,
                calibration_delta_usd: 0.0,
                effective_spend_usd: 0.0,
                limit_usd: rule.limit_usd,
                percent: 0.0,
                warn_at,
                window_length_label: rule.window.as_ref().map(|w| w.length.to_string()),
                window_spend_usd: rule.window.as_ref().map(|_| 0.0),
                window_limit_usd: rule.window.as_ref().map(|w| w.limit_usd),
                tokens: TokenBreakdown::default(),
                calls: 0,
                cycle_status: "scheduled".to_string(),
            },
            None,
        ),
        Ok(ResolvedCycle::Expired { ended_label, .. }) => (
            RuleSpendCard {
                scope_key: scope_key.to_string(),
                label: label.to_string(),
                provider_id: provider_id.map(str::to_string),
                cycle_start_label: rule.start.clone(),
                cycle_end_label: ended_label,
                days_remaining: 0,
                raw_spend_usd: 0.0,
                calibration_delta_usd: 0.0,
                effective_spend_usd: 0.0,
                limit_usd: rule.limit_usd,
                percent: 0.0,
                warn_at,
                window_length_label: rule.window.as_ref().map(|w| w.length.to_string()),
                window_spend_usd: rule.window.as_ref().map(|_| 0.0),
                window_limit_usd: rule.window.as_ref().map(|w| w.limit_usd),
                tokens: TokenBreakdown::default(),
                calls: 0,
                cycle_status: "expired".to_string(),
            },
            None,
        ),
        Err(_) => (
            RuleSpendCard {
                scope_key: scope_key.to_string(),
                label: label.to_string(),
                provider_id: provider_id.map(str::to_string),
                cycle_start_label: rule.start.clone(),
                cycle_end_label: rule.end.clone(),
                days_remaining: 0,
                raw_spend_usd: 0.0,
                calibration_delta_usd: 0.0,
                effective_spend_usd: 0.0,
                limit_usd: rule.limit_usd,
                percent: 0.0,
                warn_at,
                window_length_label: rule.window.as_ref().map(|w| w.length.to_string()),
                window_spend_usd: None,
                window_limit_usd: rule.window.as_ref().map(|w| w.limit_usd),
                tokens: TokenBreakdown::default(),
                calls: 0,
                cycle_status: "error".to_string(),
            },
            None,
        ),
    }
}

fn non_negative_u64(v: i64) -> u64 {
    u64::try_from(v.max(0)).unwrap_or(0)
}

fn query_scope_totals(
    conn: &Connection,
    provider_id: Option<&str>,
    start_ms: i64,
    end_exclusive_ms: i64,
) -> Result<(f64, u64, TokenBreakdown), String> {
    let row = match provider_id {
        Some(provider) => conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0), COUNT(*),
                    COALESCE(SUM(input_tokens), 0), COALESCE(SUM(cache_read_tokens), 0),
                    COALESCE(SUM(cache_write_tokens), 0), COALESCE(SUM(output_tokens), 0)
             FROM spend_events
             WHERE provider_id = ?1 AND timestamp_ms >= ?2 AND timestamp_ms < ?3",
            rusqlite::params![provider, start_ms, end_exclusive_ms],
            |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    non_negative_u64(r.get::<_, i64>(1)?),
                    TokenBreakdown::from_counts(
                        non_negative_u64(r.get::<_, i64>(2)?),
                        non_negative_u64(r.get::<_, i64>(3)?),
                        non_negative_u64(r.get::<_, i64>(4)?),
                        non_negative_u64(r.get::<_, i64>(5)?),
                    ),
                ))
            },
        ),
        None => conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0), COUNT(*),
                    COALESCE(SUM(input_tokens), 0), COALESCE(SUM(cache_read_tokens), 0),
                    COALESCE(SUM(cache_write_tokens), 0), COALESCE(SUM(output_tokens), 0)
             FROM spend_events
             WHERE is_subscription = 0 AND timestamp_ms >= ?1 AND timestamp_ms < ?2",
            rusqlite::params![start_ms, end_exclusive_ms],
            |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    non_negative_u64(r.get::<_, i64>(1)?),
                    TokenBreakdown::from_counts(
                        non_negative_u64(r.get::<_, i64>(2)?),
                        non_negative_u64(r.get::<_, i64>(3)?),
                        non_negative_u64(r.get::<_, i64>(4)?),
                        non_negative_u64(r.get::<_, i64>(5)?),
                    ),
                ))
            },
        ),
    };
    row.map_err(|err| format!("failed querying spend totals: {err}"))
}

fn query_scope_spend_only(
    conn: &Connection,
    provider_id: Option<&str>,
    start_ms: i64,
    end_exclusive_ms: i64,
) -> Result<f64, String> {
    let row = match provider_id {
        Some(provider) => conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0) FROM spend_events
             WHERE provider_id = ?1 AND timestamp_ms >= ?2 AND timestamp_ms < ?3",
            rusqlite::params![provider, start_ms, end_exclusive_ms],
            |r| r.get::<_, f64>(0),
        ),
        None => conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0) FROM spend_events
             WHERE is_subscription = 0 AND timestamp_ms >= ?1 AND timestamp_ms < ?2",
            rusqlite::params![start_ms, end_exclusive_ms],
            |r| r.get::<_, f64>(0),
        ),
    };
    row.map_err(|err| format!("failed querying window spend: {err}"))
}

fn query_calibration_sum(
    conn: &Connection,
    scope_key: &str,
    cycle_start_ms: i64,
) -> Result<f64, String> {
    conn.query_row(
        "SELECT COALESCE(SUM(delta_usd), 0.0) FROM calibrations
         WHERE scope_key = ?1 AND cycle_start_ms = ?2",
        rusqlite::params![scope_key, cycle_start_ms],
        |r| r.get::<_, f64>(0),
    )
    .map_err(|err| format!("failed querying calibrations: {err}"))
}

fn query_recent_calibrations(conn: &Connection) -> Result<Vec<CalibrationRecord>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT timestamp_ms, scope_key, delta_usd, note
             FROM calibrations
             ORDER BY timestamp_ms DESC, id DESC
             LIMIT 5",
        )
        .map_err(|err| format!("failed preparing calibrations query: {err}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(CalibrationRecord {
                timestamp_ms: r.get(0)?,
                scope_key: r.get(1)?,
                delta_usd: r.get(2)?,
                note: r.get(3)?,
            })
        })
        .map_err(|err| format!("failed querying recent calibrations: {err}"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| format!("failed reading calibration row: {err}"))?);
    }
    Ok(out)
}

fn resolve_range_bounds(
    range: BudgetTimeRange,
    active_cycle_bounds: Option<(i64, i64)>,
    tz: BudgetTimezone,
    now_ms: i64,
) -> (i64, i64) {
    match range {
        BudgetTimeRange::CurrentCycle => {
            if let Some(bounds) = active_cycle_bounds {
                return bounds;
            }
            if let Ok(today) = local_date_at(now_ms, tz)
                && let Some(month_start) = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
                && let Some(next_month) = month_start.checked_add_months(Months::new(1))
                && let (Ok(s), Ok(e)) = (
                    local_midnight_ms(month_start, tz),
                    local_midnight_ms(next_month, tz),
                )
            {
                return (s, e);
            }
            (now_ms.saturating_sub(30 * 86_400_000), now_ms.saturating_add(1))
        }
        BudgetTimeRange::Days7 => (
            now_ms.saturating_sub(7 * 86_400_000),
            now_ms.saturating_add(1),
        ),
        BudgetTimeRange::Days30 => (
            now_ms.saturating_sub(30 * 86_400_000),
            now_ms.saturating_add(1),
        ),
        BudgetTimeRange::All => (i64::MIN, i64::MAX),
    }
}

#[derive(Default)]
struct BucketAcc {
    calls: u64,
    cost_usd: f64,
    tokens: TokenBreakdown,
}

impl BucketAcc {
    fn add(&mut self, cost: f64, input: u64, cache_read: u64, cache_write: u64, output: u64) {
        self.calls = self.calls.saturating_add(1);
        self.cost_usd += cost;
        self.tokens.accumulate(input, cache_read, cache_write, output);
    }
}

fn finalize_buckets(
    map: BTreeMap<String, BucketAcc>,
    total_cost: f64,
    total_tokens: u64,
    sort_chronological: bool,
) -> Vec<BreakdownRow> {
    let mut rows: Vec<BreakdownRow> = map
        .into_iter()
        .map(|(key, acc)| {
            let share_cost = if total_cost > 0.0 {
                (acc.cost_usd / total_cost).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let share_tokens = if total_tokens > 0 {
                (acc.tokens.total as f64 / total_tokens as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            BreakdownRow {
                key,
                calls: acc.calls,
                cost_usd: acc.cost_usd,
                tokens: acc.tokens,
                share_cost,
                share_tokens,
            }
        })
        .collect();
    if !sort_chronological {
        rows.sort_by(|a, b| {
            b.cost_usd
                .total_cmp(&a.cost_usd)
                .then_with(|| b.tokens.total.cmp(&a.tokens.total))
                .then_with(|| a.key.cmp(&b.key))
        });
    }
    rows
}

fn aggregate_breakdowns(
    conn: &Connection,
    start_ms: i64,
    end_exclusive_ms: i64,
    tz: BudgetTimezone,
    snap: &mut BudgetDashboardSnapshot,
) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "SELECT timestamp_ms, provider_id, model_id, is_subscription, origin,
                    input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                    cost_usd, cost_from_provider
             FROM spend_events
             WHERE timestamp_ms >= ?1 AND timestamp_ms < ?2",
        )
        .map_err(|err| format!("failed preparing spend breakdown query: {err}"))?;

    let mut rows = stmt
        .query(rusqlite::params![start_ms, end_exclusive_ms])
        .map_err(|err| format!("failed querying spend breakdown: {err}"))?;

    let mut by_provider: BTreeMap<String, BucketAcc> = BTreeMap::new();
    let mut by_model: BTreeMap<String, BucketAcc> = BTreeMap::new();
    let mut by_origin: BTreeMap<String, BucketAcc> = BTreeMap::new();
    let mut daily: BTreeMap<String, BucketAcc> = BTreeMap::new();

    let mut sub_calls = 0_u64;
    let mut sub_tokens = TokenBreakdown::default();
    let mut sub_est_usd = 0.0_f64;
    let mut sub_providers: BTreeSet<String> = BTreeSet::new();

    while let Some(row) = rows
        .next()
        .map_err(|err| format!("failed reading spend row: {err}"))?
    {
        let ts_ms: i64 = row.get(0).map_err(|e| e.to_string())?;
        let provider_id: String = row.get(1).map_err(|e| e.to_string())?;
        let model_id: String = row.get(2).map_err(|e| e.to_string())?;
        let is_sub: i64 = row.get(3).map_err(|e| e.to_string())?;
        let origin: String = row.get(4).map_err(|e| e.to_string())?;
        let input = non_negative_u64(row.get::<_, i64>(5).map_err(|e| e.to_string())?);
        let output = non_negative_u64(row.get::<_, i64>(6).map_err(|e| e.to_string())?);
        let cache_read = non_negative_u64(row.get::<_, i64>(7).map_err(|e| e.to_string())?);
        let cache_write = non_negative_u64(row.get::<_, i64>(8).map_err(|e| e.to_string())?);
        let cost: f64 = row.get(9).map_err(|e| e.to_string())?;
        let cost_from_provider: i64 = row.get(10).map_err(|e| e.to_string())?;
        let cost = if cost.is_finite() && cost > 0.0 {
            cost
        } else {
            0.0
        };

        if is_sub != 0 {
            sub_calls = sub_calls.saturating_add(1);
            sub_est_usd += cost;
            sub_tokens.accumulate(input, cache_read, cache_write, output);
            if !provider_id.is_empty() {
                sub_providers.insert(provider_id);
            }
            continue;
        }

        snap.period_calls = snap.period_calls.saturating_add(1);
        snap.period_cost_usd += cost;
        snap.period_tokens
            .accumulate(input, cache_read, cache_write, output);

        let total_tok = input
            .saturating_add(output)
            .saturating_add(cache_read)
            .saturating_add(cache_write);
        if cost_from_provider == 0 && cost <= 0.0 && total_tok > 0 {
            snap.unpriced_calls = snap.unpriced_calls.saturating_add(1);
        }

        let prov_key = if provider_id.is_empty() {
            "unknown".to_string()
        } else {
            provider_id.clone()
        };
        let model_key = if provider_id.is_empty() {
            model_id.clone()
        } else {
            format!("{provider_id}/{model_id}")
        };
        let origin_key = if origin.is_empty() {
            "interactive".to_string()
        } else {
            origin
        };
        let day_key = local_date_at(ts_ms, tz)
            .map(format_date)
            .unwrap_or_else(|_| "unknown".to_string());

        by_provider
            .entry(prov_key)
            .or_default()
            .add(cost, input, cache_read, cache_write, output);
        by_model
            .entry(model_key)
            .or_default()
            .add(cost, input, cache_read, cache_write, output);
        by_origin
            .entry(origin_key)
            .or_default()
            .add(cost, input, cache_read, cache_write, output);
        daily
            .entry(day_key)
            .or_default()
            .add(cost, input, cache_read, cache_write, output);
    }

    if sub_calls > 0 {
        snap.subscription = Some(SubscriptionSummary {
            calls: sub_calls,
            tokens: sub_tokens,
            estimated_usd: sub_est_usd,
            providers: sub_providers.into_iter().collect(),
        });
    }

    let total_cost = snap.period_cost_usd;
    let total_tokens = snap.period_tokens.total;
    snap.by_provider = finalize_buckets(by_provider, total_cost, total_tokens, false);
    snap.by_model = finalize_buckets(by_model, total_cost, total_tokens, false);
    snap.by_origin = finalize_buckets(by_origin, total_cost, total_tokens, false);
    snap.daily = finalize_buckets(daily, total_cost, total_tokens, true);
    Ok(())
}

pub fn resolve_timezone(timezone: Option<&str>) -> Result<BudgetTimezone, String> {
    match timezone {
        None => Ok(BudgetTimezone::Local),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err("timezone must not be empty when specified".to_string());
            }
            trimmed
                .parse::<chrono_tz::Tz>()
                .map(BudgetTimezone::Iana)
                .map_err(|_| format!("unknown IANA timezone '{trimmed}'"))
        }
    }
}

/// Loads `budget.json` returning `Ok(None)` if absent, `Ok(Some(cfg))` if valid,
/// or `Err(msg)` if unreadable or invalid (never mutates disk).
pub fn load_budget_config_raw(agent_dir: &Path) -> Result<Option<BudgetConfig>, String> {
    let path = budget_config_file(agent_dir);
    let Some(value) = read_json_value(&path)? else {
        return Ok(None);
    };
    BudgetConfig::from_json_value(&value).map(Some)
}

#[cfg(test)]
pub fn load_budget_config(agent_dir: &Path) -> BudgetConfigState {
    match load_budget_config_raw(agent_dir) {
        Ok(None) => BudgetConfigState::Inactive,
        Ok(Some(cfg)) => {
            if cfg.enabled && cfg.has_rules() {
                BudgetConfigState::GateActive(cfg)
            } else if cfg.track_usage {
                BudgetConfigState::TrackingOnly(cfg)
            } else {
                BudgetConfigState::Inactive
            }
        }
        Err(err) => BudgetConfigState::ConfigError(err),
    }
}

pub fn save_budget_config(agent_dir: &Path, config: &BudgetConfig) -> Result<BudgetConfig, String> {
    config.validate()?;
    let path = budget_config_file(agent_dir);
    patch_json_file(&path, |map| {
        config.write_into_map(map);
        Ok(())
    })?;
    Ok(config.clone())
}

/// Explicitly overwrites a corrupt or missing `budget.json` with a clean
/// tracking-only configuration using OS-locked `0o600` atomic write.
pub fn reset_budget_to_clean_tracking(agent_dir: &Path) -> Result<BudgetConfig, String> {
    let clean = BudgetConfig {
        enabled: false,
        track_usage: true,
        warn_at: DEFAULT_WARN_AT,
        timezone: None,
        unpriced_models: UnpricedPolicy::Warn,
        global: None,
        providers: BTreeMap::new(),
    };
    clean.validate()?;
    let path = budget_config_file(agent_dir);
    overwrite_json_object_file(&path, &clean.to_json_map())?;
    Ok(clean)
}

#[cfg(test)]
pub fn resolve_rule_cycle(
    rule: &BudgetRule,
    timezone: Option<&str>,
    now_ms: i64,
) -> Result<ResolvedCycle, String> {
    let tz = resolve_timezone(timezone)?;
    resolve_rule_cycle_tz(rule, tz, now_ms)
}

pub fn resolve_rule_cycle_tz(
    rule: &BudgetRule,
    tz: BudgetTimezone,
    now_ms: i64,
) -> Result<ResolvedCycle, String> {
    match (parse_date_only(&rule.start), parse_date_only(&rule.end)) {
        (Some(start_date), Some(end_date)) => resolve_date_only_cycle(
            start_date,
            end_date,
            rule.auto_renew,
            rule.window.as_ref(),
            tz,
            now_ms,
        ),
        (None, None) => resolve_timestamp_cycle(
            &rule.start,
            &rule.end,
            rule.auto_renew,
            rule.window.as_ref(),
            now_ms,
        ),
        _ => Err(format!(
            "start ('{}') and end ('{}') must both be YYYY-MM-DD dates or both be RFC3339 timestamps",
            rule.start, rule.end
        )),
    }
}

fn parse_date_only(raw: &str) -> Option<NaiveDate> {
    let trimmed = raw.trim();
    if trimmed.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

fn resolve_date_only_cycle(
    start_date: NaiveDate,
    end_date: NaiveDate,
    auto_renew: bool,
    window: Option<&WindowRule>,
    tz: BudgetTimezone,
    now_ms: i64,
) -> Result<ResolvedCycle, String> {
    if start_date > end_date {
        return Err(format!(
            "start date ({start_date}) must not be after end date ({end_date})"
        ));
    }
    let end_plus_one = end_date
        .checked_add_days(Days::new(1))
        .ok_or_else(|| format!("end date {end_date} overflows calendar range"))?;

    let initial_start_ms = local_midnight_ms(start_date, tz)?;
    let initial_end_excl_ms = local_midnight_ms(end_plus_one, tz)?;
    if initial_start_ms >= initial_end_excl_ms {
        return Err(format!(
            "start ({start_date}) must precede end ({end_date})"
        ));
    }

    if now_ms < initial_start_ms {
        return Ok(ResolvedCycle::Scheduled {
            starts_at_ms: initial_start_ms,
            start_label: format_date(start_date),
        });
    }

    if !auto_renew {
        if now_ms >= initial_end_excl_ms {
            return Ok(ResolvedCycle::Expired {
                starts_at_ms: initial_start_ms,
                ended_label: format_date(end_date),
            });
        }
        return Ok(ResolvedCycle::Active(build_active_cycle(
            initial_start_ms,
            initial_end_excl_ms,
            format_date(start_date),
            format_date(end_date),
            window,
            now_ms,
        )));
    }

    let now_date = local_date_at(now_ms, tz)?;
    let is_calendar_month = start_date
        .checked_add_months(Months::new(1))
        .is_some_and(|next_month| next_month == end_plus_one);

    let (cycle_start_date, cycle_end_excl_date, cycle_start_ms, cycle_end_excl_ms) =
        if is_calendar_month {
            resolve_calendar_month_period(start_date, now_date, now_ms, tz)?
        } else {
            let span_days = (end_plus_one - start_date).num_days();
            resolve_day_span_period(start_date, span_days, now_date, now_ms, tz)?
        };

    let inclusive_end_date = cycle_end_excl_date
        .checked_sub_days(Days::new(1))
        .ok_or_else(|| "cycle end date underflow".to_string())?;

    Ok(ResolvedCycle::Active(build_active_cycle(
        cycle_start_ms,
        cycle_end_excl_ms,
        format_date(cycle_start_date),
        format_date(inclusive_end_date),
        window,
        now_ms,
    )))
}

fn resolve_calendar_month_period(
    anchor_start: NaiveDate,
    now_date: NaiveDate,
    now_ms: i64,
    tz: BudgetTimezone,
) -> Result<(NaiveDate, NaiveDate, i64, i64), String> {
    let approx_months = (now_date.year() - anchor_start.year()) * 12
        + (now_date.month() as i32 - anchor_start.month() as i32);
    let mut k = u32::try_from(approx_months.max(0)).unwrap_or(0);

    loop {
        let start_d = anchor_start
            .checked_add_months(Months::new(k))
            .ok_or_else(|| "calendar month rollover overflow".to_string())?;
        let end_excl_d = anchor_start
            .checked_add_months(Months::new(k + 1))
            .ok_or_else(|| "calendar month rollover overflow".to_string())?;
        let start_ms = local_midnight_ms(start_d, tz)?;
        let end_excl_ms = local_midnight_ms(end_excl_d, tz)?;
        if now_ms < start_ms && k > 0 {
            k -= 1;
            continue;
        }
        if now_ms >= end_excl_ms {
            k = k
                .checked_add(1)
                .ok_or_else(|| "calendar month index overflow".to_string())?;
            continue;
        }
        return Ok((start_d, end_excl_d, start_ms, end_excl_ms));
    }
}

fn resolve_day_span_period(
    anchor_start: NaiveDate,
    span_days: i64,
    now_date: NaiveDate,
    now_ms: i64,
    tz: BudgetTimezone,
) -> Result<(NaiveDate, NaiveDate, i64, i64), String> {
    let elapsed_days = (now_date - anchor_start).num_days().max(0);
    let mut k = u64::try_from(elapsed_days / span_days).unwrap_or(0);
    let span_u64 = u64::try_from(span_days).map_err(|_| "invalid day span".to_string())?;

    loop {
        let start_offset = k
            .checked_mul(span_u64)
            .ok_or_else(|| "day span rollover overflow".to_string())?;
        let end_offset = start_offset
            .checked_add(span_u64)
            .ok_or_else(|| "day span rollover overflow".to_string())?;
        let start_d = anchor_start
            .checked_add_days(Days::new(start_offset))
            .ok_or_else(|| "day span date overflow".to_string())?;
        let end_excl_d = anchor_start
            .checked_add_days(Days::new(end_offset))
            .ok_or_else(|| "day span date overflow".to_string())?;
        let start_ms = local_midnight_ms(start_d, tz)?;
        let end_excl_ms = local_midnight_ms(end_excl_d, tz)?;
        if now_ms < start_ms && k > 0 {
            k -= 1;
            continue;
        }
        if now_ms >= end_excl_ms {
            k = k
                .checked_add(1)
                .ok_or_else(|| "day span index overflow".to_string())?;
            continue;
        }
        return Ok((start_d, end_excl_d, start_ms, end_excl_ms));
    }
}

fn resolve_timestamp_cycle(
    raw_start: &str,
    raw_end: &str,
    auto_renew: bool,
    window: Option<&WindowRule>,
    now_ms: i64,
) -> Result<ResolvedCycle, String> {
    let start_dt = DateTime::parse_from_rfc3339(raw_start.trim())
        .map_err(|err| format!("invalid start timestamp '{raw_start}': {err}"))?;
    let end_dt = DateTime::parse_from_rfc3339(raw_end.trim())
        .map_err(|err| format!("invalid end timestamp '{raw_end}': {err}"))?;
    let start_ms = start_dt.timestamp_millis();
    let end_excl_ms = end_dt.timestamp_millis();
    if start_ms >= end_excl_ms {
        return Err(format!(
            "start timestamp ({raw_start}) must precede end timestamp ({raw_end})"
        ));
    }
    if now_ms < start_ms {
        return Ok(ResolvedCycle::Scheduled {
            starts_at_ms: start_ms,
            start_label: raw_start.trim().to_string(),
        });
    }
    if !auto_renew {
        if now_ms >= end_excl_ms {
            return Ok(ResolvedCycle::Expired {
                starts_at_ms: start_ms,
                ended_label: raw_end.trim().to_string(),
            });
        }
        return Ok(ResolvedCycle::Active(build_active_cycle(
            start_ms,
            end_excl_ms,
            raw_start.trim().to_string(),
            raw_end.trim().to_string(),
            window,
            now_ms,
        )));
    }
    let span_ms = end_excl_ms - start_ms;
    let k = (now_ms - start_ms) / span_ms;
    let cycle_start_ms = start_ms
        .checked_add(
            k.checked_mul(span_ms)
                .ok_or("timestamp rollover overflow")?,
        )
        .ok_or("timestamp rollover overflow")?;
    let cycle_end_excl_ms = cycle_start_ms
        .checked_add(span_ms)
        .ok_or("timestamp rollover overflow")?;
    let offset = *start_dt.offset();
    let c_start_label = DateTime::<Utc>::from_timestamp_millis(cycle_start_ms)
        .ok_or("timestamp out of range")?
        .with_timezone(&offset)
        .to_rfc3339();
    let c_end_label = DateTime::<Utc>::from_timestamp_millis(cycle_end_excl_ms)
        .ok_or("timestamp out of range")?
        .with_timezone(&offset)
        .to_rfc3339();
    Ok(ResolvedCycle::Active(build_active_cycle(
        cycle_start_ms,
        cycle_end_excl_ms,
        c_start_label,
        c_end_label,
        window,
        now_ms,
    )))
}

fn build_active_cycle(
    start_ms: i64,
    end_exclusive_ms: i64,
    start_label: String,
    end_label: String,
    window: Option<&WindowRule>,
    now_ms: i64,
) -> ActiveCycle {
    let window_bounds = window.map(|win| {
        let win_end = now_ms.min(end_exclusive_ms);
        let win_start = start_ms.max(win_end.saturating_sub(win.length.ms()));
        (win_start, win_end)
    });
    ActiveCycle {
        start_ms,
        end_exclusive_ms,
        start_label,
        end_label,
        window_bounds,
    }
}

fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub fn today_in_timezone(timezone: Option<&str>) -> NaiveDate {
    let tz = resolve_timezone(timezone).unwrap_or(BudgetTimezone::Local);
    let now_ms = Utc::now().timestamp_millis();
    local_date_at(now_ms, tz).unwrap_or_else(|_| Local::now().date_naive())
}

pub(crate) fn local_date_at(now_ms: i64, tz: BudgetTimezone) -> Result<NaiveDate, String> {
    let utc = DateTime::<Utc>::from_timestamp_millis(now_ms)
        .ok_or_else(|| format!("timestamp {now_ms} out of range"))?;
    Ok(match tz {
        BudgetTimezone::Local => utc.with_timezone(&Local).date_naive(),
        BudgetTimezone::Iana(zone) => utc.with_timezone(&zone).date_naive(),
    })
}

fn local_midnight_ms(date: NaiveDate, tz: BudgetTimezone) -> Result<i64, String> {
    match tz {
        BudgetTimezone::Local => resolve_local_start_of_day(&Local, date),
        BudgetTimezone::Iana(zone) => resolve_local_start_of_day(&zone, date),
    }
}

fn resolve_local_start_of_day<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> Result<i64, String> {
    for minute_offset in 0..180_u32 {
        let hour = minute_offset / 60;
        let minute = minute_offset % 60;
        let Some(naive) = date.and_hms_opt(hour, minute, 0) else {
            continue;
        };
        match tz.from_local_datetime(&naive) {
            LocalResult::Single(dt) => return Ok(dt.timestamp_millis()),
            LocalResult::Ambiguous(earliest, _) => return Ok(earliest.timestamp_millis()),
            LocalResult::None => continue,
        }
    }
    Err(format!("could not resolve start of day for {date}"))
}

pub fn format_budget_sync_command(
    provider: Option<&str>,
    actual_usd: f64,
) -> Result<String, String> {
    if !actual_usd.is_finite() || actual_usd < 0.0 {
        return Err("invoice amount must be a finite non-negative USD number".to_string());
    }
    match provider {
        None => Ok(format!("/budget sync {actual_usd:.2}")),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('-')
                || trimmed.chars().any(char::is_whitespace)
            {
                return Err(format!("invalid provider id '{raw}'"));
            }
            Ok(format!("/budget sync {actual_usd:.2} --provider {trimmed}"))
        }
    }
}

/// Delegates invoice calibration to `pi -p --no-session -- "/budget sync ..."`
/// so `pi-code` never writes `<agent_dir>/budget.db` directly.
pub fn sync_invoice_via_pi(
    installation: &Installation,
    provider: Option<&str>,
    actual_usd: f64,
) -> Result<String, String> {
    let command = format_budget_sync_command(provider, actual_usd)?;
    let out = installation.run_local_in(
        None,
        &["-p", "--no-session", "--", &command],
        Duration::from_secs(20),
    )?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.success {
        if !stdout.is_empty() {
            Ok(stdout)
        } else if !stderr.is_empty() {
            Ok(stderr)
        } else {
            Ok(command)
        }
    } else if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!("pi {command} failed ({})", out.status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-budget-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ts(rfc3339: &str) -> i64 {
        DateTime::parse_from_rfc3339(rfc3339)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn parses_validates_and_fails_closed_on_corrupt_budget_json() {
        let dir = temp_dir("config");
        assert_eq!(load_budget_config(&dir), BudgetConfigState::Inactive);

        // Tracking-only config
        let tracking = BudgetConfig {
            enabled: false,
            track_usage: true,
            warn_at: 0.8,
            timezone: Some("Asia/Shanghai".into()),
            unpriced_models: UnpricedPolicy::Warn,
            global: None,
            providers: BTreeMap::new(),
        };
        let saved = save_budget_config(&dir, &tracking).unwrap();
        assert_eq!(load_budget_config(&dir), BudgetConfigState::TrackingOnly(saved));

        // Gate-active config with global + provider rule
        let mut providers = BTreeMap::new();
        providers.insert(
            "anthropic".to_string(),
            BudgetRule {
                start: "2026-12-01".into(),
                end: "2026-12-31".into(),
                auto_renew: true,
                limit_usd: 100.0,
                window: Some(WindowRule {
                    length: WindowDuration::parse("7d").unwrap(),
                    limit_usd: 30.0,
                }),
            },
        );
        let active = BudgetConfig {
            enabled: true,
            track_usage: true,
            warn_at: 0.85,
            timezone: Some("UTC".into()),
            unpriced_models: UnpricedPolicy::Block,
            global: Some(BudgetRule {
                start: "2026-12-01".into(),
                end: "2026-12-31".into(),
                auto_renew: true,
                limit_usd: 200.0,
                window: None,
            }),
            providers,
        };
        let saved_active = save_budget_config(&dir, &active).unwrap();
        assert_eq!(
            load_budget_config(&dir),
            BudgetConfigState::GateActive(saved_active)
        );

        // Reject invalid warnAt (0.0, 1.5) and invalid timezone on save
        let mut bad_warn_zero = active.clone();
        bad_warn_zero.warn_at = 0.0;
        assert!(save_budget_config(&dir, &bad_warn_zero).is_err());

        let mut bad_warn_high = active.clone();
        bad_warn_high.warn_at = 1.5;
        assert!(save_budget_config(&dir, &bad_warn_high).is_err());

        let mut bad_tz = active.clone();
        bad_tz.timezone = Some("Mars/Olympus_Mons".into());
        assert!(save_budget_config(&dir, &bad_tz).is_err());

        // Corrupt JSON -> ConfigError without altering disk
        let corrupt = "{ broken budget json";
        fs::write(budget_config_file(&dir), corrupt).unwrap();
        assert!(matches!(
            load_budget_config(&dir),
            BudgetConfigState::ConfigError(_)
        ));
        assert_eq!(
            fs::read_to_string(budget_config_file(&dir)).unwrap(),
            corrupt
        );

        // Explicit reset writes clean tracking-only config
        let clean = reset_budget_to_clean_tracking(&dir).unwrap();
        assert!(!clean.enabled);
        assert!(clean.track_usage);
        assert_eq!(clean.warn_at, 0.8);
        assert_eq!(clean.unpriced_models, UnpricedPolicy::Warn);
        assert!(clean.global.is_none());
        assert!(clean.providers.is_empty());
        assert_eq!(
            load_budget_config(&dir),
            BudgetConfigState::TrackingOnly(clean)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_calendar_month_and_day_span_auto_renew_cycles_in_iana_timezone() {
        let monthly = BudgetRule {
            start: "2027-01-01".into(),
            end: "2027-01-31".into(),
            auto_renew: true,
            limit_usd: 200.0,
            window: Some(WindowRule {
                length: WindowDuration::parse("7d").unwrap(),
                limit_usd: 40.0,
            }),
        };

        // Non-leap Feb 2027 -> 2027-02-01..2027-02-28; window clamped to cycle start on Feb 3
        let feb_now = ts("2027-02-03T12:00:00+08:00");
        let ResolvedCycle::Active(feb) =
            resolve_rule_cycle(&monthly, Some("Asia/Shanghai"), feb_now).unwrap()
        else {
            panic!("expected active feb cycle");
        };
        assert_eq!(feb.start_label, "2027-02-01");
        assert_eq!(feb.end_label, "2027-02-28");
        assert_eq!(
            feb.window_bounds,
            Some((ts("2027-02-01T00:00:00+08:00"), feb_now))
        );

        // Leap Feb 2028 -> 2028-02-01..2028-02-29
        let leap_now = ts("2028-02-29T12:00:00+08:00");
        let ResolvedCycle::Active(leap) =
            resolve_rule_cycle(&monthly, Some("Asia/Shanghai"), leap_now).unwrap()
        else {
            panic!("expected active leap feb cycle");
        };
        assert_eq!(leap.start_label, "2028-02-01");
        assert_eq!(leap.end_label, "2028-02-29");
        assert_eq!(
            leap.window_bounds,
            Some((leap_now - 7 * 86_400_000, leap_now))
        );

        // 14-day span autoRenew
        let biweekly = BudgetRule {
            start: "2026-12-01".into(),
            end: "2026-12-14".into(),
            auto_renew: true,
            limit_usd: 100.0,
            window: None,
        };
        let ResolvedCycle::Active(period2) = resolve_rule_cycle(
            &biweekly,
            Some("UTC"),
            ts("2026-12-20T10:00:00Z"),
        )
        .unwrap() else {
            panic!("expected active 14d cycle");
        };
        assert_eq!(period2.start_label, "2026-12-15");
        assert_eq!(period2.end_label, "2026-12-28");
    }

    #[test]
    fn formats_budget_sync_command_for_global_and_provider_scopes() {
        assert_eq!(
            format_budget_sync_command(None, 42.5).unwrap(),
            "/budget sync 42.50"
        );
        assert_eq!(
            format_budget_sync_command(Some("anthropic"), 18.25).unwrap(),
            "/budget sync 18.25 --provider anthropic"
        );
        assert!(format_budget_sync_command(None, -1.0).is_err());
        assert!(format_budget_sync_command(None, f64::NAN).is_err());
        assert!(format_budget_sync_command(None, f64::INFINITY).is_err());
        assert!(format_budget_sync_command(Some("bad provider"), 10.0).is_err());
        assert!(format_budget_sync_command(Some("  "), 10.0).is_err());
    }

    const TEST_SCHEMA_SQL: &str = "
        CREATE TABLE IF NOT EXISTS schema_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS spend_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp_ms INTEGER NOT NULL,
            provider_id TEXT NOT NULL,
            model_id TEXT NOT NULL,
            is_subscription INTEGER NOT NULL DEFAULT 0,
            session_id TEXT,
            run_id TEXT,
            origin TEXT NOT NULL,
            input_tokens INTEGER NOT NULL,
            output_tokens INTEGER NOT NULL,
            cache_read_tokens INTEGER NOT NULL,
            cache_write_tokens INTEGER NOT NULL,
            cost_usd REAL NOT NULL,
            cost_from_provider INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS calibrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp_ms INTEGER NOT NULL,
            scope_key TEXT NOT NULL,
            cycle_start_ms INTEGER NOT NULL,
            delta_usd REAL NOT NULL,
            note TEXT
        );
        CREATE TABLE IF NOT EXISTS alert_latches (
            scope_key TEXT NOT NULL,
            cycle_start_ms INTEGER NOT NULL,
            alert_kind TEXT NOT NULL,
            fired_at_ms INTEGER NOT NULL,
            limit_usd REAL NOT NULL,
            PRIMARY KEY (scope_key, cycle_start_ms, alert_kind)
        );
    ";

    #[test]
    fn aggregates_paid_vs_subscription_calibrations_windows_and_daily_breakdown() {
        let dir = temp_dir("sqlite-agg");
        let cfg = BudgetConfig {
            enabled: true,
            track_usage: true,
            warn_at: 0.8,
            timezone: Some("UTC".into()),
            unpriced_models: UnpricedPolicy::Warn,
            global: Some(BudgetRule {
                start: "2026-12-01".into(),
                end: "2026-12-31".into(),
                auto_renew: true,
                limit_usd: 100.0,
                window: Some(WindowRule {
                    length: WindowDuration::parse("7d").unwrap(),
                    limit_usd: 40.0,
                }),
            }),
            providers: BTreeMap::new(),
        };
        save_budget_config(&dir, &cfg).unwrap();

        let db_path = budget_db_file(&dir);
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(TEST_SCHEMA_SQL).unwrap();

        let cycle_start = ts("2026-12-01T00:00:00Z");
        let now = ts("2026-12-15T12:00:00Z");

        // Paid call inside cycle, BEFORE 7d window (Dec 2)
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'anthropic', 'claude-sonnet-4', 0, 'interactive', 1000, 500, 3000, 200, 12.0, 1)",
            rusqlite::params![ts("2026-12-02T10:00:00Z")],
        ).unwrap();

        // Paid call inside cycle AND inside 7d window (Dec 14)
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'openai', 'gpt-5', 0, 'subagent', 2000, 1000, 2000, 0, 18.0, 1)",
            rusqlite::params![ts("2026-12-14T15:00:00Z")],
        ).unwrap();

        // Subscription / OAuth call (Dec 14) -> MUST NOT count toward paid global spend cap
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'anthropic-oauth', 'claude-opus-4', 1, 'interactive', 5000, 1000, 0, 0, 50.0, 0)",
            rusqlite::params![ts("2026-12-14T16:00:00Z")],
        ).unwrap();

        // Unpriced paid call (0 cost, non-empty tokens, Dec 15)
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'local-ollama', 'qwen3', 0, 'interactive', 800, 200, 0, 0, 0.0, 0)",
            rusqlite::params![ts("2026-12-15T09:00:00Z")],
        ).unwrap();

        // Calibration delta for global cycle (+5.0 USD)
        conn.execute(
            "INSERT INTO calibrations (timestamp_ms, scope_key, cycle_start_ms, delta_usd, note)
             VALUES (?1, 'global', ?2, 5.0, 'invoice sync')",
            rusqlite::params![ts("2026-12-14T20:00:00Z"), cycle_start],
        )
        .unwrap();
        drop(conn);

        let snap = load_dashboard(&dir, BudgetTimeRange::CurrentCycle, now);
        assert!(snap.db_exists);
        assert!(snap.db_error.is_none());
        assert_eq!(snap.rule_cards.len(), 1);
        let global = &snap.rule_cards[0];
        assert_eq!(global.scope_key, "global");
        // Paid raw = 12 + 18 + 0 = 30.0 (subscription 50.0 excluded!)
        assert!((global.raw_spend_usd - 30.0).abs() < 1e-6);
        assert!((global.calibration_delta_usd - 5.0).abs() < 1e-6);
        assert!((global.effective_spend_usd - 35.0).abs() < 1e-6);
        assert!((global.percent - 0.35).abs() < 1e-6);
        // 7d sliding window spend: only Dec 14 paid (18.0) + Dec 15 unpriced (0.0) = 18.0
        assert!((global.window_spend_usd.unwrap() - 18.0).abs() < 1e-6);
        // Cache hit pct for paid calls: cache_read = 5000, uncached_input = 3800 => 5000/8800
        let expected_cache_pct = (5000.0 / 8800.0) * 100.0;
        assert!((global.tokens.cache_hit_pct - expected_cache_pct).abs() < 0.01);

        // Subscription captured separately
        let sub = snap.subscription.as_ref().expect("subscription summary");
        assert_eq!(sub.calls, 1);
        assert!((sub.estimated_usd - 50.0).abs() < 1e-6);
        assert_eq!(sub.providers, vec!["anthropic-oauth".to_string()]);

        // Unpriced calls counted
        assert_eq!(snap.unpriced_calls, 1);

        // Breakdowns populated
        assert_eq!(snap.by_provider.len(), 3); // openai, anthropic, local-ollama (paid)
        assert_eq!(snap.by_model.len(), 3);
        assert_eq!(snap.by_origin.len(), 2); // interactive, subagent
        assert_eq!(snap.daily.len(), 3); // 2026-12-02, 2026-12-14, 2026-12-15
        assert_eq!(snap.daily[0].key, "2026-12-02");
        assert_eq!(snap.daily[1].key, "2026-12-14");
        assert_eq!(snap.daily[2].key, "2026-12-15");

        // Recent calibrations populated
        assert_eq!(snap.recent_calibrations.len(), 1);
        assert_eq!(snap.recent_calibrations[0].scope_key, "global");
        assert!((snap.recent_calibrations[0].delta_usd - 5.0).abs() < 1e-6);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn handles_missing_and_corrupt_budget_db_strictly_read_only() {
        let dir = temp_dir("sqlite-ro");
        let now = ts("2026-12-15T12:00:00Z");

        // 1. Missing budget.db -> db_exists == false, db_error == None, file NOT created
        let missing = load_dashboard(&dir, BudgetTimeRange::CurrentCycle, now);
        assert!(!missing.db_exists);
        assert!(missing.db_error.is_none());
        assert!(!budget_db_file(&dir).exists());

        // 2. Corrupt bytes in budget.db -> db_error.is_some(), file NOT mutated
        let junk = b"not a valid sqlite database file!!!";
        fs::write(budget_db_file(&dir), junk).unwrap();
        let corrupt = load_dashboard(&dir, BudgetTimeRange::CurrentCycle, now);
        assert!(corrupt.db_exists);
        assert!(corrupt.db_error.is_some());
        assert_eq!(fs::read(budget_db_file(&dir)).unwrap(), junk);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provider_reported_zero_cost_does_not_count_as_unpriced() {
        let dir = temp_dir("provider-zero-cost");
        let db_path = budget_db_file(&dir);
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(TEST_SCHEMA_SQL).unwrap();

        let now = ts("2026-12-15T12:00:00Z");
        // Provider explicitly reported $0.00 (cost_from_provider = 1) -> NOT unpriced
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'openrouter', 'free-tier', 0, 'interactive', 1000, 300, 0, 0, 0.0, 1)",
            rusqlite::params![ts("2026-12-15T10:00:00Z")],
        ).unwrap();
        // Model lacked pricing metadata (cost_from_provider = 0) -> IS unpriced
        conn.execute(
            "INSERT INTO spend_events (timestamp_ms, provider_id, model_id, is_subscription, origin, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd, cost_from_provider)
             VALUES (?1, 'local', 'custom-model', 0, 'interactive', 1000, 300, 0, 0, 0.0, 0)",
            rusqlite::params![ts("2026-12-15T11:00:00Z")],
        ).unwrap();
        drop(conn);

        let snap = load_dashboard(&dir, BudgetTimeRange::All, now);
        assert_eq!(
            snap.unpriced_calls, 1,
            "cost_from_provider = 1 must not trigger unpriced model warning"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
