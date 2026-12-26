# Pi Code Settings Center (P2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Phase P2 of the `pi-code` Settings Center — completing FinOps governance (`Usage & Budget` backed by `budget.json` + read-only `rusqlite` `budget.db` + `/budget sync`), multi-repo observability (`Projects` startup context & session/skill/MCP insights), and professional dual-track theme customization (`Appearance Color Studio` with 22+ Pie semantic tokens, live mini workspace preview, WCAG 2.1 contrast diagnostics, and `.pie-theme.json` cross-app interop), retiring the final two P2 placeholders across all 15 Settings tabs.

**Architecture:** Add three `MIT`/`Apache-2.0` crates (`rusqlite` 0.44 `bundled`, `chrono` 0.4, `chrono-tz` 0.10 — identical versions to sibling `pi-rs`) to `Cargo.toml`, then build two pure-Rust, GPUI-free analytical engines in `src/pi_config/{budget,project_insights}.rs` plus dual-track theme override / WCAG / `.pie-theme.json` support in `src/ui/theme.rs` & `src/settings.rs`. Mount their interactive dashboards inside `SettingsWindow` (`src/settings_ui/tabs/{usage_budget,projects,color_studio}.rs`), executing all SQLite queries, directory walks, git probes, and `pi -p --no-session "/budget sync ..."` runs strictly inside `cx.background_spawn` with monotonic `ConfigLoadSlot` generation guards.

**Tech Stack:** Rust 2024, GPUI `0.3.0`, `gpuicn` `0.18.0`, `rusqlite` `0.44` (`bundled`, strictly read-only), `chrono` `0.4`, `chrono-tz` `0.10`, `serde_json`, existing `pi_config::lock` (OS-locked `0o600` atomic writes), existing `pi::Installation::run_local_in`, `FilePreviewModal`, Fluent i18n (`en.ftl` + `zh-CN.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-26-settings-center-design.md` (§3.5 A/B/C, §4.2 P2, §4.11, §4.12, §5 P2, §6)

## Global Constraints

- **Permissive-license P2 dependencies only:** Add only `rusqlite = { version = "0.44", features = ["bundled"] }`, `chrono = { version = "0.4", default-features = false, features = ["clock", "std"] }`, and `chrono-tz = "0.10"` (all `MIT` / `Apache-2.0`, matching `about.toml` accepted licenses and sibling `pi-rs/Cargo.lock`).
- **Strictly read-only SQLite access to `budget.db`:** Open `<agent_dir>/budget.db` ONLY with `OpenFlags::SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` and `busy_timeout(Duration::from_millis(1000))`. `pi-code` MUST NEVER create, write, or migrate `budget.db`; invoice calibrations MUST delegate to `pi -p --no-session -- "/budget sync <usd> [--provider <id>]"` via `Installation::run_local_in`.
- **Fail-closed `budget.json` & exact `pi-plugin-budget` schema:** Match `pi-rs/plugins/features/pi-plugin-budget/src/{config,window,store}.rs` verbatim (`enabled`, `trackUsage`, `warnAt` in `(0.0, 1.0]`, `timezone`, `unpricedModels` `warn|ignore|block`, `global` / `providers.<id>` with `start`/`end` `YYYY-MM-DD`, `autoRenew`, `limitUsd >= 0`, optional `window.{length: "<N>h"|"d", limitUsd}`). Corrupt `budget.json` surfaces `ConfigError` with Reveal + explicit `Reset to Clean Tracking` (never silently overwritten on read).
- **Non-blocking GPUI main thread:** Every SQLite query, project context scan, git status probe, custom theme file I/O, and `/budget sync` CLI call runs inside `cx.background_spawn` with generation guards (`ConfigLoadSlot`). Never block `render()`.
- **Comment-preserving JSONC & Pie `.pie-theme.json` interop:** `active_custom_theme` and `theme_overrides` in `pi-code` `settings.json` use `settings::set` (preserving user comments/trailing commas); saved custom themes live in `<app_data_dir>/themes/<slug>.pie-theme.json` using Pie's exact `ExportedPieTheme` / `ThemeModeOverrides` camelCase keys and `#rrggbb` sRGB hex encoding.
- **Local Setup scope & `UpstreamJs` degradation:** `Usage & Budget` and `Projects` operate strictly on local setups (`settings_remote_fallback_banner` on remote SSH workspaces); `Usage & Budget` renders `settings_pi_rs_only_banner` on `PiFlavor::UpstreamJs`.
- **UI scaling discipline & bilingual parity:** Every `.h()`, `.min_h()`, `.max_h()`, `.text_size()`, `.line_height()`, `.size()` in `src/settings_ui/` uses `ui_px(..., cx)` (0 new scale-guard violations); every `t!("...")` literal exists in both `en.ftl` and `zh-CN.ftl` with zero duplicates (`cargo test -p pi-code i18n::tests`).
- **Windows console hiding & crate-scoped checks:** Every subprocess uses `platform::hide_console`; verify with `cargo test -p pi-code` and `cargo clippy -p pi-code --tests` (0 new warnings).

## Review Focus

1. **Corrupt `budget.json` fail-closed & absent/corrupt `budget.db` read-only safety** — Malformed `budget.json` reports `BudgetConfigState::ConfigError` without mutating disk until user explicitly clicks `Reset to Clean Tracking`; missing `budget.db` returns empty stats without creating a `.db` file, and corrupt `budget.db` surfaces `db_error` without panicking or blocking UI. *(Pinned in Task 1 & Task 2.)*
2. **Subscription/OAuth spend isolation, calibration delta matching & calendar-month `autoRenew`** — `spend_events.is_subscription = 1` rows MUST appear in `SubscriptionSummary` and MUST NEVER count toward paid `global` spend cap; `calibrations` match exact `(scope_key, cycle_start_ms)` (`"global"` / `"provider:<id>"`); calendar-month `autoRenew` rolls over cleanly across month lengths (e.g. Jan 31 → Feb 28/29) in the configured IANA timezone. *(Pinned in Task 1 & Task 2.)*
3. **Accurate `pi-rs` startup context discovery, linked-worktree shadowing & untrusted `.pi/` accounting** — `project_insights::analyze` honors `AGENTS.override.md > AGENTS.md > CLAUDE.md` precedence from global + ancestors, skips shadowed main-repo instructions inside a nested linked worktree, excludes untrusted `.pi/SYSTEM.md` / `.pi/APPEND_SYSTEM.md` / project skills while reporting their explicit `inactive_reason`, and estimates tokens via `bytes / 4`. *(Pinned in Task 3.)*
4. **Comment-preserving `theme_overrides` & lossless `.pie-theme.json` round-trip with WCAG 2.1 accuracy** — Writing `active_custom_theme` / `theme_overrides` leaves existing JSONC comments intact; importing/exporting `.pie-theme.json` round-trips all 22+ Pie semantic token keys (`#rrggbb`) without losing light or dark track values; `wcag_contrast_ratio` returns `21.0` for `#000000` vs `#ffffff` and flags `< 4.5:1` pairs and inverted light/dark background polarity. *(Pinned in Task 4.)*
5. **Zero leftover `*-placeholder` tabs/search entries & clean `UpstreamJs` / SSH fallbacks** — All 15 `SettingsTab` variants render live panels (`UsageBudget` & `Projects` replace `settings_placeholder_page`), `nav.rs` has zero `*-placeholder` section keys, `Usage & Budget` blocks writes on `UpstreamJs`, and `Projects` filters to local workspaces with a clear notice on SSH workspaces. *(Pinned in Task 5, Task 6 & Task 8.)*

---

## File Structure

- **Modify `Cargo.toml` & `Cargo.lock`**: Add `rusqlite` (`0.44`, `bundled`), `chrono` (`0.4`, `clock` + `std`), `chrono-tz` (`0.10`).
- **Modify `src/pi_config/mod.rs`**: Export `budget` and `project_insights`; include `budget.json` in `config_files(agent_dir)`.
- **Create `src/pi_config/budget.rs`**: `budget.json` schema/validator/atomic store, IANA timezone & `autoRenew` cycle resolver, strictly read-only `rusqlite` `budget.db` multi-dimension aggregator (`Provider` / `Model` / `Origin` / `Daily`), and `/budget sync` CLI calibration runner.
- **Create `src/pi_config/project_insights.rs`**: Multi-repo & single-repo startup context (`bytes / 4`), instruction file hierarchy (`AGENTS.md`/`CLAUDE.md`/`SYSTEM.md`/`APPEND_SYSTEM.md`), Skills XML catalog cost, session inventory, and MCP summary analyzer.
- **Modify `src/app_bridge.rs` & `src/hub.rs`**: Add `HubCommand::OpenSession { workspace: PathBuf, session_path: PathBuf }` so `Projects` session rows open directly in the main window.
- **Modify `src/ui/theme.rs` & `src/settings.rs`**: Dual-track `ThemeModeOverrides` / `ThemeOverrides` (22+ Pie semantic keys), custom theme persistence (`<app_data_dir>/themes/*.pie-theme.json`), `.pie-theme.json` import/export, WCAG 2.1 contrast & polarity diagnostics, and live overlay into `build_ui_theme` / `Theme::from_ui_theme_for_preset` / `settings::apply_theme_for`.
- **Create `src/settings_ui/tabs/usage_budget.rs`**: Full `Usage & Budget` FinOps console (range switcher, status pill, alerts, empty onboarding, Global & Provider progress cards with warn tick + pacing window + token strip, Subscription strip, 4-dimension breakdown with GPUI `Daily` bar chart, Rules/Policy controls & rule editor modal, Invoice Calibration modal + recent calibrations).
- **Create `src/settings_ui/tabs/projects.rs`**: Full `Projects` observability dashboard (project picker, multi-repo sub-repo drilldown chips, 4 KPI cards, Initialization Context stacked bar + live `ChatView` `ContextBudget` side-by-side + file preview/Inspector jump, Repositories Comparison, Sessions list with sort/open/preview, Skills inventory with filters & token cost, MCP summary chips).
- **Create `src/settings_ui/tabs/color_studio.rs` & Modify `src/settings_ui/tabs/appearance.rs`**: Dual-track Color Studio (Light/Dark track selector, live mini workspace preview, WCAG 2.1 diagnostic bar, Core 4 color editors + accent beads + 90ms debounced hex inputs, collapsible 22 Semantic Tokens, Save Custom Theme / Import / Export `.pie-theme.json` / Reset Track / Reset All).
- **Modify `src/settings_ui/tabs/mod.rs`, `src/settings_ui/nav.rs`, `src/settings_ui/mod.rs`**: Wire `UsageBudget`, `Projects`, `ColorStudio` async slots, modals, debounced color persistence, and final search index updates (zero `*-placeholder` keys remaining).
- **Modify `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`**: Complete bilingual Fluent strings for all P2 tabs and search entries.

---

### Task 1: Dependencies & `pi_config::budget` Part A — `budget.json` Store, Cycle/Timezone Engine & `/budget sync`

**Files:**
- Modify: `Cargo.toml`, `Cargo.lock`
- Modify: `src/pi_config/mod.rs`
- Create: `src/pi_config/budget.rs`

**Interfaces:**
- Consumes: `crate::pi_config::lock::{patch_json_file, read_json_value}`, `crate::pi::Installation`.
- Produces:
  - `pub enum UnpricedPolicy { Warn, Ignore, Block }`
  - `pub struct WindowDuration` (`parse`, `ms`, `Display`)
  - `pub struct WindowRule { pub length: WindowDuration, pub limit_usd: f64 }`
  - `pub struct BudgetRule { pub start: String, pub end: String, pub auto_renew: bool, pub limit_usd: f64, pub window: Option<WindowRule> }`
  - `pub struct BudgetConfig { pub enabled: bool, pub track_usage: bool, pub warn_at: f64, pub timezone: Option<String>, pub unpriced_models: UnpricedPolicy, pub global: Option<BudgetRule>, pub providers: BTreeMap<String, BudgetRule> }`
  - `pub enum BudgetConfigState { Inactive, TrackingOnly(BudgetConfig), GateActive(BudgetConfig), ConfigError(String) }`
  - `pub enum ResolvedCycle { Scheduled { starts_at_ms: i64, start_label: String }, Active(ActiveCycle), Expired { starts_at_ms: i64, ended_label: String } }`
  - `pub fn budget_config_file(agent_dir: &Path) -> PathBuf` & `pub fn budget_db_file(agent_dir: &Path) -> PathBuf`
  - `pub fn load_budget_config(agent_dir: &Path) -> BudgetConfigState`
  - `pub fn save_budget_config(agent_dir: &Path, config: &BudgetConfig) -> Result<BudgetConfig, String>`
  - `pub fn reset_budget_to_clean_tracking(agent_dir: &Path) -> Result<BudgetConfig, String>`
  - `pub fn resolve_rule_cycle(rule: &BudgetRule, timezone: Option<&str>, now_ms: i64) -> Result<ResolvedCycle, String>`
  - `pub fn sync_invoice_via_pi(installation: &Installation, provider: Option<&str>, actual_usd: f64) -> Result<String, String>`

- [ ] **Step 1: Add `rusqlite`, `chrono`, `chrono-tz` to `Cargo.toml` and write failing tests in `src/pi_config/budget.rs`**

1. `parses_validates_and_fails_closed_on_corrupt_budget_json` *(Review Focus #1)* — verifies missing `budget.json` → `Inactive`, valid tracking-only vs gate-active configs, invalid `warnAt` (`0.0` / `1.5`) or invalid timezone rejected on `save_budget_config`, corrupt JSON → `ConfigError` without altering disk, and `reset_budget_to_clean_tracking` writes clean `{ "enabled": false, "trackUsage": true, "warnAt": 0.8, "unpricedModels": "warn" }`.
2. `resolves_calendar_month_and_day_span_auto_renew_cycles_in_iana_timezone` *(Review Focus #2)* — verifies Jan 1–Jan 31 `autoRenew: true` rolls to Feb 1–Feb 28 (or 29 in leap year) and 14-day span rolls cleanly, plus sliding window `(now_ms - window_ms, now_ms)` clamped to `cycle.start_ms`.
3. `formats_budget_sync_command_for_global_and_provider_scopes` — verifies `format_budget_sync_command(None, 42.5)` == `"/budget sync 42.50"` and `format_budget_sync_command(Some("anthropic"), 18.25)` == `"/budget sync 18.25 --provider anthropic"`, rejecting negative/NaN/whitespace provider IDs.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::budget::`
Expected: FAIL.

- [ ] **Step 3: Implement `budget.json` config store, cycle resolver, and `/budget sync` runner in `src/pi_config/budget.rs` and export in `src/pi_config/mod.rs`**

Match `pi-plugin-budget/src/{config,window}.rs` camelCase JSON format, strip leading UTF-8 BOM on load, write atomically with `0o600` via `pi_config::lock`, and execute `/budget sync` via `installation.run_local_in(None, &["-p", "--no-session", "--", &cmd], Duration::from_secs(20))`. Add `("budget.json", agent_dir.join("budget.json"), true)` to `pi_config::config_files`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code pi_config::budget::`
Expected: PASS (3/3 tests).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock src/pi_config/mod.rs src/pi_config/budget.rs
git commit -m "feat(pi_config): add rusqlite/chrono deps and budget.json config & cycle engine"
```

---

### Task 2: `pi_config::budget` Part B — Strictly Read-Only `budget.db` SQLite Aggregator

**Files:**
- Modify: `src/pi_config/budget.rs`

**Interfaces:**
- Consumes: Task 1 types (`BudgetConfig`, `BudgetConfigState`, `ActiveCycle`, `resolve_rule_cycle`), `rusqlite::Connection`.
- Produces:
  - `pub enum BudgetTimeRange { CurrentCycle, Days7, Days30, All }`
  - `pub enum BreakdownDimension { Provider, Model, Origin, Daily }`
  - `pub struct TokenBreakdown { pub uncached_input: u64, pub cache_read: u64, pub cache_write: u64, pub output: u64, pub total: u64, pub cache_hit_pct: f64 }`
  - `pub struct RuleSpendCard { pub scope_key: String, pub label: String, pub provider_id: Option<String>, pub cycle_start_label: String, pub cycle_end_label: String, pub days_remaining: i64, pub raw_spend_usd: f64, pub calibration_delta_usd: f64, pub effective_spend_usd: f64, pub limit_usd: f64, pub percent: f64, pub warn_at: f64, pub window_length_label: Option<String>, pub window_spend_usd: Option<f64>, pub window_limit_usd: Option<f64>, pub tokens: TokenBreakdown, pub calls: u64, pub cycle_status: String }`
  - `pub struct SubscriptionSummary { pub calls: u64, pub tokens: TokenBreakdown, pub estimated_usd: f64, pub providers: Vec<String> }`
  - `pub struct BreakdownRow { pub key: String, pub calls: u64, pub cost_usd: f64, pub tokens: TokenBreakdown, pub share_cost: f64, pub share_tokens: f64 }`
  - `pub struct CalibrationRecord { pub timestamp_ms: i64, pub scope_key: String, pub delta_usd: f64, pub note: Option<String> }`
  - `pub struct BudgetDashboardSnapshot { pub config_state: BudgetConfigState, pub config_path: PathBuf, pub db_path: PathBuf, pub db_exists: bool, pub db_error: Option<String>, pub rule_cards: Vec<RuleSpendCard>, pub subscription: Option<SubscriptionSummary>, pub unpriced_calls: u64, pub by_provider: Vec<BreakdownRow>, pub by_model: Vec<BreakdownRow>, pub by_origin: Vec<BreakdownRow>, pub daily: Vec<BreakdownRow>, pub recent_calibrations: Vec<CalibrationRecord> }`
  - `pub fn load_dashboard(agent_dir: &Path, range: BudgetTimeRange, now_ms: i64) -> BudgetDashboardSnapshot`

- [ ] **Step 1: Write failing tests in `src/pi_config/budget.rs`**

1. `aggregates_paid_vs_subscription_calibrations_windows_and_daily_breakdown` *(Review Focus #2)* — builds a temporary SQLite `budget.db` matching `pi-plugin-budget/src/store.rs`'s exact `SCHEMA_SQL`, seeds paid API events (`is_subscription = 0`), subscription/OAuth events (`is_subscription = 1`), unpriced zero-cost events, and a `calibrations` row for `("global", cycle_start_ms)`, asserting:
   - Paid `global` card excludes `is_subscription = 1` spend, includes `calibration_delta_usd`, computes `cache_hit_pct` accurately, and tracks sliding pacing window spend;
   - `subscription` summary captures the `is_subscription = 1` calls separately;
   - `unpriced_calls` counts zero-cost non-empty token rows;
   - `by_provider`, `by_model`, `by_origin`, `daily`, and `recent_calibrations` populate accurately.
2. `handles_missing_and_corrupt_budget_db_strictly_read_only` *(Review Focus #1)* — verifies missing `budget.db` returns `db_exists == false`, `db_error == None`, and does NOT create `budget.db` on disk; corrupt bytes in `budget.db` return `db_error.is_some()` without mutating the file.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::budget::`
Expected: FAIL.

- [ ] **Step 3: Implement `load_dashboard` read-only SQLite aggregator in `src/pi_config/budget.rs`**

Open `budget.db` with `Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)` and `conn.busy_timeout(Duration::from_millis(1000))`. Compute all four breakdowns (`Provider`, `Model`, `Origin`, `Daily` formatted `YYYY-MM-DD` in configured timezone) and recent 5 calibrations in a single background read pass.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code pi_config::budget::`
Expected: PASS (all 5 `budget` tests).

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/budget.rs
git commit -m "feat(pi_config): add strictly read-only SQLite budget.db dashboard aggregator"
```

---

### Task 3: `pi_config::project_insights` & `HubCommand::OpenSession` — Multi-Repo Startup Context & Session/Skill/MCP Analyzer

**Files:**
- Create: `src/pi_config/project_insights.rs`
- Modify: `src/pi_config/mod.rs`
- Modify: `src/app_bridge.rs`
- Modify: `src/hub.rs`

**Interfaces:**
- Consumes: `crate::pi_config::{git_env, mcp, skills}`, `crate::sessions`, `crate::trust::{self, TrustState}`.
- Produces:
  - `HubCommand::OpenSession { workspace: PathBuf, session_path: PathBuf }` in `src/app_bridge.rs` + handler in `src/hub.rs`.
  - `pub enum ContextContributorKind { MemoryFile, SystemPrompt, SkillsCatalog }`
  - `pub struct ContextContributor { pub kind: ContextContributorKind, pub label: String, pub scope_label: String, pub path: Option<PathBuf>, pub bytes: u64, pub lines: usize, pub est_tokens: u64, pub active: bool, pub inactive_reason: Option<String> }`
  - `pub struct RepoInsightSummary { pub root: PathBuf, pub label: String, pub branch: Option<String>, pub dirty_files: usize, pub init_tokens: u64, pub instruction_files: usize, pub project_skills: usize }`
  - `pub struct SessionInsightRow { pub path: PathBuf, pub title: String, pub modified: SystemTime, pub size_bytes: u64, pub message_count: usize, pub is_worktree: bool }`
  - `pub struct ProjectInsightsSnapshot { pub project_root: PathBuf, pub focused_root: PathBuf, pub project_trust: TrustState, pub init_tokens_total: u64, pub memory_tokens: u64, pub system_tokens: u64, pub skills_catalog_tokens: u64, pub reference_window_tokens: u64, pub init_context_warn: bool, pub contributors: Vec<ContextContributor>, pub repos: Vec<RepoInsightSummary>, pub sessions: Vec<SessionInsightRow>, pub total_session_bytes: u64, pub total_messages: usize, pub recent_7d_sessions: usize, pub worktree_sessions: usize, pub skills: Vec<skills::SkillEntry>, pub model_visible_skills: usize, pub mcp_servers: Vec<mcp::McpServerEntry> }`
  - `pub fn estimate_tokens_bytes_div_4(bytes: u64) -> u64`
  - `pub fn analyze(agent_dir: &Path, project_root: &Path, focused_subrepo: Option<&Path>, git_exec: &str, launches: &[crate::pi::Launch]) -> ProjectInsightsSnapshot`

- [ ] **Step 1: Write failing tests in `src/pi_config/project_insights.rs`**

1. `estimates_startup_context_respects_agents_precedence_and_flags_untrusted_dot_pi` *(Review Focus #3)* — creates global `AGENTS.md`, ancestor `CLAUDE.md`, project `AGENTS.override.md` + `.pi/SYSTEM.md` + `.pi/skills/demo/SKILL.md`, asserting:
   - `AGENTS.override.md` takes precedence over `AGENTS.md`/`CLAUDE.md` in the same directory;
   - When untrusted (`TrustState::Asked`), `.pi/SYSTEM.md` is listed with `active == false` and `inactive_reason.is_some()` and excluded from `init_tokens_total`;
   - After trusting, `.pi/SYSTEM.md` and `demo` skill catalog XML contribute `bytes / 4` tokens accurately;
   - `init_context_warn` becomes `true` when `init_tokens_total > 12_000`.
2. `discovers_subrepos_and_skips_shadowed_main_context_in_nested_worktree` *(Review Focus #3)* — creates a multi-repo parent folder containing two sub-repos (`repo-a`, `repo-b`) plus a fixture verifying `analyze` computes per-repo summaries and session stats (`size_bytes`, `message_count`, `recent_7d_sessions`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::project_insights::`
Expected: FAIL.

- [ ] **Step 3: Implement `src/pi_config/project_insights.rs`, export in `src/pi_config/mod.rs`, and wire `HubCommand::OpenSession`**

Match `pi-rs/domains/coding/src/prompt/resources.rs` candidate order (`AGENTS.override.md`, `AGENTS.md`, `AGENTS.MD`, `CLAUDE.md`, `CLAUDE.MD`), linked-worktree parent shadowing check, `SYSTEM.md` / `APPEND_SYSTEM.md` trust gating, and `bytes / 4` token estimator. Reuse `pi_config::git_env::discover_repos` (with `platform::hide_console` for `git status --porcelain`), `pi_config::skills::load_skills`, `pi_config::mcp::load_disk`, and `sessions::files_in`. Wire `HubCommand::OpenSession { workspace, session_path }` in `src/hub.rs` to open the session and focus the main window.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- pi_config::project_insights:: app_bridge::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/mod.rs src/pi_config/project_insights.rs src/app_bridge.rs src/hub.rs
git commit -m "feat(pi_config): add project startup context insights engine and HubCommand::OpenSession"
```

---

### Task 4: Dual-Track Theme Overrides, WCAG 2.1 Contrast & `.pie-theme.json` Interop (`src/ui/theme.rs`, `src/settings.rs`)

**Files:**
- Modify: `src/ui/theme.rs`
- Modify: `src/settings.rs`

**Interfaces:**
- Consumes: `crate::settings::Settings`, `crate::sessions::app_data_directory`, `gpuicn::UiTheme`.
- Produces:
  - In `src/ui/theme.rs`:
    - `pub struct ThemeModeOverrides` (26 optional `#rrggbb` fields serialized in exact Pie camelCase: `background`, `surface`, `accent`, `foreground`, `userBubble`, `diffAdded`, `diffRemoved`, `mdHeading`, `mdLink`, `mdCode`, `mdCodeBg`, `mdQuote`, `mdQuoteBorder`, `mdHr`, `mdListBullet`, `syntaxKeyword`, `syntaxType`, `syntaxString`, `syntaxNumber`, `syntaxComment`, `syntaxFunction`, `syntaxAttribute`, `syntaxVariable`, `terminalBackground`, `terminalForeground`, `terminalCursor`)
    - `pub struct ThemeOverrides { pub light: ThemeModeOverrides, pub dark: ThemeModeOverrides }`
    - `pub struct ExportedPieTheme { pub name: String, pub light: ThemeModeOverrides, pub dark: ThemeModeOverrides }`
    - `pub struct ResolvedStudioPalette` (resolved concrete `u32` RGB values for all 26 slots for a given preset + custom theme + overrides + track)
    - `pub struct WcagDiagnostic { pub fg_bg_ratio: f64, pub accent_bg_ratio: f64, pub fg_passes_aa: bool, pub accent_passes_aa: bool, pub polarity_inverted: bool }`
    - `pub fn parse_hex_rgb(raw: &str) -> Option<u32>` & `pub fn format_hex_rgb(rgb: u32) -> String`
    - `pub fn wcag_contrast_ratio(fg: u32, bg: u32) -> f64`
    - `pub fn diagnose_palette_accessibility(palette: &ResolvedStudioPalette, is_dark_track: bool) -> WcagDiagnostic`
    - `pub fn resolve_studio_palette(preset: &str, custom: Option<&ExportedPieTheme>, overrides: &ThemeOverrides, dark: bool) -> ResolvedStudioPalette`
    - `pub fn build_ui_theme_with_overrides(preset: &str, custom: Option<&ExportedPieTheme>, overrides: &ThemeOverrides, dark: bool) -> UiTheme`
    - `pub fn install_ui_theme_with_overrides(cx: &mut App, preset: &str, custom: Option<&ExportedPieTheme>, overrides: &ThemeOverrides, dark: bool, name: SharedString, ui_theme: UiTheme)`
    - Custom theme file CRUD in `<app_data_dir>/themes/`: `themes_directory()`, `list_custom_themes()`, `load_custom_theme(slug)`, `save_custom_theme(slug, &ExportedPieTheme)`, `delete_custom_theme(slug)`, `slugify_theme_name(name)`.
  - In `src/settings.rs`:
    - `pub active_custom_theme: Option<String>` and `pub theme_overrides: ui_theme::ThemeOverrides` on `Settings`, parsed cleanly with invalid hex entries ignored per-field without rejecting the whole file, applied automatically in `apply_theme_for`.

- [ ] **Step 1: Write failing tests in `src/ui/theme.rs` and `src/settings.rs`**

1. `ui::theme::tests::wcag_contrast_and_polarity_diagnostics_match_spec` *(Review Focus #4)* — verifies `wcag_contrast_ratio(0x000000, 0xFFFFFF)` is within `0.01` of `21.0`, identical colors return `1.0`, low-contrast text `< 4.5` sets `fg_passes_aa == false`, and a bright background (`#FFFFFF`) on the dark track sets `polarity_inverted == true`.
2. `ui::theme::tests::exported_pie_theme_round_trips_all_26_camel_case_tokens_and_overrides_apply` *(Review Focus #4)* — serializes `ExportedPieTheme`, asserts exact Pie camelCase keys (`userBubble`, `diffAdded`, `mdHeading`, `syntaxKeyword`, `terminalCursor`, etc.), deserializes back losslessly, and verifies `resolve_studio_palette` overlays custom theme + `theme_overrides` onto a base preset.
3. `settings::tests::active_custom_theme_and_theme_overrides_preserve_jsonc_comments` *(Review Focus #4)* — parses & patches `active_custom_theme` and `theme_overrides` via `set_top_level_value`, proving existing JSONC comments and trailing commas survive byte-for-byte.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- wcag_contrast_and_polarity exported_pie_theme_round_trips active_custom_theme_and_theme_overrides`
Expected: FAIL.

- [ ] **Step 3: Implement dual-track overrides, WCAG calculator, `.pie-theme.json` storage in `src/ui/theme.rs`, and JSONC wiring in `src/settings.rs`**

Derive `build_ui_theme_with_overrides` from the resolved `PieModeSpec` + overrides so `gpuicn::UiTheme`, `ThemeColors`, `MarkdownColors`, `SyntaxColors`, and terminal palette all reflect custom colors consistently across both main and Settings windows. Keep `build_ui_theme` delegating cleanly for zero P0 regression.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- ui::theme::tests settings::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/ui/theme.rs src/settings.rs
git commit -m "feat(theme): add dual-track overrides, WCAG 2.1 diagnostics, and .pie-theme.json interop"
```

---

### Task 5: `Usage & Budget` Tab (`src/settings_ui/tabs/usage_budget.rs`)

**Files:**
- Create: `src/settings_ui/tabs/usage_budget.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::pi_config::budget::*`, `settings_pi_rs_only_banner`, `FilePreviewModal`, `ConfigLoadSlot`.
- Produces:
  - `tabs::usage_budget::render(this, window, cx) -> AnyElement` (section id `"usage-budget"`):
    - `UpstreamJs` downgrade banner;
    - Range switcher (`Current Cycle` / `7d` / `30d` / `All`), status pill (`Inactive` / `Tracking Only` / `Gate Active` / `Config Error`), `Refresh` button;
    - Conditional banners (`budget.json` error + Reveal + `Reset to Clean Tracking`, `budget.db` error, unpriced calls warning);
    - Onboarding empty state (`Set Monthly Budget…` / `Enable Tracking Only`);
    - Global & per-Provider rule cards (cycle dates, remaining days, USD spent / limit / %, 3-color progress bar with warn threshold tick, sliding pacing window bar, token breakdown strip + cache hit %, calibration delta, calls) + `Subscription / OAuth` strip;
    - `Consumption Breakdown` (`Provider` / `Model` / `Origin` / `Daily` + `$` / `Tokens` toggle) with proportion bars and GPUI `Daily` bar chart;
    - Policy & Rules controls (`trackUsage`, `enabled` disabled when `!has_rules()`, warn threshold 50%–95%, timezone selector, `unpricedModels` Warn/Ignore/Block, Add/Edit Rule modal with `Current Month` button);
    - `Invoice Calibration` (`Sync to Invoice…` modal with delta preview running `/budget sync`, recent 5 calibrations list, `Preview budget.json`, `Reveal budget.db`).
  - `tabs::usage_budget::progress_tone(percent: f64, warn_at: f64) -> ProgressTone` (`Ok` / `Warn` / `Exceeded`).

- [ ] **Step 1: Write failing test in `src/settings_ui/tabs/usage_budget.rs`**

1. `usage_budget::tests::progress_tone_and_current_month_bounds_classify_accurately` — asserts `progress_tone(0.5, 0.8) == Ok`, `progress_tone(0.8, 0.8) == Warn`, `progress_tone(1.0, 0.8) == Exceeded`, and `current_month_date_bounds` formats valid `YYYY-MM-DD` start/end dates with `start <= end`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code settings_ui::tabs::usage_budget::`
Expected: FAIL.

- [ ] **Step 3: Implement `tabs/usage_budget.rs`, wire async slot & modals in `SettingsWindow`, dispatch in `tabs/mod.rs`, and add `.ftl` keys**

All `load_dashboard`, `save_budget_config`, `reset_budget_to_clean_tracking`, and `sync_invoice_via_pi` calls run inside `cx.background_spawn`. Keep `ui_px(..., cx)` on every `.h()`, `.min_h()`, `.max_h()`, `.size()`, `.text_size()`, `.line_height()`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::usage_budget pi_config::budget i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/usage_budget.rs src/settings_ui/tabs/mod.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Usage & Budget FinOps dashboard tab"
```

---

### Task 6: `Projects` Tab (`src/settings_ui/tabs/projects.rs`)

**Files:**
- Create: `src/settings_ui/tabs/projects.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::pi_config::project_insights::*`, `HubCommand::OpenSession`, `HubCommand::OpenFileInInspector`, `FilePreviewModal`, `settings_untrusted_project_banner`, `ConfigLoadSlot`.
- Produces:
  - `tabs::projects::render(this, window, cx) -> AnyElement` (section id `"projects-insights"`):
    - Local project selector + multi-repo sub-repo drilldown chips (`Whole Folder (N)` + per-repo branch chips);
    - 4 KPI cards (`Init Context`, `Sessions`, `Skills`, `Project Trust` / `Repositories`);
    - Section 1: `Initialization Context` stacked bar (`Memory` / `System` / `Skills Catalog`), side-by-side live `ChatView` `ContextBudget` when active on that project, untrusted `Trust Folder` banner, and contributor rows with `FilePreviewModal` & Inspector open;
    - Section 2: `Repositories Comparison` (shown when `repos.len() > 1`) with click-to-drilldown;
    - Section 3: `Sessions` summary strip + `Recent`/`Largest` sort + `Open` (`HubCommand::OpenSession`) + `.jsonl` preview;
    - Section 4: `Skills` inventory (`All` / `Project` / `Global` / `Model-Visible` / `Issues` filter + search + per-skill startup tokens);
    - Section 5: `MCP` chips linking to `mcp.json` preview or `SettingsTab::Mcp`.
  - `tabs::projects::sort_sessions` & `tabs::projects::filter_project_skills`.

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/projects.rs`**

1. `projects::tests::sorts_sessions_by_recent_or_largest_and_filters_skills_by_issues` — verifies `ProjectSessionSort::Largest` orders by `size_bytes` descending while `Recent` orders by `modified` descending, and `ProjectSkillFilter::Issues` selects shadowed, untrusted, or diagnostic-bearing skills while `ModelVisible` excludes `manual_only`/`shadowed`/`untrusted`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code settings_ui::tabs::projects::`
Expected: FAIL.

- [ ] **Step 3: Implement `tabs/projects.rs`, wire async `projects_slot` in `SettingsWindow`, dispatch in `tabs/mod.rs`, and add `.ftl` keys**

Run `project_insights::analyze` strictly inside `cx.background_spawn` whenever the selected project, focused sub-repo, or local setup changes. Keep `ui_px(..., cx)` on all scaled heights/sizes.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::projects pi_config::project_insights i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/projects.rs src/settings_ui/tabs/mod.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Projects multi-repo context insights tab"
```

---

### Task 7: `Appearance` Dual-Track Color Studio (`src/settings_ui/tabs/color_studio.rs` & `tabs/appearance.rs`)

**Files:**
- Create: `src/settings_ui/tabs/color_studio.rs`
- Modify: `src/settings_ui/tabs/appearance.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::ui::theme::{ThemeModeOverrides, ThemeOverrides, ExportedPieTheme, ResolvedStudioPalette, diagnose_palette_accessibility, resolve_studio_palette, list_custom_themes, load_custom_theme, save_custom_theme, delete_custom_theme}`, `cx.prompt_for_paths`, `cx.prompt_for_new_path`.
- Produces:
  - `tabs::color_studio::render(this, cx) -> AnyElement` (section id `"appearance-color-studio"`):
    - Light / Dark track switcher (independent of current OS appearance);
    - Live **Mini Workspace Preview** (sidebar, bubbles, Markdown heading/link/code, syntax-highlighted code lines, diff +/- lines using `ResolvedStudioPalette`);
    - Real-time **WCAG 2.1 Contrast Diagnostics** banner (`fg:bg` ratio, `accent:bg` ratio, polarity check);
    - Core 4 color editors (`accent`, `background`, `surface`, `foreground` + curated accent color beads + hex inputs with 90ms debounced `settings::set`);
    - Collapsible **22 Semantic Tokens** grouped cleanly (Chat & Diff, Markdown, Syntax, Terminal);
    - Custom Theme actions: saved custom themes gallery (apply / delete), `Save as Custom Theme…` inline form, `Import .pie-theme.json…`, `Export .pie-theme.json…`, `Reset Track`, and `Reset All`.

- [ ] **Step 1: Write failing test in `src/settings_ui/tabs/color_studio.rs`**

1. `color_studio::tests::token_catalog_covers_all_26_pie_fields_and_normalizes_hex_inputs` — asserts all 26 semantic token slots are cataloged with unique keys, `#abc` / `3b9eff` / `#3B9EFF` normalize cleanly to `#rrggbb`, and invalid hex strings are rejected without corrupting `theme_overrides`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code settings_ui::tabs::color_studio::`
Expected: FAIL.

- [ ] **Step 3: Implement `tabs/color_studio.rs`, embed into `tabs/appearance.rs`, wire debounced hex inputs & import/export in `SettingsWindow`, and add `.ftl` keys**

Debounce hex edits by 90ms in `cx.spawn` with generation cancellation so typing never spams disk writes while still keeping the live mini preview responsive. Ensure `settings::apply_theme_for` refreshes both windows immediately when overrides or custom themes change.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::color_studio settings_ui::tabs::appearance ui::theme::tests i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/color_studio.rs src/settings_ui/tabs/appearance.rs src/settings_ui/tabs/mod.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Appearance Dual-Track Color Studio and .pie-theme.json interop"
```

---

### Task 8: P2 Search Index Completion, Bilingual Audit, Clippy, Scale Guard & Regression Verification

**Files:**
- Modify: `src/settings_ui/nav.rs`, `assets/languages/en.ftl`, `assets/languages/zh-CN.ftl` (and any clippy/scale cleanups across P2 files)

**Interfaces:**
- Consumes: Tasks 1–7 deliverables.
- Produces: zero `*-placeholder` search keys across ALL 15 tabs, green full `pi-code` unit test suite, zero new clippy warnings, zero scale-test violations in `src/settings_ui/`.

- [ ] **Step 1: Write failing test in `src/settings_ui/nav.rs`**

1. `nav::tests::all_15_tabs_have_live_section_keys_with_zero_placeholders` *(Review Focus #5)* — asserts NO entry in `search_catalog()` across ALL 15 tabs ends with `-placeholder`, and queries `"budget"`, `"wcag"`, `"pie-theme"`, `"agents.md"`, and `"预算"` return their exact P2 sections (`usage-budget`, `appearance-color-studio`, `projects-insights`).

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code all_15_tabs_have_live_section_keys_with_zero_placeholders`
Expected: FAIL.

- [ ] **Step 3: Update `src/settings_ui/nav.rs` and `.ftl` search entries, then run full verification suite**

Update `usage-placeholder` → `usage-budget`, `projects-placeholder` → `projects-insights`, add `appearance-color-studio` entry, and remove unused P2 placeholder code/strings cleanly.

- [ ] **Step 4: Verify full `pi-code` test suite, scale guard, and clippy**

Run:
```bash
cargo test -p pi-code -- --skip every_height_and_text_size_scales_or_says_why_not --test-threads=2
cargo test -p pi-code -- every_height_and_text_size_scales_or_says_why_not --nocapture
cargo clippy -p pi-code --tests
```
Expected: 0 test failures, 0 violations in `src/settings_ui/`, 0 new clippy warnings.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/nav.rs src/settings_ui/components.rs src/settings_ui/tabs/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "chore(settings): finalize P2 search keys, clippy, and bilingual audit"
```
