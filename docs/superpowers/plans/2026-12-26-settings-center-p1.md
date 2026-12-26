# Pi Code Settings Center (P1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Phase P1 of the `pi-code` Settings Center — completing the extension and model ecosystem (`Features`, `MCP`, `Skills`, `Plugins & Packages` Pi Native & JS Packages tracks, and `Providers` Custom Providers `models.json`) with zero new Cargo dependencies, full `pi-rs` schema/lock/CLI alignment, graceful `UpstreamJs` degradation, and 100% `en` + `zh-CN` Fluent parity.

**Architecture:** Extend `src/pi_config/lock.rs` (custom lock paths, UTF-8 BOM stripping, top-level JSON Array/Object patching) and `src/pi.rs` (project-`cwd` timeout-enforced & cancellable local CLI execution), then build five pure-Rust, GPUI-free data modules in `src/pi_config/{features,mcp,skills,plugins,providers}.rs`. Mount their interactive consoles inside the existing standalone `SettingsWindow` (`src/settings_ui/tabs/{features,mcp,skills,plugins,providers}.rs`) and update `src/settings_ui/nav.rs` search targets, running all disk/CLI/HTTP operations inside `cx.background_spawn` with monotonic `ConfigLoadSlot` generation guards.

**Tech Stack:** Rust 2024, GPUI `0.3.0`, `gpuicn` `0.18.0`, `serde_json`, `pi_config::lock` (OS `flock` / Win32 `LockFile`), `platform::move_to_trash`, `cx.prompt_for_paths`, `curl` CLI (`--max-time` + `platform::hide_console`), Fluent i18n (`en.ftl` + `zh-CN.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-26-settings-center-design.md` (§3.3, §3.4, §3.5 B, §3.6, §4.5–§4.8, §4.10, §5 P1, §6)

## Global Constraints

- **Zero new Cargo dependencies in P1:** `Cargo.toml`, `Cargo.lock`, and `about.toml` MUST remain untouched (HTTP probes for npm gallery search and Custom Provider `Load Models` use `curl` with `--max-time` and `platform::hide_console`, matching `src/pi_updates.rs`).
- **Local Setup scope & SSH coordination:** All new `pi_config` disk reads/writes operate strictly on local setups (`!remote_path::is_remote`). Remote SSH workspaces continue to display `settings_remote_fallback_banner`; inside `Providers` (whose `ProviderAuthController` supports both local and SSH setups), `Custom Providers (models.json)` MUST bind to `ProviderAuthController::setup()` rather than `SettingsWindow.selected_setup`, showing a local-only notice whenever an SSH setup is selected in `Providers`.
- **Non-blocking GPUI main thread & bounded subprocesses:** Every disk scan, OS-locked JSON read/write, `pi` CLI invocation, and `curl` request MUST run inside `cx.background_spawn` with monotonic generation guards (`ConfigLoadSlot`). Local `pi` CLI invocations MUST set explicit `.current_dir(project)` for project-scoped commands, drain pipes concurrently, enforce hard timeouts (or support explicit `CancellableChild` abort for `pi mcp login`), and never spawn inside `render()`.
- **Credential & secret safety:** Never read/write `<agent_dir>/auth.json`. For `<agent_dir>/models.json`, plaintext `apiKey` values MUST be write-only (masked fingerprint in UI; blank edit preserves stored secret) while `$ENV_VAR` and `!command` references display verbatim.
- **Exact `pi-rs` schema, lock & lossless patching contracts:**
  - Strip leading UTF-8 BOM (`\u{feff}`) on every JSON read in `pi_config::lock`.
  - Lock `<dir>/.mcp.json.lock` (leading dot, matching `pi-plugin-mcp`) when writing `mcp.json`, preserve `"version": 1` / `"autoEnableCodemode"`, enforce `[A-Za-z0-9_-]+` + `-`/`_` namespace uniqueness, and support `<project>/.pi/mcp.json` policy-only overrides (`enabled` / `exposure` / `toolExposure`) without writing transport-less non-override entries.
  - Support BOTH top-level JSON Array `[...]` and `{ "$schema": ..., "workspaces": [...] }` roots in `<agent_dir>/workspaces.json` (matching `pi-coding` `disk_bridge.rs`).
  - Comply strictly with `pi-plugin-models` `#[serde(deny_unknown_fields)]` and `garde` `optional_non_blank` / `range(min = 1)` rules on `models.json`: emit only valid camelCase schema fields (`$schema`, `providers.<id>.{name,baseUrl,apiKey,api,oauth,headers,compat,authHeader,models,modelOverrides}` and `models[].{type,output,id,name,api,baseUrl,reasoning,thinkingLevelMap,input,inputLimits,promptCache,samplingParamsByThinkingLevel,cost,contextWindow,maxTokens,samplingParams,headers,compat}`), omit empty optional strings instead of writing `""`, reject `contextWindow == 0`, and preserve all unexposed valid schema fields.
- **UI scaling discipline:** Every `.h(...)`, `.min_h(...)`, `.max_h(...)`, `.text_size(...)`, `.line_height(...)`, `.size(...)` in `src/settings_ui/` MUST use `ui_px(..., cx)` (or `.h_full()` / `.min_h_0()` / `.size_full()`), adding zero violations to `ui::scale::tests::every_height_and_text_size_scales_or_says_why_not`.
- **Bilingual Fluent coverage:** Every `t!("...")` call MUST use a string literal (or `fn() -> String` wrapper in static tables) present in BOTH `assets/languages/en.ftl` and `assets/languages/zh-CN.ftl` with zero duplicates (`cargo test -p pi-code i18n::tests`).
- **Windows console hiding:** Every `std::process::Command` spawn MUST call `crate::platform::hide_console(&mut cmd)`.
- **Crate-scoped verification:** Run `cargo test -p pi-code` and `cargo clippy -p pi-code --tests` (0 new warnings).

## Review Focus

1. **Untrusted project write refusal & Trust-then-Reload (`Features`, `MCP`, `Skills`, `Plugins`)** — Attempting to write `<project>/.pi/{settings,mcp}.json`, create/import project skills, or run `pi plugin install --local` while `trust::evaluate` is `Asked`/`Untrusted` returns an explicit error without creating or mutating `.pi/` files; clicking `Trust Project` persists to `trust.json` and reloads the active P1 tab. *(Pinned in Task 1, Task 2 & Task 3.)*
2. **Active `workspaces.json` (both top-level Array and `$schema` Object forms) & UTF-8 BOM tolerance** — When `workspace_preset_name` is active, `features::load_effective` resolves `Built-in < Global < Workspace` and skips `.pi/settings.json`; saving a Workspace feature override works on both `[...]` and `{ "$schema": ..., "workspaces": [...] }` roots (including `\u{feff}` BOM-prefixed files) while preserving sibling presets and `$schema`. *(Pinned in Task 1.)*
3. **`.mcp.json.lock` coordination, policy-only project overrides, partial-failure `pi mcp list --json` & symlink-safe Skill Trash** — `pi_config::mcp` locks `<dir>/.mcp.json.lock` (leading dot), merges `<project>/.pi/mcp.json` policy-only overrides onto global transports (pruning empty overrides on re-enable instead of writing invalid transport-less entries), enforces local CLI timeout + project `cwd`, and merges partial-failure JSON; `pi_config::skills` skips direct non-`SKILL.md` files at `.agents/skills` roots (unlike `.pi/skills`) and refuses trashing symlinks or paths outside managed roots. *(Pinned in Task 2 & Task 3.)*
4. **Strict `models.json` `deny_unknown_fields` / `garde` compliance & write-only secret preservation** — Editing a Custom Provider's `baseUrl` or models while leaving the masked API key blank preserves the stored plaintext `apiKey` and all unexposed schema keys (`compat`, `headers`, `oauth`, `authHeader`, `modelOverrides`, `samplingParams`, `thinkingLevelMap`, `cost`, `inputLimits`), omits blank optional strings (e.g. keyless local Ollama) rather than writing `""`, maps `accepts_images` to `input: ["text", "image"]` without leaking non-schema keys (`isLocal`, `acceptsImages`), and only emits `pi-rs`-supported canonical `api` strings across all 14 presets. *(Pinned in Task 5.)*
5. **Dual-runtime `PiFlavor::UpstreamJs` degradation, object-form `packages` preservation & SSH `Providers` setup sync** — `Features`, `MCP`, and `Pi Native Plugins` display non-destructive `pi-rs`-only banners on `UpstreamJs`; modifying `settings.json["packages"]` preserves `{ "source": "...", "autoload": false, ... }` objects intact; selecting an SSH setup inside `Providers` disables `Custom Providers (models.json)` editing instead of silently mutating a different local setup's `models.json`. *(Pinned in Task 4, Task 6 & Task 8.)*

---

## File Structure

- **Modify `src/pi_config/lock.rs`**: Strip leading `\u{feff}` UTF-8 BOM on reads; add `read_json_value`, `patch_json_file_with_lock(path, lock_path, mutate)`, and `patch_json_value_file(path, lock_path, default_fn, mutate)` supporting both Object and Array JSON roots and custom lock paths (`.mcp.json.lock`).
- **Modify `src/pi.rs`**: Add `Installation::run_local_in(&self, cwd: Option<&Path>, arguments: &[&str], timeout: Duration) -> Result<place::Output, String>` (concurrent stdout/stderr pipe drain + deadline kill + `.current_dir` + `hide_console`) and `CancellableChild` / `Installation::spawn_cancellable_in` for cancellable `pi mcp login`.
- **Create `src/pi_config/features.rs`**: 7 first-party `pi-rs` feature flags (`skills`, `promptTemplates`, `sessionTransfer`, `memory`, `subagents`, `schedule`, `hashline`), `FeatureScope`, `FeatureSource`, `EffectiveFeature`, Global / Trusted Project / active `workspaces.json` (Array & Object roots) loader & atomic writer.
- **Create `src/pi_config/mcp.rs`**: `.mcp.json.lock`-coordinated `mcp.json` parser + CRUD (stdio & Streamable HTTP, `version: 1`, server name & `-`/`_` namespace collision check, policy-only project overrides), `pi mcp list --json` live merger, timeout-bounded `probe_live`, and cancellable `pi mcp login` / `logout` runners.
- **Create `src/pi_config/skills.rs`**: `enableSkillCommands` toggle, cycle-safe multi-source `SKILL.md` discovery (honoring `.pi/skills` direct `.md` vs `.agents/skills` subdirectory-only root rule), YAML frontmatter parser + diagnostics, shadowed-name detection, `slugify_skill_name`, create / import / symlink-safe trash helpers.
- **Create `src/pi_config/plugins.rs`**: Pi Native Plugins (`pi plugin list/install/sync/remove` via `run_local_in`, trust-gated local scope) + Pi JS Packages (`settings.json["packages"]` reader/writer preserving object entries + `pi install/remove` + npm `pi-package` gallery search).
- **Create `src/pi_config/providers.rs`**: `<agent_dir>/models.json` Custom Providers CRUD strictly conforming to `pi-plugin-models` `deny_unknown_fields` & `garde` rules, 14 built-in presets with verified `pi-rs` `api` strings, write-only API key fingerprinting, and `Load Models` HTTP discovery (`/models` + Ollama `/api/tags`).
- **Modify `src/pi_config/mod.rs`**: Export `features`, `mcp`, `skills`, `plugins`, `providers` modules and `workspaces_file(agent_dir)`.
- **Modify `src/app_bridge.rs`, `src/chat.rs`, `src/hub.rs`**: Add `HubCommand::NotifyProvidersChanged(SetupKey)` and `ChatView::refresh_available_models(&mut self, cx)` so Custom Provider edits immediately refresh model pickers in open sessions.
- **Modify `src/settings_ui/components.rs` & `src/settings_ui/nav.rs`**: Add `settings_untrusted_project_banner` and `settings_pi_rs_only_banner`; update P1 `SEARCH_ENTRIES` `section_key`s from `*-placeholder` to live P1 section IDs and add entries for Custom Providers, Pi Native Plugins, and Pi JS Packages.
- **Create `src/settings_ui/tabs/features.rs`**: Complete `Features` tab with scope switcher, override indicators, reset/inherit, untrusted banner, reload banner, and `UpstreamJs` downgrade card.
- **Create `src/settings_ui/tabs/mcp.rs`**: Complete `MCP` tab with two-phase load, scope filter, enable/exposure controls (including project policy overrides), expandable tools grid, OAuth Sign In (with `Cancel Sign-In`) / Sign Out, and Add/Edit stdio/HTTP modal.
- **Create `src/settings_ui/tabs/skills.rs`**: Complete `Skills` tab with `enableSkillCommands`, search/scope filter, `FilePreviewModal` preview, Inspector edit jump, `New Skill` modal, `Import…` picker, `Trash` with confirmation, and `Skill Directories` footer.
- **Modify `src/settings_ui/tabs/plugins.rs`**: Replace P1 placeholders for `Pi Native Plugins` and `Pi JS Packages` (plus debounced npm `pi-package` gallery) while keeping `App Plugins` intact.
- **Modify `src/settings_ui/tabs/providers.rs`**: Replace P1 callout with full `Custom Providers (models.json)` section synced to `ProviderAuthController::setup()` (with SSH local-only guard), 14-preset Add/Edit modal, write-only secret fingerprint field, and `Load Models` button.
- **Modify `src/settings_ui/tabs/mod.rs` & `src/settings_ui/mod.rs`**: Dispatch `Features`, `Mcp`, `Skills`; add async `ConfigLoadSlot` state, cancellable OAuth handle, forms, and background handlers for all P1 tabs.
- **Modify `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`**: Complete bilingual Fluent strings for all P1 tabs, search entries, and errors.

---

### Task 1: `pi_config::lock` Extensions & `pi_config::features` — 7 Feature Flags & Scoped Precedence (`Global` / `Project` / `Workspace`)

**Files:**
- Modify: `src/pi_config/lock.rs`
- Create: `src/pi_config/features.rs`
- Modify: `src/pi_config/mod.rs`

**Interfaces:**
- Consumes: `crate::pi_config::settings_file`, `crate::trust::{self, TrustState}`.
- Produces:
  - In `src/pi_config/lock.rs`:
    - `pub fn default_lock_path(target: &Path) -> PathBuf` (`<target>.lock`)
    - `pub fn read_json_value(path: &Path) -> Result<Option<Value>, String>` (strips leading `\u{feff}` UTF-8 BOM)
    - `pub fn patch_json_file_with_lock<F>(path: &Path, lock_path: &Path, mutate: F) -> Result<Map<String, Value>, String>`
    - `pub fn patch_json_value_file<D, F>(path: &Path, lock_path: &Path, default_value: D, mutate: F) -> Result<Value, String>`
  - In `src/pi_config/mod.rs`:
    - `pub fn workspaces_file(agent_dir: &Path) -> PathBuf` (`agent_dir.join("workspaces.json")`)
  - In `src/pi_config/features.rs`:
    - `pub struct FeatureDescriptor { pub key: &'static str, pub default_enabled: bool }`
    - `pub const FIRST_PARTY_FEATURES: &[FeatureDescriptor; 7]` (`skills`, `promptTemplates`, `sessionTransfer` default `true`; `memory`, `subagents`, `schedule`, `hashline` default `false`).
    - `pub enum FeatureScope { Global, Project, Workspace(String) }`
    - `pub enum FeatureSource { Default, Global, Project, Workspace }`
    - `pub struct EffectiveFeature { pub key: &'static str, pub default_enabled: bool, pub effective: bool, pub source: FeatureSource, pub global_override: Option<bool>, pub second_layer_override: Option<bool>, pub overridden_by_higher_scope: bool }`
    - `pub struct FeaturesSnapshot { pub second_scope: Option<FeatureScope>, pub project_trust: TrustState, pub features: Vec<EffectiveFeature>, pub global_path: PathBuf, pub second_path: Option<PathBuf> }`
    - `pub fn load_effective(agent_dir: &Path, project: Option<&Path>, workspace_preset: Option<&str>) -> Result<FeaturesSnapshot, String>`
    - `pub fn set_feature(agent_dir: &Path, project: Option<&Path>, scope: &FeatureScope, key: &str, value: Option<bool>) -> Result<FeaturesSnapshot, String>`
    - `pub fn reset_scope(agent_dir: &Path, project: Option<&Path>, scope: &FeatureScope) -> Result<FeaturesSnapshot, String>`

- [ ] **Step 1: Write failing tests in `src/pi_config/lock.rs` and `src/pi_config/features.rs`**

1. `lock::tests::strips_utf8_bom_supports_custom_lock_path_and_array_roots` — verifies `\u{feff}{"a":1}` parses via `read_json_object`, `patch_json_file_with_lock` creates the custom lock file path, and `patch_json_value_file` atomically updates a top-level JSON Array `[...]`.
2. `features::tests::resolves_builtin_global_and_trusted_project_precedence` — asserts default values of all 7 flags, Global overrides Default, Trusted Project overrides Global with `overridden_by_higher_scope == true`, and resetting returns to inherited value.
3. `features::tests::rejects_untrusted_project_writes_without_creating_dot_pi` *(Review Focus #1)* — creates a project with `.pi/settings.json` (untrusted) and asserts `set_feature(..., &FeatureScope::Project, "hashline", Some(true))` returns `Err` leaving disk untouched, while untrusted `.pi/settings.json` values are ignored in `load_effective`.
4. `features::tests::workspace_preset_overrides_global_skips_project_and_preserves_array_or_object_roots` *(Review Focus #2)* — tests BOTH `\u{feff}`-prefixed top-level Array `[ { "name": "fast", ... } ]` and `{ "$schema": "...", "workspaces": [...] }` `workspaces.json`, proving `load_effective(..., Some("fast"))` ignores `.pi/settings.json`, applies Workspace override, and `set_feature` preserves the original root shape, `$schema`, and sibling workspace presets.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- pi_config::lock:: pi_config::features::`
Expected: FAIL.

- [ ] **Step 3: Implement `lock.rs` extensions, `src/pi_config/features.rs`, and export in `src/pi_config/mod.rs`**

In `lock.rs`, strip `\u{feff}` before `serde_json::from_str` in `read_json_value` and build `read_json_object` / `patch_json_file` on top of `patch_json_file_with_lock`. In `features.rs`, validate `key` against `FIRST_PARTY_FEATURES`, ignore untrusted `.pi/settings.json` in `load_effective`, reject `FeatureScope::Project` writes whenever `trust::evaluate(project, Some(agent_dir), None)` is `Asked` or `Untrusted`, and patch `<agent_dir>/workspaces.json` via `patch_json_value_file` preserving whether the root is `Value::Array` or `Value::Object`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- pi_config::lock:: pi_config::features::`
Expected: PASS (all `lock` + `features` tests).

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/lock.rs src/pi_config/mod.rs src/pi_config/features.rs
git commit -m "feat(pi_config): add BOM/array lock helpers and scoped feature flags store"
```

---

### Task 2: Bounded Local CLI Runner (`src/pi.rs`) & `pi_config::mcp` — `.mcp.json.lock` Store, Policy Overrides, Live Merge & Cancellable OAuth

**Files:**
- Modify: `src/pi.rs`
- Create: `src/pi_config/mcp.rs`
- Modify: `src/pi_config/mod.rs`

**Interfaces:**
- Consumes: `crate::pi_config::lock::{patch_json_file_with_lock, read_json_object}`, `crate::trust::{self, TrustState}`, `crate::platform::hide_console`.
- Produces:
  - In `src/pi.rs`:
    - `pub struct CancellableChild` (`pub fn cancel(&self)`, `pub fn wait_with_timeout(self, timeout: Duration) -> Result<place::Output, String>`)
    - `impl Installation`:
      - `pub fn spawn_cancellable_in(&self, cwd: Option<&Path>, arguments: &[&str]) -> Result<CancellableChild, String>` (local-only; sets `.current_dir(dir)`, `Stdio::null()` stdin, piped stdout/stderr drained on background reader threads so >64KB outputs never deadlock, `platform::hide_console`)
      - `pub fn run_local_in(&self, cwd: Option<&Path>, arguments: &[&str], timeout: Duration) -> Result<place::Output, String>` (kills child and returns timeout error if `timeout` elapses)
  - In `src/pi_config/mcp.rs`:
    - `pub fn mcp_lock_path(mcp_json_path: &Path) -> PathBuf` (`parent.join(".mcp.json.lock")`)
    - `pub enum McpScope { Global, Project }`
    - `pub enum McpExposure { Codemode, Direct, Deferred, Hidden }` (`as_wire` / `from_wire`)
    - `pub enum McpTransportKind { Stdio { command: String, args: Vec<String>, cwd: Option<String>, env: BTreeMap<String, String> }, Http { url: String, bearer_token_env_var: Option<String>, headers: BTreeMap<String, String> } }`
    - `pub enum McpLiveState { Configured, Pending, Connected, Disconnected, NeedsAuth, Disabled, Failed }`
    - `pub struct McpServerEntry { pub name: String, pub scope: McpScope, pub defining_scope: McpScope, pub has_project_override: bool, pub source_path: PathBuf, pub enabled: bool, pub exposure: McpExposure, pub description: Option<String>, pub transport: McpTransportKind, pub supports_oauth: bool, pub live_state: McpLiveState, pub tools: Vec<String>, pub resources: bool, pub auth_provider: Option<String>, pub error: Option<String> }`
    - `pub struct McpSnapshot { pub servers: Vec<McpServerEntry>, pub errors: Vec<String>, pub project_trust: TrustState, pub global_path: PathBuf, pub project_path: Option<PathBuf> }`
    - `pub fn load_disk(agent_dir: &Path, project: Option<&Path>) -> McpSnapshot`
    - `pub fn merge_live_inspection(disk: &mut McpSnapshot, json_stdout: &str) -> Result<(), String>`
    - `pub fn probe_live(installation: &Installation, project: Option<&Path>, timeout: Duration) -> Result<String, String>`
    - `pub fn upsert_server(agent_dir: &Path, project: Option<&Path>, scope: McpScope, entry: &McpServerDraft) -> Result<(), String>`
    - `pub fn set_server_enabled(agent_dir: &Path, project: Option<&Path>, scope: McpScope, name: &str, enabled: bool) -> Result<(), String>`
    - `pub fn set_server_exposure(agent_dir: &Path, project: Option<&Path>, scope: McpScope, name: &str, exposure: McpExposure) -> Result<(), String>`
    - `pub fn remove_server(agent_dir: &Path, project: Option<&Path>, scope: McpScope, name: &str) -> Result<(), String>`
    - `pub fn start_oauth_login(installation: &Installation, project: Option<&Path>, scope: McpScope, name: &str) -> Result<CancellableChild, String>` (`pi mcp login <name> [-l] --timeout 120`)
    - `pub fn run_oauth_logout(installation: &Installation, project: Option<&Path>, scope: McpScope, name: &str) -> Result<String, String>` (`pi mcp logout <name> [-l]`)

- [ ] **Step 1: Write failing tests in `src/pi.rs` and `src/pi_config/mcp.rs`**

1. `pi::tests::run_local_in_respects_cwd_drains_large_stdout_and_kills_on_timeout` — verifies `run_local_in` runs inside `cwd`, reads >128KB stdout without pipe-buffer deadlock, and terminates a sleeping child within ~150ms on timeout; also verifies `CancellableChild::cancel()` aborts immediately.
2. `mcp::tests::crud_uses_dot_mcp_lock_validates_namespaces_and_preserves_extra_fields` *(Review Focus #3)* — verifies `.mcp.json.lock` (leading dot) is used, `"version": 1` is written on fresh files, server name `foo-bar` vs `foo_bar` namespace collision is rejected, stdio & HTTP (`Authorization: Bearer ${VAR}`) round-trip without emitting any invalid transport keys, and `"oauth"` / `"auth"` / `"toolExposure"` / `"autoEnableCodemode"` survive edits.
3. `mcp::tests::handles_project_policy_only_overrides_and_rejects_untrusted_project_writes` *(Review Focus #1 & #3)* — verifies `<project>/.pi/mcp.json` containing `{"mcpServers": {"gh": {"enabled": false, "exposure": "hidden"}}}` merges onto global `"gh"` (`defining_scope == Global`, `has_project_override == true`), re-enabling + restoring exposure prunes the empty override entry instead of leaving an invalid transport-less server, and writes fail when project trust is `Asked`/`Untrusted`.
4. `mcp::tests::merges_partial_failure_mcp_list_json_preserving_healthy_servers_and_errors` *(Review Focus #3)* — feeds JSON with `connected`, `needs-auth`, and `failed` servers + top-level `errors[]`, asserting accurate merge onto `McpSnapshot`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- run_local_in_respects_cwd pi_config::mcp::`
Expected: FAIL.

- [ ] **Step 3: Implement `run_local_in` / `CancellableChild` in `src/pi.rs` and `src/pi_config/mcp.rs`**

In `src/pi.rs`, spawn reader threads for `stdout` and `stderr` immediately after `Command::spawn`, poll `try_wait` up to `timeout` (or cancellation flag), and kill + reap on expiry/cancel. In `src/pi_config/mcp.rs`, use `patch_json_file_with_lock(path, &mcp_lock_path(path), ...)` for every write; enforce `pi-mcp` rules (`[A-Za-z0-9_-]+`, `name.replace('-', "_")` uniqueness, only valid `McpTransport` + policy keys, policy-only override merging & pruning); and run `pi mcp list --json` via `installation.run_local_in(project, &["mcp", "list", "--json"], timeout)`, accepting non-zero exit codes whenever `stdout` contains valid `{...}` JSON.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- run_local_in_respects_cwd pi_config::mcp::`
Expected: PASS (4/4 new test suites).

- [ ] **Step 5: Commit**

```bash
git add src/pi.rs src/pi_config/mod.rs src/pi_config/mcp.rs
git commit -m "feat(pi_config): add bounded project-cwd CLI runner and .mcp.json.lock store"
```

---

### Task 3: `pi_config::skills` — Multi-Source `SKILL.md` Scanner (`.pi/skills` vs `.agents/skills`), Frontmatter, Creation, Import & Safe Trash

**Files:**
- Create: `src/pi_config/skills.rs`
- Modify: `src/pi_config/mod.rs`

**Interfaces:**
- Consumes: `crate::pi_config::lock::{patch_json_file, read_json_object}`, `crate::pi_config::settings_file`, `crate::platform::move_to_trash`, `crate::trust::{self, TrustState}`.
- Produces:
  - `pub enum SkillScope { Global, Project }`
  - `pub struct SkillDirectoryEntry { pub label: String, pub scope: SkillScope, pub path: PathBuf, pub exists: bool }`
  - `pub struct SkillEntry { pub name: String, pub slash_command: String, pub description: String, pub scope: SkillScope, pub source_label: String, pub path: PathBuf, pub delete_path: PathBuf, pub manual_only: bool, pub untrusted: bool, pub shadowed: bool, pub deletable: bool, pub diagnostics: Vec<String> }`
  - `pub struct SkillsSnapshot { pub enable_skill_commands: bool, pub project_trust: TrustState, pub skills: Vec<SkillEntry>, pub directories: Vec<SkillDirectoryEntry> }`
  - `pub fn slugify_skill_name(raw: &str) -> String`
  - `pub fn parse_skill_frontmatter(markdown: &str) -> ParsedFrontmatter`
  - `pub fn load_skills(agent_dir: &Path, project: Option<&Path>) -> Result<SkillsSnapshot, String>`
  - `pub fn set_enable_skill_commands(agent_dir: &Path, enabled: bool) -> Result<bool, String>`
  - `pub fn create_skill(agent_dir: &Path, project: Option<&Path>, draft: &NewSkillDraft) -> Result<PathBuf, String>`
  - `pub fn import_skill(agent_dir: &Path, project: Option<&Path>, scope: SkillScope, source_path: &Path) -> Result<PathBuf, String>`
  - `pub fn trash_skill(agent_dir: &Path, project: Option<&Path>, skill: &SkillEntry) -> Result<(), String>`

- [ ] **Step 1: Write failing tests in `src/pi_config/skills.rs`**

1. `parses_frontmatter_slugifies_names_and_flags_diagnostics` — verifies `slugify_skill_name("My Deploy Helper!") == "my-deploy-helper"`, `disable-model-invocation: true` sets `manual_only`, and missing description/frontmatter emits a diagnostic without crashing.
2. `discovers_pi_and_agents_roots_with_root_md_rule_shadowing_and_untrusted` *(Review Focus #3)* — verifies `<agent_dir>/skills/quick.md` (direct root `.md` in `.pi/skills`) IS loaded whereas `<project>/.agents/skills/README.md` (direct non-`SKILL.md` at `.agents/skills` root) is skipped while `<project>/.agents/skills/deploy/SKILL.md` IS loaded; also verifies shadowed name marking and `untrusted == true` when project is untrusted.
3. `creates_imports_rejects_untrusted_project_and_refuses_trashing_symlinks` *(Review Focus #1 & #3)* — verifies `create_skill` / `import_skill` fail on untrusted projects, succeed on trusted/global roots, and `trash_skill` returns `Err` for symlinks (`deletable == false`) or paths outside managed skill roots.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::skills::`
Expected: FAIL.

- [ ] **Step 3: Implement `src/pi_config/skills.rs` and export in `src/pi_config/mod.rs`**

Match `pi-plugin-skills` root discovery semantics: `<agent_dir>/skills` and `<project>/.pi/skills` load direct root `.md` files plus `<sub>/SKILL.md`, whereas `~/.agents/skills` and `<project>/.agents/skills` skip direct non-`SKILL.md` files at the root directory and load skills from subdirectories (cycle-safe canonicalized walk, depth <= 4, skipping `.git` and `node_modules`). Compute `deletable` via `symlink_metadata(&delete_path)` (not a symlink, writable, and inside one of the 4 managed roots). Gate `SkillScope::Project` creation/import on project trust.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code pi_config::skills::`
Expected: PASS (3/3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/mod.rs src/pi_config/skills.rs
git commit -m "feat(pi_config): add multi-source skills scanner, frontmatter parser, and lifecycle ops"
```

---

### Task 4: `pi_config::plugins` — Pi Native Plugins & Pi JS Packages + npm Gallery

**Files:**
- Create: `src/pi_config/plugins.rs`
- Modify: `src/pi_config/mod.rs`

**Interfaces:**
- Consumes: `crate::pi::Installation`, `crate::pi_updates`, `crate::pi_config::lock::{patch_json_file, read_json_object}`, `crate::trust::{self, TrustState}`, `crate::platform::hide_console`.
- Produces:
  - `pub enum PiPluginScope { Global, Project }`
  - `pub struct NativePluginEntry { pub id: String, pub version: String, pub kind: String, pub source: String, pub scope: PiPluginScope }`
  - `pub struct JsPackageEntry { pub source: String, pub scope: PiPluginScope, pub is_object_form: bool, pub autoload: Option<bool>, pub installed_version: Option<String>, pub latest_version: Option<String> }`
  - `pub struct NpmGalleryItem { pub name: String, pub version: String, pub description: String, pub source: String, pub homepage: Option<String> }`
  - `pub fn parse_native_plugin_list(stdout: &str, scope: PiPluginScope) -> Vec<NativePluginEntry>`
  - `pub fn list_native_plugins(installation: &Installation, project: Option<&Path>, scope: PiPluginScope) -> Result<Vec<NativePluginEntry>, String>`
  - `pub fn run_native_plugin_cmd(installation: &Installation, project: Option<&Path>, action: NativePluginAction) -> Result<String, String>`
  - `pub fn load_js_packages(agent_dir: &Path, project: Option<&Path>, updates: &[crate::pi_updates::PackageUpdate]) -> Result<Vec<JsPackageEntry>, String>`
  - `pub fn remove_js_package_from_settings(agent_dir: &Path, project: Option<&Path>, scope: PiPluginScope, source: &str) -> Result<(), String>`
  - `pub fn run_js_package_cmd(installation: &Installation, project: Option<&Path>, action: JsPackageAction) -> Result<String, String>`
  - `pub fn parse_npm_gallery_json(raw: &str) -> Result<Vec<NpmGalleryItem>, String>`
  - `pub fn search_npm_pi_packages(query: &str) -> Result<Vec<NpmGalleryItem>, String>`

- [ ] **Step 1: Write failing tests in `src/pi_config/plugins.rs`**

1. `parses_native_plugin_list_tab_rows_and_empty_message` — verifies parsing `id\tversion\tkind\tsource` rows and treating `"No global native plugins installed."` / `"No local native plugins installed."` as empty `Vec`.
2. `js_packages_parse_and_remove_preserve_sibling_object_entries` *(Review Focus #5)* — verifies mixed `packages: ["npm:a", { "source": "npm:b", "autoload": false, "extensions": ["./ext.js"] }]` loads both cleanly and removing `"npm:a"` preserves the `"npm:b"` object entry byte-for-byte; also verifies untrusted `<project>/.pi/settings.json` writes are rejected.
3. `parses_npm_registry_search_response_into_gallery_items` — verifies parsing real npm `/-/v1/search` JSON into `NpmGalleryItem` entries with `source = format!("npm:{name}")`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::plugins::`
Expected: FAIL.

- [ ] **Step 3: Implement `src/pi_config/plugins.rs` and export in `src/pi_config/mod.rs`**

Execute all `pi plugin {list,install,sync,remove}` (`--local` for `Project`) and `pi {install,remove}` (`-l` for `Project`) commands via `installation.run_local_in(project, &args, timeout)` so project-scoped flags operate on `project` rather than `pi-code`'s process CWD, rejecting untrusted projects before spawning. Delegate `JsPackageAction::UpdateAll` to `crate::pi_updates::run(installation, &[])` (`--extensions` on `PiFlavor::PiRs`). In `search_npm_pi_packages`, percent-encode the query and invoke `curl -fsSL --max-time 15` with `platform::hide_console`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code pi_config::plugins::`
Expected: PASS (3/3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/mod.rs src/pi_config/plugins.rs
git commit -m "feat(pi_config): add Pi native plugins, JS packages, and npm gallery helpers"
```

---

### Task 5: `pi_config::providers` — Strict `models.json` Custom Providers, 14 Presets, Load Models & Live Model Refresh

**Files:**
- Create: `src/pi_config/providers.rs`
- Modify: `src/pi_config/mod.rs`
- Modify: `src/app_bridge.rs`
- Modify: `src/chat.rs`
- Modify: `src/hub.rs`

**Interfaces:**
- Consumes: `crate::pi_config::lock::{patch_json_file, read_json_object}`, `crate::app_bridge::HubCommand`, `ChatView`, `crate::platform::hide_console`.
- Produces:
  - `pub struct ProviderPreset { pub id: &'static str, pub label: &'static str, pub api: &'static str, pub default_base_url: &'static str, pub api_key_placeholder: &'static str, pub is_local: bool }`
  - `pub const PROVIDER_PRESETS: &[ProviderPreset; 14]` — Custom (`openai-completions`), OpenAI (`openai-responses`), OpenRouter (`openai-completions`), DeepSeek (`openai-completions`), Anthropic (`anthropic-messages`), Google Gemini (`google-generative-ai`), xAI (`openai-completions`), Groq (`openai-completions`), Mistral (`mistral-conversations`), Together (`openai-completions`), Fireworks (`openai-completions`), DeepInfra (`openai-completions`), Ollama (`openai-completions`, local), LM Studio (`openai-completions`, local). Every `api` string is one of `pi-plugin-models`'s 9 canonical protocols (`openai-completions`, `openai-responses`, `anthropic-messages`, `google-generative-ai`, `mistral-conversations`, `azure-openai-responses`, `google-vertex`, `bedrock-converse-stream`, `pi-messages`).
  - `pub enum StoredApiKeyView { Empty, Reference(String), MaskedPlaintext { fingerprint: String } }`
  - `pub struct CustomModelSummary { pub id: String, pub name: Option<String>, pub context_window: Option<u64>, pub max_tokens: Option<u64>, pub reasoning: bool, pub accepts_images: bool }`
  - `pub struct CustomProviderSummary { pub id: String, pub name: Option<String>, pub api: Option<String>, pub base_url: Option<String>, pub api_key_view: StoredApiKeyView, pub is_local: bool, pub models: Vec<CustomModelSummary>, pub warnings: Vec<String> }`
  - `pub struct CustomProviderDraft { pub id: String, pub original_id: Option<String>, pub name: Option<String>, pub api: String, pub base_url: String, pub api_key_input: Option<String>, pub clear_api_key: bool, pub models: Vec<CustomModelSummary> }`
  - `pub fn mask_api_key(raw: &str) -> StoredApiKeyView`
  - `pub fn load_custom_providers(agent_dir: &Path) -> Result<Vec<CustomProviderSummary>, String>`
  - `pub fn upsert_custom_provider(agent_dir: &Path, draft: &CustomProviderDraft) -> Result<Vec<CustomProviderSummary>, String>`
  - `pub fn remove_custom_provider(agent_dir: &Path, id: &str) -> Result<Vec<CustomProviderSummary>, String>`
  - `pub fn parse_discovered_models(raw: &str) -> Result<Vec<CustomModelSummary>, String>`
  - `pub fn fetch_endpoint_models(base_url: &str, api: &str, api_key: Option<&str>) -> Result<Vec<CustomModelSummary>, String>`
  - `HubCommand::NotifyProvidersChanged(SetupKey)` + `ChatView::refresh_available_models(&mut self, cx)`.

- [ ] **Step 1: Write failing tests in `src/pi_config/providers.rs`**

1. `presets_use_canonical_pi_rs_apis_and_mask_api_key_protects_secrets` *(Review Focus #4)* — asserts `PROVIDER_PRESETS.len() == 14`, every preset's `api` is in `SUPPORTED_PI_APIS`, `$OPENAI_API_KEY` and `!op read ...` return `Reference(...)`, and `"sk-1234567890abcdef"` returns `MaskedPlaintext` without leaking the secret.
2. `upsert_strictly_obeys_deny_unknown_fields_omits_blank_optionals_and_preserves_extra_schema_fields` *(Review Focus #4)* — writes a `\u{feff}`-prefixed `models.json` containing `$schema`, `compat`, `headers`, `oauth`, `authHeader`, `modelOverrides`, model `type`, `output`, `samplingParams`, `thinkingLevelMap`, `cost`, `inputLimits`, `promptCache`, and plaintext `apiKey: "sk-secret-9999"`; edits `baseUrl` with `api_key_input: None`, asserting `apiKey == "sk-secret-9999"`, `accepts_images: true` serializes as `"input": ["text", "image"]` (never `"acceptsImages"` or `"isLocal"`), keyless local Ollama omits `"apiKey"` entirely (never `"apiKey": ""`), `context_window: Some(0)` is rejected, and every written key belongs to `pi-plugin-models`'s allowed camelCase schema set.
3. `parses_openai_and_ollama_models_discovery_payloads` — verifies `parse_discovered_models` handles both `{ "data": [{ "id": "deepseek-r1", "context_window": 128000 }] }` and Ollama `{ "models": [{ "name": "qwen2.5-coder:14b" }] }`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::providers::`
Expected: FAIL.

- [ ] **Step 3: Implement `src/pi_config/providers.rs`, export in `src/pi_config/mod.rs`, and wire `HubCommand::NotifyProvidersChanged`**

Enforce `pi-plugin-models` `deny_unknown_fields` + `garde` rules on write (camelCase keys only, omit optional strings when trimmed-empty, validate `context_window >= 1` and `max_tokens >= 1`, derive `is_local` from `baseUrl` host without serializing it). In `fetch_endpoint_models`, require `http://` or `https://`, resolve `$ENV_VAR` in memory only (never log), pass headers via `curl -fsSL --max-time 15` with `platform::hide_console` (falling back to `<origin>/api/tags` on localhost 404). Wire `HubCommand::NotifyProvidersChanged(setup_key)` in `src/hub.rs` to call `chat.update(cx, |c, cx| c.refresh_available_models(cx))` on open chats matching `setup_key`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- pi_config::providers:: app_bridge::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/pi_config/mod.rs src/pi_config/providers.rs src/app_bridge.rs src/chat.rs src/hub.rs
git commit -m "feat(pi_config): add strict pi-rs Custom Providers models.json CRUD and live model refresh"
```

---

### Task 6: Shared P1 UI Primitives, `nav.rs` Search Section Keys & `Features` Tab

**Files:**
- Modify: `src/settings_ui/components.rs`
- Modify: `src/settings_ui/nav.rs`
- Create: `src/settings_ui/tabs/features.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::pi_config::features`, `crate::trust`, `crate::pi::PiFlavor`, `ConfigLoadSlot`.
- Produces:
  - `components::settings_untrusted_project_banner(id, project_display, on_trust, cx) -> AnyElement`
  - `components::settings_pi_rs_only_banner(id, feature_name, cx) -> AnyElement`
  - Updated `nav::SEARCH_ENTRIES` (`features-flags`, `mcp-servers`, `skills-catalog`, `plugins-native`, `plugins-packages`, `providers-custom`) replacing stale `*-placeholder` keys for P1 tabs.
  - `tabs::features::render(this, window, cx) -> AnyElement`
  - `tabs::features::is_pi_rs_only_blocked(flavor: Option<PiFlavor>) -> bool`

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/features.rs` and `src/settings_ui/nav.rs`**

1. `features::tests::upstream_js_flavor_triggers_pi_rs_downgrade_while_pi_rs_allows_editing` *(Review Focus #5)* — asserts `is_pi_rs_only_blocked(Some(PiFlavor::UpstreamJs)) == true`, `is_pi_rs_only_blocked(Some(PiFlavor::PiRs)) == false`, and `is_pi_rs_only_blocked(None) == false`.
2. `nav::tests::p1_tabs_have_no_placeholder_section_keys_and_match_custom_providers_and_packages` — asserts no search entry for `Features`, `Mcp`, `Skills`, `Plugins`, or `Providers` ends with `-placeholder`, and queries `"ollama"`, `"models.json"`, `"pi-package"`, and `"hashline"` return their matching P1 entries.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- settings_ui::tabs::features:: p1_tabs_have_no_placeholder_section_keys`
Expected: FAIL.

- [ ] **Step 3: Implement shared banners, `nav.rs` search updates, `tabs/features.rs`, `SettingsWindow` wiring, and `.ftl` keys**

In `SettingsWindow`, add `features_slot: ConfigLoadSlot<FeaturesSnapshot>`, `feature_scope: FeatureScope`, `_features_task`, and async load/toggle/reset/trust handlers triggered from `refresh_tab_data` (never inside `render()`). Clicking `Trust Project` persists `trust::set_decision(project, agent_dir, Some(true))` in `cx.background_spawn` and reloads the active P1 tab automatically.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::features settings_ui::nav settings_ui::components i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/components.rs src/settings_ui/nav.rs src/settings_ui/tabs/features.rs src/settings_ui/tabs/mod.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Features tab, P1 search index entries, and shared banners"
```

---

### Task 7: `MCP` & `Skills` Tabs

**Files:**
- Create: `src/settings_ui/tabs/mcp.rs`
- Create: `src/settings_ui/tabs/skills.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::pi_config::{mcp, skills}`, `CancellableChild`, `FilePreviewModal`, `HubCommand::OpenFileInInspector`, `cx.prompt_for_paths`, `settings_untrusted_project_banner`, `settings_pi_rs_only_banner`.
- Produces:
  - `tabs::mcp::render(this, window, cx) -> AnyElement` (section id `"mcp-servers"`, two-phase disk + async live probe, All/Global/Project filter, enable switch + exposure selector supporting policy-only project overrides, expandable tools grid, OAuth `Sign In` + active `Cancel Sign-In` via `CancellableChild` + `Sign Out`, Add/Edit stdio & HTTP form modal, delete confirmation, `mcp.json` preview, `UpstreamJs` downgrade banner).
  - `tabs::skills::render(this, window, cx) -> AnyElement` (section id `"skills-catalog"`, `enableSkillCommands` toggle, search + scope filter, `SKILL.md` `FilePreviewModal`, Inspector edit jump, `New Skill` modal with live `/skill:<slug>` preview, `Import…` file/folder picker, safe `Trash` with confirmation, `Skill Directories` reveal/create).

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/mcp.rs` and `src/settings_ui/tabs/skills.rs`**

1. `mcp::tests::parses_key_value_lines_for_env_and_headers` — verifies parsing `KEY=VAL` (preserving `=` in values) and `Header: Value` lines while rejecting malformed blank keys or invalid env var identifiers.
2. `skills::tests::filters_skills_by_scope_and_search_query` — verifies filtering by scope (`All` / `Global` / `Project`) and case-insensitive substring matching on name, slash command, and description.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- settings_ui::tabs::mcp:: settings_ui::tabs::skills::`
Expected: FAIL.

- [ ] **Step 3: Implement `tabs/mcp.rs`, `tabs/skills.rs`, wire async slots & cancellable OAuth in `SettingsWindow`, and add `.ftl` keys**

Store any in-flight MCP OAuth `CancellableChild` on `SettingsWindow` so clicking `Cancel Sign-In`, switching setups, or closing `SettingsWindow` cancels the child process immediately without leaving an orphaned loopback port listener. Execute all disk loads, live probes, skill scans, skill creation/imports, and `move_to_trash` calls inside `cx.background_spawn`, keeping `ui_px(..., cx)` on every height/text/size call.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::mcp settings_ui::tabs::skills i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/mcp.rs src/settings_ui/tabs/skills.rs src/settings_ui/tabs/mod.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement MCP and Skills tabs"
```

---

### Task 8: Complete `Plugins & Packages` (Pi Native + JS Packages + npm Gallery) & `Providers` (Custom Providers `models.json`)

**Files:**
- Modify: `src/settings_ui/tabs/plugins.rs`
- Modify: `src/settings_ui/tabs/providers.rs`
- Modify: `src/settings_ui/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `crate::pi_config::{plugins, providers}`, `ProviderAuthController`, `HubCommand::NotifyProvidersChanged`, `settings_untrusted_project_banner`, `settings_pi_rs_only_banner`, `FilePreviewModal`.
- Produces:
  - `Plugins & Packages` Track 2 (`Pi Native Plugins`, section id `"plugins-native"`: Global/Project scope, list, install with native dynamic-library security note, sync, remove, `UpstreamJs` downgrade) and Track 3 (`Pi JS Packages`, section id `"plugins-packages"`: list with version updates and read-only badge for complex object entries, single Update / Update All / Install / Remove, 300ms-debounced npm `pi-package` gallery search, Node-host notice on `PiRs`).
  - `Providers` Custom Providers section (section id `"providers-custom"`, bound strictly to `ProviderAuthController::setup()`: shows local-only SSH notice when `ProviderAuthController::setup()` is `SetupKey::Remote(_)`, and otherwise renders `<agent_dir>/models.json` list, Add/Edit modal with 14 presets, write-only API key fingerprint input, `Load Models` endpoint probe, inline model row editor/add/remove, delete confirmation, `models.json` preview, and immediate `HubCommand::NotifyProvidersChanged(provider_setup)` on save).

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/plugins.rs` and `src/settings_ui/tabs/providers.rs`**

1. `plugins::tests::marks_npm_gallery_items_already_installed` — verifies `is_gallery_item_installed(&item, &installed)` matches both `"npm:pkg"` and `"npm:pkg@1.0.0"`.
2. `providers::tests::custom_providers_target_follows_provider_controller_setup_and_blocks_remote` *(Review Focus #5)* — verifies `ProviderAuthController::setup()` governs Custom Providers: `SetupKey::Local(_)` resolves that setup's local `agent_dir` (even if `SettingsWindow.selected_setup` differs), whereas `SetupKey::Remote(_)` returns `CustomProvidersTarget::RemoteUnsupported` so a local setup's `models.json` is never silently edited while viewing an SSH setup; also verifies `validate_custom_provider_draft` rejects empty IDs, non-`http(s)://` URLs, `context_window == Some(0)`, and empty model lists.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- marks_npm_gallery_items_already_installed custom_providers_target_follows_provider_controller_setup`
Expected: FAIL.

- [ ] **Step 3: Implement Track 2 & Track 3 in `tabs/plugins.rs`, Custom Providers UI in `tabs/providers.rs`, async slots in `SettingsWindow`, and `.ftl` keys**

Expose `pub fn setup(&self) -> &SetupKey` on `ProviderAuthController` and reload `custom_providers_slot` whenever `ProviderAuthController`'s setup changes. Preserve all existing P0 App Plugins settings form behavior and `ProviderAuthController` PTY login/logout/CLI-repair flows without regression. Debounce npm gallery search by 300ms in `cx.spawn` using generation cancellation so typing never floods `curl`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::plugins settings_ui::tabs::providers pi_config::plugins pi_config::providers i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/plugins.rs src/settings_ui/tabs/providers.rs src/settings_ui/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): complete Pi plugins/packages tracks and Custom Providers models.json UI"
```

---

### Task 9: P1 Final Bilingual Audit, Clippy, Scale Guard & Regression Verification

**Files:**
- Modify (if needed): `assets/languages/en.ftl`, `assets/languages/zh-CN.ftl`, clippy/scale cleanups in `src/pi_config/` or `src/settings_ui/`

**Interfaces:**
- Consumes: Tasks 1–8 deliverables.
- Produces: green `pi-code` unit test suite, zero new clippy warnings, zero scale-test violations in touched files, zero `Cargo.toml`/`Cargo.lock`/`about.toml` drift.

- [ ] **Step 1: Run full `pi-code` unit test suite**

Run: `cargo test -p pi-code -- --skip every_height_and_text_size_scales_or_says_why_not --test-threads=4`
Expected: PASS (0 failures across all unit tests including `pi_config::*`, `settings_ui::*`, and `i18n::tests`).

- [ ] **Step 2: Verify UI scale guard has zero violations in P1 code**

Run: `cargo test -p pi-code -- every_height_and_text_size_scales_or_says_why_not --nocapture`
Expected: Only the pre-existing untouched `src/markdown.rs` lines appear (0 violations in `src/settings_ui/`).

- [ ] **Step 3: Run Clippy and verify zero dependency drift**

Run: `cargo clippy -p pi-code --tests && git diff --stat HEAD~8..HEAD -- Cargo.toml Cargo.lock about.toml`
Expected: 0 errors, 0 new warnings in our code, empty diff on `Cargo.toml` / `Cargo.lock` / `about.toml`.

- [ ] **Step 4: Commit any polish fixes (if any)**

```bash
git commit -m "chore(settings): P1 clippy and bilingual polish"
```
