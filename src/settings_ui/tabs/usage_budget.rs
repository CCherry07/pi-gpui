//! `Usage & Budget` tab: FinOps spend governance, strictly read-only `budget.db`
//! analytics, rule & policy management, and `/budget sync` invoice calibration.

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, Utc};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, MouseButton, SharedString, Window,
    div, prelude::*, px, relative,
};
use gpuicn::badge::{Badge, BadgeVariant};
use gpuicn::switch::Switch;

use crate::pi::PiFlavor;
use crate::pi_config::budget::{
    BreakdownDimension, BreakdownRow, BudgetConfigState, BudgetRule, BudgetTimeRange,
    RuleSpendCard, TokenBreakdown, UnpricedPolicy, WindowDuration, WindowRule, today_in_timezone,
};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{settings_pi_rs_only_banner, settings_row, settings_section};
use crate::text_input::TextInput;
use crate::ui::prelude::*;

const WARN_PRESETS: [f64; 5] = [0.5, 0.7, 0.8, 0.9, 0.95];
const TIMEZONE_PRESETS: [(&str, Option<&str>); 6] = [
    ("Local", None),
    ("UTC", Some("UTC")),
    ("Asia/Shanghai", Some("Asia/Shanghai")),
    ("America/New_York", Some("America/New_York")),
    ("America/Los_Angeles", Some("America/Los_Angeles")),
    ("Europe/London", Some("Europe/London")),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BudgetMetricMode {
    #[default]
    Cost,
    Tokens,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressTone {
    Ok,
    Warn,
    Exceeded,
}

pub fn progress_tone(percent: f64, warn_at: f64) -> ProgressTone {
    if percent >= 1.0 {
        ProgressTone::Exceeded
    } else if percent >= warn_at {
        ProgressTone::Warn
    } else {
        ProgressTone::Ok
    }
}

pub fn can_sync_invoice(state: &BudgetConfigState) -> bool {
    matches!(state, BudgetConfigState::GateActive(_))
}

pub fn window_utilization_percent(spend: f64, limit: f64) -> f64 {
    if limit > 0.0 {
        spend / limit
    } else if spend > 0.0 {
        1.0
    } else {
        0.0
    }
}

pub fn daily_table_rows(daily: &[BreakdownRow]) -> Vec<BreakdownRow> {
    daily.iter().rev().cloned().collect()
}

pub fn visible_breakdown_count(total: usize, show_all: bool) -> usize {
    if show_all { total } else { total.min(12) }
}

pub fn current_month_date_bounds(today: NaiveDate) -> (String, String) {
    let start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let end = start
        .checked_add_months(Months::new(1))
        .and_then(|next| next.checked_sub_days(Days::new(1)))
        .unwrap_or(today);
    (
        start.format("%Y-%m-%d").to_string(),
        end.format("%Y-%m-%d").to_string(),
    )
}

pub struct BudgetRuleEditorState {
    pub is_provider_rule: bool,
    pub original_provider: Option<String>,
    pub provider_input: Entity<TextInput>,
    pub start_input: Entity<TextInput>,
    pub end_input: Entity<TextInput>,
    pub limit_usd_input: Entity<TextInput>,
    pub auto_renew: bool,
    pub window_length_input: Entity<TextInput>,
    pub window_limit_input: Entity<TextInput>,
    pub error: Option<String>,
}

impl BudgetRuleEditorState {
    pub fn open(
        provider: Option<String>,
        existing: Option<&BudgetRule>,
        timezone: Option<&str>,
        cx: &mut App,
    ) -> Self {
        let is_provider_rule = provider.is_some();
        let (default_start, default_end) = current_month_date_bounds(today_in_timezone(timezone));
        let provider_initial = provider.clone().unwrap_or_default();
        let start_initial = existing
            .map(|r| r.start.clone())
            .unwrap_or(default_start);
        let end_initial = existing.map(|r| r.end.clone()).unwrap_or(default_end);
        let limit_initial = existing
            .map(|r| format!("{:.2}", r.limit_usd))
            .unwrap_or_else(|| "100.00".to_string());
        let auto_renew = existing.map(|r| r.auto_renew).unwrap_or(true);
        let win_len_initial = existing
            .and_then(|r| r.window.as_ref())
            .map(|w| w.length.to_string())
            .unwrap_or_default();
        let win_limit_initial = existing
            .and_then(|r| r.window.as_ref())
            .map(|w| format!("{:.2}", w.limit_usd))
            .unwrap_or_default();

        let provider_input = cx.new(|cx| {
            let mut input = TextInput::single_line("anthropic", cx);
            if !provider_initial.is_empty() {
                input.set_text(provider_initial, cx);
            }
            input
        });
        let start_input = cx.new(|cx| {
            let mut input = TextInput::single_line("YYYY-MM-DD", cx);
            input.set_text(start_initial, cx);
            input
        });
        let end_input = cx.new(|cx| {
            let mut input = TextInput::single_line("YYYY-MM-DD", cx);
            input.set_text(end_initial, cx);
            input
        });
        let limit_usd_input = cx.new(|cx| {
            let mut input = TextInput::single_line("200.00", cx);
            input.set_text(limit_initial, cx);
            input
        });
        let window_length_input = cx.new(|cx| {
            let mut input = TextInput::single_line("7d", cx);
            if !win_len_initial.is_empty() {
                input.set_text(win_len_initial, cx);
            }
            input
        });
        let window_limit_input = cx.new(|cx| {
            let mut input = TextInput::single_line("30.00", cx);
            if !win_limit_initial.is_empty() {
                input.set_text(win_limit_initial, cx);
            }
            input
        });

        Self {
            is_provider_rule,
            original_provider: provider.filter(|p| !p.trim().is_empty()),
            provider_input,
            start_input,
            end_input,
            limit_usd_input,
            auto_renew,
            window_length_input,
            window_limit_input,
            error: None,
        }
    }

    pub fn build_rule(&self, cx: &App) -> Result<(Option<String>, BudgetRule), String> {
        let provider = if self.is_provider_rule {
            let id = self.provider_input.read(cx).text().trim().to_string();
            if id.is_empty() || id.chars().any(char::is_whitespace) {
                return Err(t!("settings-budget-err-provider-id"));
            }
            Some(id)
        } else {
            None
        };
        let start = self.start_input.read(cx).text().trim().to_string();
        let end = self.end_input.read(cx).text().trim().to_string();
        let limit_raw = self
            .limit_usd_input
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('$')
            .to_string();
        let limit_usd: f64 = limit_raw
            .parse()
            .map_err(|_| t!("settings-budget-err-limit"))?;
        if !limit_usd.is_finite() || limit_usd < 0.0 {
            return Err(t!("settings-budget-err-limit"));
        }

        let win_len_raw = self.window_length_input.read(cx).text().trim().to_string();
        let win_limit_raw = self
            .window_limit_input
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('$')
            .to_string();
        let window = match (win_len_raw.is_empty(), win_limit_raw.is_empty()) {
            (true, true) => None,
            (false, false) => {
                let length = WindowDuration::parse(&win_len_raw)?;
                let win_limit: f64 = win_limit_raw
                    .parse()
                    .map_err(|_| t!("settings-budget-err-window-limit"))?;
                if !win_limit.is_finite() || win_limit < 0.0 {
                    return Err(t!("settings-budget-err-window-limit"));
                }
                Some(WindowRule {
                    length,
                    limit_usd: win_limit,
                })
            }
            _ => return Err(t!("settings-budget-err-window-pair")),
        };

        Ok((
            provider,
            BudgetRule {
                start,
                end,
                auto_renew: self.auto_renew,
                limit_usd,
                window,
            },
        ))
    }
}

pub struct BudgetSyncModalState {
    pub scope_provider: Option<String>,
    pub current_effective_usd: f64,
    pub actual_usd_input: Entity<TextInput>,
    pub running: bool,
    pub error: Option<String>,
}

impl BudgetSyncModalState {
    pub fn open(scope_provider: Option<String>, current_effective_usd: f64, cx: &mut App) -> Self {
        let actual_usd_input = cx.new(|cx| {
            let mut input = TextInput::single_line("42.50", cx);
            input.set_text(format!("{current_effective_usd:.2}"), cx);
            input
        });
        Self {
            scope_provider,
            current_effective_usd,
            actual_usd_input,
            running: false,
            error: None,
        }
    }

    pub fn parsed_actual_usd(&self, cx: &App) -> Option<f64> {
        let raw = self
            .actual_usd_input
            .read(cx)
            .text()
            .trim()
            .trim_start_matches('$')
            .to_string();
        let val: f64 = raw.parse().ok()?;
        (val.is_finite() && val >= 0.0).then_some(val)
    }
}

fn format_usd(amount: f64) -> String {
    format!("${amount:.2}")
}

fn format_signed_usd(delta: f64) -> String {
    if delta >= 0.0 {
        format!("+${delta:.2}")
    } else {
        format!("-${:.2}", delta.abs())
    }
}

fn format_tokens(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.2}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

fn format_timestamp_short(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| ms.to_string())
}

fn tone_color(tone: ProgressTone, cx: &App) -> gpui::Hsla {
    let colors = &cx.theme().colors;
    match tone {
        ProgressTone::Ok => colors.success,
        ProgressTone::Warn => colors.warning,
        ProgressTone::Exceeded => colors.error,
    }
}

fn render_progress_bar(
    id: impl Into<ElementId>,
    percent: f64,
    warn_at: Option<f64>,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let clamped = percent.clamp(0.0, 1.0) as f32;
    let tone = progress_tone(percent, warn_at.unwrap_or(0.8));
    let fill = tone_color(tone, cx);

    div()
        .id(id)
        .relative()
        .w_full()
        .h(ui_px(8., cx))
        .rounded(px(4.))
        .bg(colors.element_background)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(clamped))
                .rounded(px(4.))
                .bg(fill),
        )
        .when_some(warn_at.filter(|w| *w > 0.0 && *w < 1.0), |bar, threshold| {
            bar.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(threshold as f32))
                    .w(px(2.))
                    .bg(colors.text.opacity(0.45)),
            )
        })
        .into_any_element()
}

fn render_token_strip(tokens: &TokenBreakdown, calls: u64, delta: Option<f64>) -> AnyElement {
    h_flex()
        .w_full()
        .gap(px(12.))
        .flex_wrap()
        .items_center()
        .child(
            Label::new(t!("settings-budget-tokens-total", count = format_tokens(tokens.total)))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .child(
            Label::new(t!(
                "settings-budget-tokens-io",
                input = format_tokens(tokens.uncached_input),
                cache_read = format_tokens(tokens.cache_read),
                cache_write = format_tokens(tokens.cache_write),
                output = format_tokens(tokens.output)
            ))
            .size(LabelSize::XSmall)
            .color(Color::Muted),
        )
        .child(
            Label::new(t!(
                "settings-budget-cache-hit",
                pct = format!("{:.0}%", tokens.cache_hit_pct)
            ))
            .size(LabelSize::XSmall)
            .color(Color::Muted),
        )
        .child(
            Label::new(t!("settings-budget-calls", count = calls))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .when_some(delta.filter(|d| d.abs() >= 0.005), |el, d| {
            el.child(
                Label::new(t!("settings-budget-calibrated", delta = format_signed_usd(d)))
                    .size(LabelSize::XSmall)
                    .color(Color::Accent),
            )
        })
        .into_any_element()
}

fn render_rule_card(
    card: &RuleSpendCard,
    sync_enabled: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let scope_key = card.scope_key.clone();
    let provider_for_edit = card.provider_id.clone();
    let provider_for_delete = card.provider_id.clone();
    let provider_for_sync = card.provider_id.clone();
    let effective_usd = card.effective_spend_usd;
    let tone = progress_tone(card.percent, card.warn_at);
    let status_badge = match card.cycle_status.as_str() {
        "scheduled" => Some((t!("settings-budget-cycle-scheduled"), BadgeVariant::Secondary)),
        "expired" => Some((t!("settings-budget-cycle-expired"), BadgeVariant::Destructive)),
        "error" => Some((t!("settings-budget-status-error"), BadgeVariant::Destructive)),
        _ => None,
    };

    v_flex()
        .id(ElementId::Name(format!("budget-card-{scope_key}").into()))
        .w_full()
        .p(px(14.))
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(colors.border_variant)
        .bg(colors.panel_background)
        .child(
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .flex_wrap()
                .child(
                    Label::new(card.label.clone())
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(
                    Label::new(format!("{} ~ {}", card.cycle_start_label, card.cycle_end_label))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                )
                .when(card.cycle_status == "active", |el| {
                    el.child(
                        Badge::new(t!("settings-budget-days-left", days = card.days_remaining))
                            .variant(BadgeVariant::Secondary),
                    )
                })
                .when_some(status_badge, |el, (text, variant)| {
                    el.child(Badge::new(text).variant(variant))
                })
                .child(div().flex_1())
                .child(
                    Button::new(
                        ElementId::Name(format!("budget-sync-card-{scope_key}").into()),
                        t!("settings-budget-sync-btn"),
                    )
                    .size(ButtonSize::Compact)
                    .disabled(!sync_enabled)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_budget_sync_modal(
                            provider_for_sync.clone(),
                            effective_usd,
                            window,
                            cx,
                        );
                    })),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("budget-edit-card-{scope_key}").into()),
                        t!("settings-edit"),
                    )
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_budget_rule_editor(provider_for_edit.clone(), window, cx);
                    })),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("budget-delete-card-{scope_key}").into()),
                        t!("settings-delete"),
                    )
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_budget_rule(provider_for_delete.clone(), cx);
                    })),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .items_baseline()
                .gap(px(8.))
                .child(
                    Label::new(format_usd(card.effective_spend_usd))
                        .size(LabelSize::Large)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(
                    Label::new(format!("/ {}", format_usd(card.limit_usd)))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .child(div().flex_1())
                .child(
                    Label::new(format!("{:.0}%", card.percent * 100.0))
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD)
                        .color(match tone {
                            ProgressTone::Ok => Color::Success,
                            ProgressTone::Warn => Color::Warning,
                            ProgressTone::Exceeded => Color::Error,
                        }),
                ),
        )
        .child(render_progress_bar(
            ElementId::Name(format!("budget-bar-{scope_key}").into()),
            card.percent,
            Some(card.warn_at),
            cx,
        ))
        .when_some(
            card.window_length_label
                .as_ref()
                .zip(card.window_spend_usd)
                .zip(card.window_limit_usd),
            |el, ((win_len, win_spend), win_limit)| {
                let win_pct = window_utilization_percent(win_spend, win_limit);
                el.child(
                    v_flex()
                        .w_full()
                        .gap(px(4.))
                        .pt(px(2.))
                        .child(
                            h_flex()
                                .w_full()
                                .child(
                                    Label::new(t!(
                                        "settings-budget-window-label",
                                        length = win_len.clone(),
                                        spent = format_usd(win_spend),
                                        limit = format_usd(win_limit)
                                    ))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted),
                                )
                                .child(div().flex_1())
                                .child(
                                    Label::new(format!("{:.0}%", win_pct * 100.0))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted),
                                ),
                        )
                        .child(render_progress_bar(
                            ElementId::Name(format!("budget-win-bar-{scope_key}").into()),
                            win_pct,
                            Some(card.warn_at),
                            cx,
                        )),
                )
            },
        )
        .child(render_token_strip(
            &card.tokens,
            card.calls,
            Some(card.calibration_delta_usd),
        ))
        .into_any_element()
}

fn render_breakdown_list(
    rows: &[BreakdownRow],
    metric: BudgetMetricMode,
    show_all: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    if rows.is_empty() {
        return Label::new(t!("settings-budget-no-spend-data"))
            .size(LabelSize::Small)
            .color(Color::Muted)
            .into_any_element();
    }

    let limit = visible_breakdown_count(rows.len(), show_all);
    let items = rows.iter().take(limit).enumerate().map(|(idx, row)| {
        let share = match metric {
            BudgetMetricMode::Cost => row.share_cost,
            BudgetMetricMode::Tokens => row.share_tokens,
        };
        let primary_val = match metric {
            BudgetMetricMode::Cost => format_usd(row.cost_usd),
            BudgetMetricMode::Tokens => format_tokens(row.tokens.total),
        };
        v_flex()
            .id(ElementId::Name(format!("budget-breakdown-row-{idx}").into()))
            .w_full()
            .gap(px(4.))
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(Label::new(row.key.clone()).size(LabelSize::Small).truncate()),
                    )
                    .child(
                        Label::new(t!("settings-budget-calls", count = row.calls))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(
                        Label::new(t!(
                            "settings-budget-cache-hit",
                            pct = format!("{:.0}%", row.tokens.cache_hit_pct)
                        ))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                    )
                    .child(
                        Label::new(primary_val)
                            .size(LabelSize::Small)
                            .weight(FontWeight::MEDIUM),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(ui_px(5., cx))
                    .rounded(px(3.))
                    .bg(colors.element_background)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(share.clamp(0.0, 1.0) as f32))
                            .rounded(px(3.))
                            .bg(colors.text_accent),
                    ),
            )
            .into_any_element()
    });

    v_flex()
        .w_full()
        .gap(px(10.))
        .children(items)
        .when(rows.len() > 12, |el| {
            let count = rows.len();
            el.child(
                Button::new(
                    "budget-breakdown-toggle-all",
                    if show_all {
                        t!("settings-show-less")
                    } else {
                        t!("settings-show-all", count = count)
                    },
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.budget_breakdown_show_all = !this.budget_breakdown_show_all;
                    cx.notify();
                })),
            )
        })
        .into_any_element()
}

fn render_daily_bar_chart(
    daily: &[BreakdownRow],
    metric: BudgetMetricMode,
    show_all: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    if daily.is_empty() {
        return Label::new(t!("settings-budget-no-spend-data"))
            .size(LabelSize::Small)
            .color(Color::Muted)
            .into_any_element();
    }

    let visible: Vec<&BreakdownRow> = daily.iter().rev().take(14).collect::<Vec<_>>().into_iter().rev().collect();
    let max_val = visible
        .iter()
        .map(|row| match metric {
            BudgetMetricMode::Cost => row.cost_usd,
            BudgetMetricMode::Tokens => row.tokens.total as f64,
        })
        .fold(0.0_f64, f64::max)
        .max(1e-9);

    let bars = visible.iter().enumerate().map(|(idx, row)| {
        let value = match metric {
            BudgetMetricMode::Cost => row.cost_usd,
            BudgetMetricMode::Tokens => row.tokens.total as f64,
        };
        let frac = (value / max_val).clamp(0.04, 1.0) as f32;
        let bar_px = (frac * 84.0).max(4.0);
        let short_day = row.key.get(5..).unwrap_or(&row.key).to_string();
        let val_label = match metric {
            BudgetMetricMode::Cost => format!("${:.1}", row.cost_usd),
            BudgetMetricMode::Tokens => format_tokens(row.tokens.total),
        };
        v_flex()
            .id(ElementId::Name(format!("budget-daily-bar-{idx}").into()))
            .flex_1()
            .min_w(px(28.))
            .gap(px(4.))
            .items_center()
            .justify_end()
            .child(
                Label::new(val_label)
                    .size(LabelSize::XSmall)
                    .color(Color::Muted),
            )
            .child(
                div()
                    .w_full()
                    .max_w(px(26.))
                    .h(ui_px(bar_px, cx))
                    .rounded_t(px(4.))
                    .bg(colors.text_accent.opacity(0.85)),
            )
            .child(
                Label::new(short_day)
                    .size(LabelSize::XSmall)
                    .color(Color::Muted),
            )
            .into_any_element()
    });

    v_flex()
        .w_full()
        .gap(px(12.))
        .child(
            h_flex()
                .w_full()
                .min_h(ui_px(128., cx))
                .px(px(8.))
                .pt(px(8.))
                .pb(px(4.))
                .gap(px(6.))
                .items_end()
                .rounded(px(8.))
                .bg(colors.panel_background)
                .border_1()
                .border_color(colors.border_variant)
                .children(bars),
        )
        .child(render_breakdown_list(
            &daily_table_rows(daily),
            metric,
            show_all,
            cx,
        ))
        .into_any_element()
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();

    if this.selected_flavor(cx) == Some(PiFlavor::UpstreamJs) {
        return v_flex()
            .id("usage-budget")
            .w_full()
            .gap(px(14.))
            .child(settings_pi_rs_only_banner(
                "usage-budget-pi-rs-only",
                t!("settings-tab-usage-budget"),
                cx,
            ))
            .into_any_element();
    }

    let Some(snapshot) = this
        .budget_slot
        .value
        .as_ref()
        .and_then(|res| res.as_ref().ok())
        .cloned()
    else {
        let err = this
            .budget_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().err())
            .cloned();
        let body = if let Some(err) = err {
            Label::new(err).size(LabelSize::Small).color(Color::Warning)
        } else {
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
        };
        return settings_section(
            "usage-budget",
            t!("settings-tab-usage-budget"),
            Some(t!("settings-budget-about")),
            this.highlight_section.as_deref() == Some("usage-budget"),
            vec![body.into_any_element()],
            cx,
        );
    };

    let (status_label, status_variant) = match &snapshot.config_state {
        BudgetConfigState::Inactive => (t!("settings-budget-status-inactive"), BadgeVariant::Secondary),
        BudgetConfigState::TrackingOnly(_) => {
            (t!("settings-budget-status-tracking"), BadgeVariant::Outline)
        }
        BudgetConfigState::GateActive(_) => (t!("settings-budget-status-active"), BadgeVariant::Default),
        BudgetConfigState::ConfigError(_) => {
            (t!("settings-budget-status-error"), BadgeVariant::Destructive)
        }
    };

    // Toolbar: range selector + status pill + refresh
    let range_pills = h_flex().gap(px(4.)).items_center().children(
        [
            (BudgetTimeRange::CurrentCycle, t!("settings-budget-range-cycle")),
            (BudgetTimeRange::Days7, t!("settings-budget-range-7d")),
            (BudgetTimeRange::Days30, t!("settings-budget-range-30d")),
            (BudgetTimeRange::All, t!("settings-budget-range-all")),
        ]
        .into_iter()
        .enumerate()
        .map(|(idx, (range, label))| {
            let active = this.budget_range == range;
            Button::new(
                ElementId::Name(format!("budget-range-{idx}").into()),
                label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.budget_range = range;
                this.load_budget_async(true, cx);
            }))
        }),
    );

    let toolbar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(range_pills)
        .child(Badge::new(status_label).variant(status_variant))
        .child(div().flex_1())
        .child(
            Button::new("budget-refresh-btn", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_budget_async(true, cx);
                })),
        );

    let mut page = v_flex().w_full().gap(px(16.)).child(toolbar);

    // Conditional banner 1: budget.json parse/validation error (fail-closed)
    if let BudgetConfigState::ConfigError(err_text) = &snapshot.config_state {
        let cfg_path = snapshot.config_path.clone();
        page = page.child(
            v_flex()
                .id("budget-config-error-banner")
                .w_full()
                .p(px(12.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.error.opacity(0.45))
                .bg(colors.error_background)
                .child(
                    Label::new(t!("settings-budget-config-error-title"))
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Error),
                )
                .child(Label::new(err_text.clone()).size(LabelSize::XSmall))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            Button::new("budget-err-reveal-json", t!("settings-reveal"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(move |_, _, _| {
                                    crate::platform::reveal_in_file_manager(&cfg_path);
                                }),
                        )
                        .child(
                            Button::new(
                                "budget-err-reset-clean",
                                t!("settings-budget-reset-clean"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Tinted(TintColor::Accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reset_budget_to_clean_tracking_async(cx);
                            })),
                        ),
                ),
        );
    }

    // Conditional banner 2: budget.db error
    if let Some(db_err) = &snapshot.db_error {
        let db_path = snapshot.db_path.clone();
        page = page.child(
            h_flex()
                .id("budget-db-error-banner")
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .gap(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.warning.opacity(0.45))
                .bg(colors.warning_background)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(t!("settings-budget-db-error", error = db_err.clone()))
                            .size(LabelSize::XSmall),
                    ),
                )
                .child(
                    Button::new("budget-err-reveal-db", t!("settings-reveal"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .on_click(move |_, _, _| {
                            crate::platform::reveal_in_file_manager(&db_path);
                        }),
                ),
        );
    }

    // Conditional banner 3: unpriced calls notice
    if snapshot.unpriced_calls > 0 {
        page = page.child(
            h_flex()
                .id("budget-unpriced-banner")
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.warning.opacity(0.35))
                .bg(colors.warning_background)
                .child(
                    Icon::new(IconName::Warning)
                        .size(IconSize::Small)
                        .color(Color::Warning),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(t!(
                            "settings-budget-unpriced-banner",
                            count = snapshot.unpriced_calls
                        ))
                        .size(LabelSize::XSmall),
                    ),
                ),
        );
    }

    // Section 1: Overview (empty onboarding OR rule cards / period summary + subscription strip)
    let mut overview_rows: Vec<AnyElement> = Vec::new();
    let is_inactive_empty = matches!(snapshot.config_state, BudgetConfigState::Inactive)
        && snapshot.rule_cards.is_empty()
        && snapshot.period_calls == 0
        && snapshot.subscription.is_none();

    if is_inactive_empty {
        overview_rows.push(
            v_flex()
                .w_full()
                .gap(px(10.))
                .py(px(6.))
                .child(
                    Label::new(t!("settings-budget-empty-title"))
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(
                    Label::new(t!("settings-budget-empty-desc"))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                )
                .child(
                    h_flex()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(
                            Button::new(
                                "budget-onboard-monthly",
                                t!("settings-budget-set-monthly"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Tinted(TintColor::Accent))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_budget_rule_editor(None, window, cx);
                            })),
                        )
                        .child(
                            Button::new(
                                "budget-onboard-tracking",
                                t!("settings-budget-enable-tracking"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mutate_budget_config(cx, |cfg| {
                                    cfg.track_usage = true;
                                });
                            })),
                        ),
                )
                .into_any_element(),
        );
    } else {
        if snapshot.rule_cards.is_empty() {
            overview_rows.push(
                v_flex()
                    .w_full()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .w_full()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                Label::new(format_usd(snapshot.period_cost_usd))
                                    .size(LabelSize::Large)
                                    .weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                Label::new(t!("settings-budget-period-spend"))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new(
                                    "budget-add-monthly-btn",
                                    t!("settings-budget-set-monthly"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_budget_rule_editor(None, window, cx);
                                })),
                            ),
                    )
                    .child(render_token_strip(
                        &snapshot.period_tokens,
                        snapshot.period_calls,
                        None,
                    ))
                    .into_any_element(),
            );
        } else {
            let sync_enabled = can_sync_invoice(&snapshot.config_state);
            for card in &snapshot.rule_cards {
                overview_rows.push(render_rule_card(card, sync_enabled, cx));
            }
        }

        if let Some(sub) = &snapshot.subscription {
            overview_rows.push(
                v_flex()
                    .w_full()
                    .p(px(10.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(colors.info.opacity(0.35))
                    .bg(colors.info_background.opacity(0.45))
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                Label::new(t!("settings-budget-sub-title"))
                                    .size(LabelSize::Small)
                                    .weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                Badge::new(t!("settings-budget-sub-excluded"))
                                    .variant(BadgeVariant::Secondary),
                            )
                            .child(div().flex_1())
                            .child(
                                Label::new(t!(
                                    "settings-budget-sub-est",
                                    amount = format_usd(sub.estimated_usd)
                                ))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                            ),
                    )
                    .child(
                        Label::new(sub.providers.join(", "))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(render_token_strip(&sub.tokens, sub.calls, None))
                    .into_any_element(),
            );
        }
    }

    page = page.child(settings_section(
        "usage-budget",
        t!("settings-tab-usage-budget"),
        Some(t!("settings-budget-about")),
        this.highlight_section.as_deref() == Some("usage-budget"),
        overview_rows,
        cx,
    ));

    // Section 2: Consumption Breakdown (Provider / Model / Origin / Daily + $ / Tokens)
    let dim_pills = h_flex().gap(px(4.)).items_center().children(
        [
            (BreakdownDimension::Provider, t!("settings-budget-dim-provider")),
            (BreakdownDimension::Model, t!("settings-budget-dim-model")),
            (BreakdownDimension::Origin, t!("settings-budget-dim-origin")),
            (BreakdownDimension::Daily, t!("settings-budget-dim-daily")),
        ]
        .into_iter()
        .enumerate()
        .map(|(idx, (dim, label))| {
            let active = this.budget_dimension == dim;
            Button::new(
                ElementId::Name(format!("budget-dim-{idx}").into()),
                label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.budget_dimension = dim;
                this.budget_breakdown_show_all = false;
                cx.notify();
            }))
        }),
    );

    let metric_pills = h_flex()
        .gap(px(4.))
        .items_center()
        .child(
            Button::new("budget-metric-cost", "$")
                .size(ButtonSize::Compact)
                .style(if this.budget_metric == BudgetMetricMode::Cost {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.budget_metric = BudgetMetricMode::Cost;
                    cx.notify();
                })),
        )
        .child(
            Button::new("budget-metric-tokens", t!("settings-budget-metric-tokens"))
                .size(ButtonSize::Compact)
                .style(if this.budget_metric == BudgetMetricMode::Tokens {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.budget_metric = BudgetMetricMode::Tokens;
                    cx.notify();
                })),
        );

    let breakdown_show_all = this.budget_breakdown_show_all;
    let breakdown_body = match this.budget_dimension {
        BreakdownDimension::Provider => render_breakdown_list(
            &snapshot.by_provider,
            this.budget_metric,
            breakdown_show_all,
            cx,
        ),
        BreakdownDimension::Model => render_breakdown_list(
            &snapshot.by_model,
            this.budget_metric,
            breakdown_show_all,
            cx,
        ),
        BreakdownDimension::Origin => render_breakdown_list(
            &snapshot.by_origin,
            this.budget_metric,
            breakdown_show_all,
            cx,
        ),
        BreakdownDimension::Daily => render_daily_bar_chart(
            &snapshot.daily,
            this.budget_metric,
            breakdown_show_all,
            cx,
        ),
    };

    page = page.child(settings_section(
        "usage-budget-breakdown",
        t!("settings-budget-breakdown-title"),
        None,
        false,
        vec![
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .flex_wrap()
                .child(dim_pills)
                .child(div().flex_1())
                .child(metric_pills)
                .into_any_element(),
            breakdown_body,
        ],
        cx,
    ));

    // Section 3: Rules & Policy controls (disabled while config is corrupt until reset)
    let config_corrupt = matches!(snapshot.config_state, BudgetConfigState::ConfigError(_));
    let active_cfg = this
        .budget_draft_config
        .clone()
        .or_else(|| snapshot.saved_config.clone())
        .unwrap_or_default();
    let has_rules = active_cfg.has_rules();

    let entity_track = cx.entity().clone();
    let entity_gate = cx.entity().clone();

    let warn_pills = h_flex().gap(px(4.)).items_center().flex_wrap().children(
        WARN_PRESETS.into_iter().enumerate().map(|(idx, pct)| {
            let selected = (active_cfg.warn_at - pct).abs() < 0.005;
            Button::new(
                ElementId::Name(format!("budget-warn-{idx}").into()),
                format!("{}%", (pct * 100.0).round() as u32),
            )
            .size(ButtonSize::Compact)
            .disabled(config_corrupt)
            .style(if selected {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mutate_budget_config(cx, |cfg| {
                    cfg.warn_at = pct;
                });
            }))
        }),
    );

    let tz_pills = h_flex().gap(px(4.)).items_center().flex_wrap().children(
        TIMEZONE_PRESETS
            .into_iter()
            .enumerate()
            .map(|(idx, (label, tz_val))| {
                let selected = active_cfg.timezone.as_deref() == tz_val;
                Button::new(
                    ElementId::Name(format!("budget-tz-{idx}").into()),
                    label,
                )
                .size(ButtonSize::Compact)
                .disabled(config_corrupt)
                .style(if selected {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.mutate_budget_config(cx, |cfg| {
                        cfg.timezone = tz_val.map(str::to_string);
                    });
                }))
            }),
    );

    let unpriced_pills = h_flex().gap(px(4.)).items_center().children(
        [
            (UnpricedPolicy::Warn, t!("settings-budget-unpriced-warn")),
            (UnpricedPolicy::Ignore, t!("settings-budget-unpriced-ignore")),
            (UnpricedPolicy::Block, t!("settings-budget-unpriced-block")),
        ]
        .into_iter()
        .enumerate()
        .map(|(idx, (policy, label))| {
            let selected = active_cfg.unpriced_models == policy;
            Button::new(
                ElementId::Name(format!("budget-unpriced-{idx}").into()),
                label,
            )
            .size(ButtonSize::Compact)
            .disabled(config_corrupt)
            .style(if selected {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mutate_budget_config(cx, |cfg| {
                    cfg.unpriced_models = policy;
                });
            }))
        }),
    );

    let global_rule_btn_label = if active_cfg.global.is_some() {
        t!("settings-budget-edit-global")
    } else {
        t!("settings-budget-add-global")
    };

    page = page.child(settings_section(
        "usage-budget-policy",
        t!("settings-budget-policy-title"),
        None,
        false,
        vec![
            settings_row(
                t!("settings-budget-track-usage"),
                t!("settings-budget-track-usage-desc"),
                Switch::new("budget-track-switch")
                    .checked(active_cfg.track_usage || (active_cfg.enabled && has_rules))
                    .disabled(config_corrupt)
                    .on_change(move |next, _, cx| {
                        let enabled_track = *next;
                        entity_track.update(cx, |this, cx| {
                            this.mutate_budget_config(cx, |cfg| {
                                cfg.track_usage = enabled_track;
                            });
                        });
                    })
                    .into_any_element(),
            ),
            settings_row(
                t!("settings-budget-enforce-gate"),
                if has_rules {
                    t!("settings-budget-enforce-gate-desc")
                } else {
                    t!("settings-budget-enforce-gate-need-rule")
                },
                Switch::new("budget-gate-switch")
                    .checked(active_cfg.enabled && has_rules)
                    .disabled(config_corrupt || !has_rules)
                    .on_change(move |next, _, cx| {
                        let enabled_gate = *next;
                        entity_gate.update(cx, |this, cx| {
                            this.mutate_budget_config(cx, |cfg| {
                                cfg.enabled = enabled_gate;
                            });
                        });
                    })
                    .into_any_element(),
            ),
            settings_row(
                t!("settings-budget-warn-at"),
                t!("settings-budget-warn-at-desc"),
                warn_pills.into_any_element(),
            ),
            settings_row(
                t!("settings-budget-timezone"),
                t!("settings-budget-timezone-desc"),
                tz_pills.into_any_element(),
            ),
            settings_row(
                t!("settings-budget-unpriced-policy"),
                t!("settings-budget-unpriced-policy-desc"),
                unpriced_pills.into_any_element(),
            ),
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .flex_wrap()
                .child(
                    Button::new("budget-global-rule-btn", global_rule_btn_label)
                        .size(ButtonSize::Compact)
                        .disabled(config_corrupt)
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_budget_rule_editor(None, window, cx);
                        })),
                )
                .child(
                    Button::new("budget-provider-rule-btn", t!("settings-budget-add-provider"))
                        .size(ButtonSize::Compact)
                        .disabled(config_corrupt)
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_budget_rule_editor(Some(String::new()), window, cx);
                        })),
                )
                .into_any_element(),
        ],
        cx,
    ));

    // Section 4: Invoice Calibration & Files
    let global_effective = snapshot
        .rule_cards
        .iter()
        .find(|c| c.scope_key == "global")
        .map(|c| c.effective_spend_usd)
        .unwrap_or(snapshot.period_cost_usd);
    let cfg_path_preview = snapshot.config_path.clone();
    let db_path_reveal = snapshot.db_path.clone();

    let mut cal_rows: Vec<AnyElement> = vec![
        settings_row(
            t!("settings-budget-calibration-sync"),
            t!("settings-budget-calibration-sync-desc"),
            Button::new("budget-open-sync-btn", t!("settings-budget-sync-invoice"))
                .size(ButtonSize::Compact)
                .disabled(!can_sync_invoice(&snapshot.config_state))
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_budget_sync_modal(None, global_effective, window, cx);
                }))
                .into_any_element(),
        ),
    ];

    if snapshot.recent_calibrations.is_empty() {
        cal_rows.push(
            Label::new(t!("settings-budget-calibrations-empty"))
                .size(LabelSize::XSmall)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else {
        for (idx, rec) in snapshot.recent_calibrations.iter().enumerate() {
            cal_rows.push(
                h_flex()
                    .id(ElementId::Name(format!("budget-cal-row-{idx}").into()))
                    .w_full()
                    .gap(px(8.))
                    .items_center()
                    .child(Badge::new(rec.scope_key.clone()).variant(BadgeVariant::Secondary))
                    .child(
                        Label::new(format_signed_usd(rec.delta_usd))
                            .size(LabelSize::Small)
                            .weight(FontWeight::MEDIUM),
                    )
                    .when_some(rec.note.clone(), |el, note| {
                        el.child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(note)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .truncate(),
                            ),
                        )
                    })
                    .when(rec.note.is_none(), |el| el.child(div().flex_1()))
                    .child(
                        Label::new(format_timestamp_short(rec.timestamp_ms))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                    .into_any_element(),
            );
        }
    }

    cal_rows.push(
        h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(
                Button::new("budget-preview-json", t!("settings-budget-preview-json"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file_preview(
                            SharedString::from("budget.json"),
                            cfg_path_preview.clone(),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("budget-reveal-db", t!("settings-budget-reveal-db"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(move |_, _, _| {
                        crate::platform::reveal_in_file_manager(&db_path_reveal);
                    }),
            )
            .into_any_element(),
    );

    page = page.child(settings_section(
        "usage-budget-calibration",
        t!("settings-budget-calibration-title"),
        None,
        false,
        cal_rows,
        cx,
    ));

    page.into_any_element()
}

fn field_box(
    label: String,
    input: Entity<TextInput>,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    v_flex()
        .w_full()
        .gap(px(4.))
        .child(Label::new(label).size(LabelSize::XSmall).color(Color::Muted))
        .child(
            div()
                .w_full()
                .min_h(ui_px(28., cx))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .child(input),
        )
        .into_any_element()
}

pub fn render_rule_editor_modal(
    editor: &BudgetRuleEditorState,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let title = if editor.is_provider_rule {
        t!("settings-budget-modal-provider-title")
    } else {
        t!("settings-budget-modal-global-title")
    };
    let entity_renew = cx.entity().clone();

    div()
        .id("budget-rule-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::black().opacity(0.45))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .w_full()
                .max_w(px(500.))
                .p(px(18.))
                .gap(px(12.))
                .rounded(px(12.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.elevated_surface_background)
                .shadow_lg()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .child(
                            Label::new(title)
                                .size(LabelSize::Default)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new(
                                "budget-rule-current-month",
                                t!("settings-budget-current-month"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let tz = this
                                    .current_budget_config()
                                    .and_then(|c| c.timezone);
                                let (start, end) =
                                    current_month_date_bounds(today_in_timezone(tz.as_deref()));
                                if let Some(ed) = &this.budget_rule_editor {
                                    ed.start_input.update(cx, |i, cx| i.set_text(start, cx));
                                    ed.end_input.update(cx, |i, cx| i.set_text(end, cx));
                                    cx.notify();
                                }
                            })),
                        ),
                )
                .when_some(editor.error.clone(), |el, err| {
                    el.child(Label::new(err).size(LabelSize::XSmall).color(Color::Error))
                })
                .when(editor.is_provider_rule, |el| {
                    el.child(field_box(
                        t!("settings-providers-field-id"),
                        editor.provider_input.clone(),
                        cx,
                    ))
                })
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .child(div().flex_1().child(field_box(
                            t!("settings-budget-field-start"),
                            editor.start_input.clone(),
                            cx,
                        )))
                        .child(div().flex_1().child(field_box(
                            t!("settings-budget-field-end"),
                            editor.end_input.clone(),
                            cx,
                        ))),
                )
                .child(field_box(
                    t!("settings-budget-field-limit"),
                    editor.limit_usd_input.clone(),
                    cx,
                ))
                .child(settings_row(
                    t!("settings-budget-field-autorenew"),
                    t!("settings-budget-field-autorenew-desc"),
                    Switch::new("budget-rule-autorenew-switch")
                        .checked(editor.auto_renew)
                        .on_change(move |next, _, cx| {
                            entity_renew.update(cx, |this, cx| {
                                if let Some(ed) = &mut this.budget_rule_editor {
                                    ed.auto_renew = *next;
                                    cx.notify();
                                }
                            });
                        })
                        .into_any_element(),
                ))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .child(div().flex_1().child(field_box(
                            t!("settings-budget-field-win-length"),
                            editor.window_length_input.clone(),
                            cx,
                        )))
                        .child(div().flex_1().child(field_box(
                            t!("settings-budget-field-win-limit"),
                            editor.window_limit_input.clone(),
                            cx,
                        ))),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(
                            Button::new("budget-rule-cancel", t!("settings-cancel"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.budget_rule_editor = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("budget-rule-save", t!("settings-save"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_budget_rule_editor(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_sync_modal(
    modal: &BudgetSyncModalState,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let scope_text = modal
        .scope_provider
        .clone()
        .unwrap_or_else(|| t!("settings-budget-scope-global"));
    let delta_preview = modal.parsed_actual_usd(cx).map(|actual| {
        let delta = actual - modal.current_effective_usd;
        t!(
            "settings-budget-sync-delta-preview",
            delta = format_signed_usd(delta)
        )
    });

    div()
        .id("budget-sync-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(gpui::black().opacity(0.45))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .w_full()
                .max_w(px(460.))
                .p(px(18.))
                .gap(px(12.))
                .rounded(px(12.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.elevated_surface_background)
                .shadow_lg()
                .child(
                    Label::new(t!("settings-budget-sync-title", scope = scope_text))
                        .size(LabelSize::Default)
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(
                    Label::new(t!(
                        "settings-budget-sync-current",
                        amount = format_usd(modal.current_effective_usd)
                    ))
                    .size(LabelSize::XSmall)
                    .color(Color::Muted),
                )
                .when_some(modal.error.clone(), |el, err| {
                    el.child(Label::new(err).size(LabelSize::XSmall).color(Color::Error))
                })
                .child(field_box(
                    t!("settings-budget-sync-actual-label"),
                    modal.actual_usd_input.clone(),
                    cx,
                ))
                .when_some(delta_preview, |el, preview| {
                    el.child(Label::new(preview).size(LabelSize::XSmall).color(Color::Accent))
                })
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(
                            Button::new("budget-sync-cancel", t!("settings-cancel"))
                                .size(ButtonSize::Compact)
                                .disabled(modal.running)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.budget_sync_modal = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new(
                                "budget-sync-apply",
                                if modal.running {
                                    t!("settings-budget-syncing")
                                } else {
                                    t!("settings-budget-sync-confirm")
                                },
                            )
                            .size(ButtonSize::Compact)
                            .disabled(modal.running)
                            .style(ButtonStyle::Tinted(TintColor::Accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_budget_sync_modal(cx);
                            })),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_tone_and_current_month_bounds_classify_accurately() {
        assert_eq!(progress_tone(0.5, 0.8), ProgressTone::Ok);
        assert_eq!(progress_tone(0.8, 0.8), ProgressTone::Warn);
        assert_eq!(progress_tone(0.95, 0.8), ProgressTone::Warn);
        assert_eq!(progress_tone(1.0, 0.8), ProgressTone::Exceeded);
        assert_eq!(progress_tone(1.3, 0.8), ProgressTone::Exceeded);

        let (start, end) =
            current_month_date_bounds(NaiveDate::from_ymd_opt(2026, 2, 14).unwrap());
        assert_eq!(start, "2026-02-01");
        assert_eq!(end, "2026-02-28");
        assert!(start <= end);

        let (leap_start, leap_end) =
            current_month_date_bounds(NaiveDate::from_ymd_opt(2028, 2, 10).unwrap());
        assert_eq!(leap_start, "2028-02-01");
        assert_eq!(leap_end, "2028-02-29");
    }

    #[test]
    fn sync_requires_gate_active_zero_window_exceeds_and_daily_table_is_newest_first() {
        use crate::pi_config::budget::BudgetConfig;
        assert!(!can_sync_invoice(&BudgetConfigState::Inactive));
        assert!(!can_sync_invoice(&BudgetConfigState::TrackingOnly(
            BudgetConfig::default()
        )));
        assert!(!can_sync_invoice(&BudgetConfigState::ConfigError(
            "bad".into()
        )));
        assert!(can_sync_invoice(&BudgetConfigState::GateActive(
            BudgetConfig::default()
        )));

        assert_eq!(window_utilization_percent(0.0, 0.0), 0.0);
        assert_eq!(window_utilization_percent(1.5, 0.0), 1.0);
        assert!((window_utilization_percent(15.0, 30.0) - 0.5).abs() < 1e-6);

        let daily: Vec<BreakdownRow> = (1..=20)
            .map(|d| BreakdownRow {
                key: format!("2026-12-{d:02}"),
                calls: 1,
                cost_usd: d as f64,
                tokens: TokenBreakdown::default(),
                share_cost: 0.05,
                share_tokens: 0.05,
            })
            .collect();
        let table = daily_table_rows(&daily);
        assert_eq!(table[0].key, "2026-12-20");
        assert_eq!(table[19].key, "2026-12-01");
        assert_eq!(visible_breakdown_count(20, false), 12);
        assert_eq!(visible_breakdown_count(20, true), 20);
    }
}
