//! `pi-plugin-budget` configuration store (`<agent_dir>/budget.json`),
//! calendar/IANA cycle engine, strictly read-only `budget.db` aggregator, and
//! `/budget sync` invoice calibration runner.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, LocalResult, Months, NaiveDate, TimeZone, Utc};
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

impl BudgetConfigState {
    pub fn config(&self) -> Option<&BudgetConfig> {
        match self {
            Self::TrackingOnly(cfg) | Self::GateActive(cfg) => Some(cfg),
            Self::Inactive | Self::ConfigError(_) => None,
        }
    }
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
}
