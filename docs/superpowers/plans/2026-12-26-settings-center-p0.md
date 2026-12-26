# Pi Code Settings Center (P0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver P0 of the Pi Code Settings Center: a standalone, single-instance GPUI Settings window (macOS / Windows / Linux) backed by `AppBridge` / `RuntimeRegistry` and a zero-extra-crate locked `pi_config` data layer, implementing 4-group × 15-tab navigation with cross-tab bilingual search, `FileView` in-place preview, and 10 fully wired P0 tabs (`General`, `Appearance` + 11 presets + sidebar theme popover, `Composer`, `Shortcuts`, `Plugins` App-Plugin track, `Pi & Setups` incl. preserved SSH `remote_setups` & Trust & Diagnostics, `Providers` `pi auth` track, `Git`, `Permissions`, `Sessions`).

**Architecture:** Settings is decoupled from `HubView` into a dedicated single-instance GPUI window (`src/settings_ui/`) coordinated via a lightweight `App` global (`src/app_bridge.rs`) that mirrors live workspace/setup/chat state in `Entity<RuntimeRegistry>`, persists window UI state in an isolated `settings-state.json` (never contending with `HubView::save_state`'s `state.json`), and dispatches cross-window actions via `HubCommand`. `pi-code`-owned preferences continue writing to comment-preserving JSONC `settings.json` (`src/settings.rs`), while `pi-rs`-shared files (`<agent_dir>/settings.json`, `trust.json`) use `src/pi_config/` with OS-native exclusive `<file>.lock` atomic writes (`libc::flock` on Unix / `LockFileEx` on Windows, zero new `Cargo.toml` dependencies in P0). P1 and P2 are separate follow-up plans; their nav entries render honest placeholder cards in P0.

**Tech Stack:** Rust (Edition 2024), GPUI `0.3.0`, `gpuicn` `0.18.0`, `gpui-kit` `1.1.0`, `serde_json`, existing `libc` / `windows` crates for file locking, Fluent i18n (`en.ftl` + `zh-CN.ftl` per `src/i18n.rs::BUILT_IN`).

**Spec:** [docs/superpowers/specs/2026-12-26-settings-center-design.md](../specs/2026-12-26-settings-center-design.md)

## Global Constraints

- **No UI-thread blocking:** All filesystem scans, git/`gh` subprocesses, and `pi` CLI invocations run via `cx.background_spawn` with monotonic `generation: u64` cancellation guards (`docs/APP_PRINCIPLES.md` §6).
- **JSONC & unknown-field preservation:** `pi-code` `settings.json` edits must go through `settings::set` (`set_top_level_value`), preserving comments and trailing commas, and `TextInput` controls must commit only on submit/blur (never on every keystroke); `pi-rs` JSON edits must go through `pi_config::lock::patch_json_file`, locking `<path>.lock` exclusively and preserving all unrecognized keys.
- **Credential security boundary:** Never parse or rewrite `<agent_dir>/auth.json` directly (`docs/APP_PRINCIPLES.md` §4). `auth.json` is Reveal-only in Configuration Files; repair stays CLI-driven (`pi auth logout` + `pi auth login`).
- **Dual Pi runtime safety:** Detect `PiFlavor` (`PiRs` vs `UpstreamJs`) via `pi --help` signature (`--acp` / `plugin` / `mcp`) — never by ELF/Mach-O vs Node shebang (which misclassifies npm `@pi-rs/cli`); never invoke bare `pi update` on `PiFlavor::PiRs` (use `pi update --extensions`).
- **Canonical permission wire format:** `PermissionMode::from_wire` must accept kebab-case (`"accept-edits"`, `"dont-ask"`), camelCase (`"acceptEdits"`, `"dontAsk"`), and snake_case; disk writes to `<agent_dir>/settings.json` must emit canonical kebab-case matching `pi-rs` `settings.schema.json`.
- **Local-only `pi_config` scope & SSH zero regression:** Preserve existing SSH `remote_setups` CRUD in `Pi & Setups` and remote Setup login in `Providers`; local `pi_config` tabs fall back to Default local Setup with an informational banner when the active project is on an SSH remote setup.
- **Literal `t!("...")` & Fluent parity (`en` + `zh-CN`):** `t!` only accepts string literals and `i18n::tests::every_text_the_app_asks_for_is_in_english` scans source text for `"t!(\""`. Never store dynamic `&'static str` message keys in structs — use `fn() -> String` closures wrapping literal `t!("...")` calls. Every UI task adds its keys to `assets/languages/en.ftl` and `assets/languages/zh-CN.ftl` so every commit passes `cargo test -p pi-code i18n`.
- **Multi-window GPUI safety:** Cascade-closing `SettingsWindow` from `cx.on_window_closed` must run via `cx.defer(...)` (never synchronous `remove_window()` inside `on_window_closed`); `SettingsWindow` must pass `window.appearance()` into `settings::apply_theme_for` inside `observe_window_appearance` (X11-safe).
- **One logical change per commit & explicit file staging:** Follow `AGENTS.md` Conventional Commits and stage only task files (`git add <explicit paths>`, never `git add -A`).

## Review Focus

1. **Partial or out-of-range JSONC values in `settings.json`** — `{ "post_turn_action_bar": { "review_changes": false }, "editor_tab_width": 99, "checkpoint_max_untracked_mb": 0, "diff_max_kb": -5 }` keeps `review_changes: false`, defaults missing `terminal: true`, falls back invalid numbers per field, and preserves comments. *(Pinned in Task 1.)*
2. **Corrupt or non-object `<agent_dir>/settings.json` & kebab-case `PermissionMode` compatibility** — Patching against invalid JSON or `[]` returns `Err` without modifying original bytes, cleans `.tmp` files on drop, and `permissions` parses both `"acceptEdits"` and `"accept-edits"` while always writing canonical `"accept-edits"` / `"dont-ask"`. *(Pinned in Task 3.)*
3. **`@pi-rs/cli` Node wrapper flavor detection & symlink-cycle repo discovery** — `detect_flavor_from_help` classifies `pi-rs` help output as `PiFlavor::PiRs` regardless of whether `executable` is a `.js` wrapper, `pi_updates` never runs bare `pi update` for `PiRs`, and `discover_child_repos` terminates cleanly on symlink loops within `max_depth = 2`. *(Pinned in Task 4.)*
4. **Oversized untracked files during checkpoint capture** — `checkpoint::capture_checkpoint_with_options` skips untracked files exceeding `max_untracked_bytes` while snapshotting tracked edits and small untracked files without mutating the real Git index. *(Pinned in Task 6.)*
5. **Single-instance `SettingsWindow`, isolated `settings-state.json`, & deep-link routing** — Repeated `OpenSettings`, unknown `pi-code://settings/nonexistent` links, `HubView::save_state` runs, and main-window close events never create duplicate handles, never clobber `settings-state.json`, fall back unknown tabs to `General`, and schedule deferred close on main close. *(Pinned in Task 8.)*

---

## File Structure

- **Modify `src/settings.rs`**: P0 JSONC fields, enums (`TranscriptDensity`, `SendKey`, `PostTurnActionBar`, `WorkspaceMode`), per-field fallback, helpers.
- **Modify `src/ui/theme.rs`**: 11 Pie dual-track presets (`fn() -> String` subtitle closures) + `ThemePreviewSwatches` + legacy preset compatibility.
- **Create `src/pi_config/{mod,lock,defaults,permissions,modes,git_env}.rs`**: OS-locked (`flock`/`LockFileEx`, Windows rename retry + temp Drop guard) `pi-rs` config & Git/gh inspection layer.
- **Modify `src/pi.rs` & `src/pi_updates.rs`**: `PiFlavor` detection via `pi --help` and flavor-aware `pi update --extensions`.
- **Modify `src/platform.rs`**: external editor discovery & desktop notifications.
- **Modify `src/diff.rs`, `src/chat/checkpoint.rs`, `src/worktree.rs`**: wire Git/Diff/Worktree/Checkpoint subsystems to P0 settings.
- **Modify `src/chat/permissions.rs`, `src/chat/composer.rs`, `src/chat/tray.rs`, `src/chat/annotations.rs`, `src/chat.rs`**: kebab-case `PermissionMode` fix, composer/tray/annotation preference wiring, `RpcPayloadLog`, and live RPC permission/mode methods.
- **Create `src/app_bridge.rs` & modify `src/main.rs`, `src/hub.rs`, `src/open_url.rs`**: `AppBridge`, `RuntimeRegistry`, `HubCommand`, isolated `settings-state.json`, `cx.defer` cascade close, global `OpenSettings` / `OpenSettingsTab`.
- **Create `src/settings_ui/{mod,nav,components,theme_popover}.rs`**: standalone `SettingsWindow`, X11-safe `observe_window_appearance`, 4-group × 15-tab sidebar, `fn() -> String` bilingual search index, Setup switcher, shared banners, `FilePreviewModal` (`FileFind > FileView > FilePreviewModal > SettingsWindow` key-context stack), and sidebar theme popover.
- **Create `src/settings_ui/tabs/{mod,general,appearance,composer,shortcuts,plugins,pi_setups,remote_setups_section,providers,git,permissions,sessions}.rs`**: all 10 P0 tabs cleanly split + honest P1/P2 placeholders.
- **Modify `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`**: complete bilingual Fluent catalog entries.

---

### Task 1: Extend `Settings` JSONC Schema for P0 Preferences

**Files:**
- Modify: `src/settings.rs`

**Interfaces:**
- Consumes: existing `Settings`, `Settings::from_json`, `set_top_level_value`, `strip_jsonc` in `src/settings.rs`.
- Produces:
  - `pub enum TranscriptDensity { Comfortable, Compact }`
  - `pub enum SendKey { Return, ModReturn }`
  - `pub enum WorkspaceMode { Local, Worktree }`
  - `pub struct PostTurnActionBar { pub enabled: bool, pub review_changes: bool, pub terminal: bool }`
  - `pub const EDITOR_TAB_WIDTH_CHOICES: [u8; 3] = [2, 4, 8];`
  - `pub const CHECKPOINT_MAX_UNTRACKED_MB_CHOICES: [u32; 4] = [1, 2, 5, 10];`
  - `pub const DIFF_MAX_KB_CHOICES: [u32; 5] = [512, 1024, 2048, 5120, 10240];`
  - New fields on `Settings` matching Spec §3.5 A (`notifications_enabled`, `external_editor`, `sidecar_link_main_context`, `show_selection_action_pill`, `editor_tab_width`, `transcript_density`, `show_turn_metadata`, `reduced_motion`, `send_key`, `post_turn_action_bar`, `default_workspace_mode`, `worktree_checkout_submodules`, `checkpoint_enabled`, `checkpoint_max_untracked_mb`, `diff_ignore_whitespace`, `diff_show_raw_headers`, `diff_wrap_lines`, `diff_max_kb`, `git_executable`, `confirm_delete_session`, `record_rpc_payloads`).
  - Helpers: `Settings::checkpoint_max_untracked_bytes(&self) -> u64`, `Settings::diff_max_bytes(&self) -> u64`, `Settings::resolved_git_executable(&self) -> PathBuf`.

- [ ] **Step 1: Write failing tests in `src/settings.rs`**

Add `p0_settings_defaults_and_round_trip` and `partial_post_turn_and_invalid_numeric_fields_fall_back_per_field` *(Review Focus #1)* verifying defaults, partial `post_turn_action_bar` object merge, invalid numeric choice fallback (`99 -> 4`, `0 -> 2`, `-5 -> 2048`), and comment preservation via `set_top_level_value`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code settings::tests::partial_post_turn`
Expected: FAIL (missing types and fields).

- [ ] **Step 3: Implement P0 preference types, parsing, defaults, and helpers in `src/settings.rs`**

Implement the enums, `PostTurnActionBar::{from_json, to_json}`, choice validation, `Settings` fields, and path/byte helpers. Keep `DEFAULT_FILE` parsing equal to `Settings::default()`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code settings::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings.rs
git commit -m "feat(settings): add P0 preference keys and enums to JSONC settings"
```

---

### Task 2: Expand Built-in Theme Presets to 11 Dual-Track Palettes

**Files:**
- Modify: `src/ui/theme.rs`
- Modify: `src/settings.rs`
- Modify: `assets/languages/en.ftl`
- Modify: `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `Pie/Packages/PieCore/Sources/PieTheme/ThemePalette.swift` hex definitions for the 11 built-in dual-track themes.
- Produces:
  - `pub struct ThemePresetMeta { pub id: &'static str, pub label: &'static str, pub subtitle: fn() -> String, pub light: ThemePreviewSwatches, pub dark: ThemePreviewSwatches }` (uses `fn() -> String` with literal `t!("settings-preset-...")`!)
  - `pub struct ThemePreviewSwatches { pub background: u32, pub surface: u32, pub accent: u32, pub foreground: u32, pub user_bubble: u32, pub keyword: u32, pub string: u32 }`
  - `ui::theme::preset_metas() -> &'static [ThemePresetMeta]` (11 presets: `pie`, `pure-black`, `vesper`, `forge`, `rust`, `ink`, `geist`, `ayu`, `tokyo-night`, `catppuccin`, `emerald`, while `preset_id` / `build_ui_theme` retain backward compatibility for `neutral`, `zinc`, `slate`, `stone` and legacy `Pie Light`/`Ayu Dark`).

- [ ] **Step 1: Write failing tests in `src/ui/theme.rs`**

Assert `preset_metas().len() == 11`, `"pure-black"` dark canvas is `#000000`, every `(meta.subtitle)()` returns non-empty localized text, and legacy preset names still round-trip.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code all_eleven_pie_presets`
Expected: FAIL.

- [ ] **Step 3: Implement 11 dual-track presets, `ThemePresetMeta`, and `en.ftl` / `zh-CN.ftl` subtitle strings**

Add shadcn CSS definitions + preview swatches for all 11 presets and add literal `t!("settings-preset-*-sub")` entries to `en.ftl` and `zh-CN.ftl`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- ui::theme settings::tests::builtin i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/ui/theme.rs src/settings.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(theme): add 11 dual-track Pie theme presets and thumbnail swatches"
```

---

### Task 3: `pi_config` Foundation — OS Exclusive Lock, Atomic Patch, Defaults, Permissions & Modes

**Files:**
- Modify: `src/main.rs` (declare `mod pi_config;`)
- Create: `src/pi_config/mod.rs`
- Create: `src/pi_config/lock.rs`
- Create: `src/pi_config/defaults.rs`
- Create: `src/pi_config/permissions.rs`
- Create: `src/pi_config/modes.rs`

**Interfaces:**
- Consumes: `crate::pi::Launch`, `crate::sessions::home_directory`, `serde_json`, `libc` (Unix), `windows::Win32::Storage::FileSystem::LockFileEx` (Windows).
- Produces:
  - `pi_config::resolve_agent_dir(launch: &Launch) -> Option<PathBuf>`
  - `pi_config::settings_file(agent_dir: &Path) -> PathBuf`
  - `pi_config::config_files(agent_dir: &Path) -> Vec<(&'static str, PathBuf, bool /* previewable */)>` (`auth.json` has `previewable: false`; the other 5 have `true`)
  - `pi_config::lock::patch_json_file<F>(path: &Path, mutate: F) -> Result<Map<String, Value>, String>`
  - `pi_config::defaults::{AgentDefaults, load(agent_dir), set_thinking_level(agent_dir, Option<&str>), set_default_model(agent_dir, Option<(&str, &str)>)}`
  - `pi_config::permissions::{PermissionRuleBucket (Deny, Ask, Allow), PermissionRuleSet, StoredPermissionsConfig, normalize_mode_kebab(&str) -> Option<&'static str>, load(agent_dir), set_default_mode(agent_dir, Option<&str>), add_rule(agent_dir, bucket, &str), remove_rule(agent_dir, bucket, &str)}`
  - `pi_config::modes::{AgentModes, QueueMode (OneAtATime, All), load(agent_dir), save(agent_dir, &AgentModes)}`

- [ ] **Step 1: Write failing tests in `src/pi_config/`**

1. `lock::tests::patch_preserves_unknown_keys_and_cleans_temp_files`: patches nested key, verifies unrelated keys survive and no `.tmp` files linger.
2. `lock::tests::corrupt_or_non_object_file_fails_without_truncating` *(Review Focus #2)*: verifies invalid JSON and `[1,2]` return `Err` without altering original bytes on disk.
3. `defaults::tests::round_trip_and_clear_to_pi_default`: sets `defaultProvider`/`defaultModel` + `defaultThinkingLevel`, then clears with `None` (supporting offline reset to Pi default!).
4. `permissions::tests::normalizes_camel_and_kebab_modes_and_prunes_empty_buckets` *(Review Focus #2)*: verifies `"acceptEdits"`, `"accept_edits"`, and `"accept-edits"` all normalize and persist as `"accept-edits"`, `"dontAsk"` persists as `"dont-ask"`, duplicate rules dedup, and empty buckets/objects prune cleanly.
5. `modes::tests::round_trip_preserves_sibling_compaction_and_retry_keys`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code pi_config::`
Expected: FAIL.

- [ ] **Step 3: Implement zero-extra-crate `lock.rs` and `defaults` / `permissions` / `modes`**

- `lock.rs`: acquire exclusive advisory lock on `<path>.lock` (`libc::flock(fd, libc::LOCK_EX)` on Unix; `LockFileEx` with `LOCKFILE_EXCLUSIVE_LOCK` on Windows), parse existing object (or empty map if file absent), run `mutate`, write pretty JSON + `\n` via RAII `TempFileGuard` (auto-deletes temp file on `Drop` if not persisted) + `sync_all()` + `fs::rename` (with `3 × 15ms` retry on Windows `PermissionDenied`), `sync_all` parent dir on Unix.
- Implement `defaults.rs`, `permissions.rs` (canonical kebab-case output), and `modes.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code pi_config::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs src/pi_config/
git commit -m "feat(pi_config): add OS-locked config store for defaults, permissions, and modes"
```

---

### Task 4: `PiFlavor` Runtime Detection (`pi --help`), `pi_updates.rs` Fix & `pi_config::git_env`

**Files:**
- Modify: `src/pi.rs`
- Modify: `src/pi_updates.rs`
- Create: `src/pi_config/git_env.rs`
- Modify: `src/pi_config/mod.rs`

**Interfaces:**
- Consumes: `crate::pi::Installation`, `crate::pi_updates`, `std::process::Command`.
- Produces:
  - `pi::PiFlavor { PiRs, UpstreamJs, Unknown }` (`pub flavor: PiFlavor` on `pi::Installation`) and pure parser `pi::detect_flavor_from_help(help_stdout: &str) -> PiFlavor`.
  - `pi_updates::{supports_self_update(PiFlavor) -> bool, update_extensions_args(PiFlavor) -> &'static [&'static str]}`.
  - `pi_config::git_env::{GitEnvInfo, GhEnvInfo, DiscoveredRepo, GitRepoIdentity, probe_git(&Path) -> GitEnvInfo, probe_gh() -> GhEnvInfo, discover_child_repos(&Path, usize) -> Vec<DiscoveredRepo>, read_repo_identity(&Path, &Path) -> Option<GitRepoIdentity>, set_local_identity(&Path, &Path, &str, &str) -> Result<(), String>}`.

- [ ] **Step 1: Write failing tests in `src/pi.rs`, `src/pi_updates.rs`, and `src/pi_config/git_env.rs`**

1. `pi::tests::detect_flavor_from_help_handles_npm_pi_rs_and_upstream_js` *(Review Focus #3)*: verifies `pi-rs` `--help` output containing `--acp` / `mcp` / `plugin` returns `PiFlavor::PiRs` (independent of executable file extension/shebang), while upstream JS `pi --help` output returns `PiFlavor::UpstreamJs`.
2. `pi_updates::tests::pi_rs_never_runs_bare_self_update` *(Review Focus #3)*.
3. `pi_config::git_env::tests::discovers_child_repos_and_handles_symlink_cycles` *(Review Focus #3)*.
4. `pi_config::git_env::tests::reads_and_updates_local_git_identity`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- detect_flavor_from_help pi_rs_never_runs_bare_self_update discovers_child_repos`
Expected: FAIL.

- [ ] **Step 3: Implement `PiFlavor` via `pi --help`, `pi_updates.rs` branching, and `git_env.rs`**

- `pi.rs`: run `--help` once during `check_installation_in` (both local and `check_installation_there` via `place::run`), classify via `detect_flavor_from_help`.
- `pi_updates.rs`: skip npm `@earendil-works/pi-coding-agent` lookup when `!supports_self_update(installation.flavor)`; pass `update_extensions_args(installation.flavor)` when updating packages.
- `git_env.rs`: implement Git/gh probing, cycle-safe `discover_child_repos` (`max_depth = 2`), and local `.git/config` `user.name` / `user.email` read/write.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- pi::tests pi_updates::tests pi_config::git_env::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/pi.rs src/pi_updates.rs src/pi_config/mod.rs src/pi_config/git_env.rs
git commit -m "feat(pi): detect pi-rs via help signature and add git_env repository inspector"
```

---

### Task 5: External Editor Discovery & Cross-Platform Desktop Notifications (`src/platform.rs`)

**Files:**
- Modify: `src/platform.rs`

**Interfaces:**
- Consumes: `Settings::{external_editor, notifications_enabled}` (Task 1).
- Produces:
  - `platform::ExternalEditorDescriptor { pub id: &'static str, pub label: &'static str, pub path: PathBuf }`
  - `platform::installed_external_editors(custom: &str) -> Vec<ExternalEditorDescriptor>`
  - `platform::open_in_configured_editor(path: &Path, pref: &str)` (retaining `zed://ssh/` remote handling when `pref` is `"auto"` or `"zed"`)
  - `platform::send_desktop_notification(title: &str, body: &str)`

- [ ] **Step 1: Write failing tests in `src/platform.rs`**

Add `external_editor_resolution_handles_auto_preset_and_missing_custom_path` testing `"auto"`, preset matching, and graceful fallback when a configured custom editor path does not exist.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code external_editor_resolution`
Expected: FAIL.

- [ ] **Step 3: Implement external editor probing, `open_in_configured_editor`, and `send_desktop_notification` in `src/platform.rs`**

Probe standard install locations / `PATH` for VS Code, Cursor, Zed, Trae, Winc, Xcode (macOS), Sublime Text; update `open_in_editor` callers to pass `Settings::get(cx).external_editor` where `cx` is available (keeping `open_in_editor` as `"auto"` wrapper); implement non-blocking background desktop notification helper.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code platform::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/platform.rs
git commit -m "feat(platform): add external editor discovery and desktop notifications"
```

---

### Task 6: Wire `diff.rs`, `checkpoint.rs`, and `worktree.rs` to P0 Git Settings

**Files:**
- Modify: `src/diff.rs`
- Modify: `src/chat/checkpoint.rs`
- Modify: `src/worktree.rs`

**Interfaces:**
- Consumes: `Settings::{resolved_git_executable, diff_ignore_whitespace, diff_show_raw_headers, diff_wrap_lines, diff_max_bytes, checkpoint_enabled, checkpoint_max_untracked_bytes, worktree_checkout_submodules}` (Task 1).
- Produces:
  - `checkpoint::capture_checkpoint_with_options(workspace: &Path, session_key: &str, turn_id: usize, git: &Path, max_untracked_bytes: u64) -> Option<TurnCheckpoint>`
  - `worktree::create_with_options(workspace: &Path, branch_name: &str, git: &Path, checkout_submodules: bool) -> Result<PathBuf, String>`
  - `DiffPanel` respecting `diff_ignore_whitespace` (`-w`), `diff_show_raw_headers`, `diff_wrap_lines`, `diff_max_bytes`, and `resolved_git_executable`.

- [ ] **Step 1: Write failing tests in `src/chat/checkpoint.rs` and `src/diff.rs`**

1. `chat::checkpoint::tests::skips_untracked_files_exceeding_max_bytes` *(Review Focus #4)*: temp git repo with modified `small.txt`, 100B untracked `keep.txt`, and 2 MiB untracked `big.bin`; `max_untracked_bytes = 1 MiB`; verifies snapshot contains `small.txt` and `keep.txt`, excludes `big.bin`, and leaves real Git index untouched.
2. `diff::tests::respects_ignore_whitespace_and_max_bytes`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- skips_untracked_files_exceeding_max_bytes respects_ignore_whitespace`
Expected: FAIL.

- [ ] **Step 3: Implement parameterized Checkpoint, Worktree, and Diff options**

Stage tracked modifications via `git add -u` and filter `git ls-files --others --exclude-standard -z` by file byte size before staging into temp `GIT_INDEX_FILE`; run `git submodule update --init --recursive` on new worktrees when enabled; wire `DiffPanel` to `Settings`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- chat::checkpoint diff::tests worktree::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/diff.rs src/chat/checkpoint.rs src/worktree.rs
git commit -m "feat(git): wire diff, turn checkpoints, and worktrees to P0 settings"
```

---

### Task 7: Wire `ChatView` Preferences, Kebab-Case `PermissionMode`, Live RPC & `RpcPayloadLog`

**Files:**
- Modify: `src/chat/permissions.rs`
- Modify: `src/chat/composer.rs`
- Modify: `src/chat/tray.rs`
- Modify: `src/chat/annotations.rs`
- Modify: `src/chat.rs`

**Interfaces:**
- Consumes: Task 1 `Settings`, Task 3 `pi_config::{permissions, modes}`, Task 5 `platform::send_desktop_notification`.
- Produces:
  - Fixed `PermissionMode::{from_wire, as_wire}` supporting `"accept-edits"` / `"dont-ask"` (kebab-case canonical) alongside `"acceptEdits"` / `"dontAsk"` / snake_case aliases.
  - `chat::RpcPayloadLog` (global bounded 200-entry in-memory ring buffer gated on `Settings::record_rpc_payloads`).
  - `ChatView` cross-window control methods: `permission_mode`, `permission_rules`, `supports_permissions`, `apply_permission_mode`, `apply_permission_rule`, `refresh_permission_rules`, `session_modes`, `apply_session_mode`, `available_models_snapshot`, `workspace_preset_name`.

- [ ] **Step 1: Write failing tests in `src/chat/permissions.rs`, `src/chat/tray.rs`, and `src/chat.rs`**

1. `permissions::tests::parses_kebab_camel_and_snake_and_emits_canonical_kebab`: asserts `from_wire("accept-edits") == Some(AcceptEdits)`, `from_wire("dont-ask") == Some(DontAsk)`, `from_wire("acceptEdits") == Some(AcceptEdits)`, and `AcceptEdits.as_wire() == "accept-edits"`.
2. `chat::tests::rpc_payload_log_bounds_at_200_and_clears`.
3. `tray::tests::post_turn_bar_respects_enabled_and_per_button_flags`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- parses_kebab_camel rpc_payload_log_bounds post_turn_bar_respects`
Expected: FAIL.

- [ ] **Step 3: Implement `PermissionMode` fix, `ChatView` settings wiring, `RpcPayloadLog`, and live RPC methods**

Wire `send_key` (`Return` vs `Mod+Return`), `post_turn_action_bar`, `transcript_density`, `show_turn_metadata`, `show_selection_action_pill`, `sidecar_link_main_context`, background-turn `notifications_enabled`, `RpcPayloadLog`, and RPC commands (`get_permission_rules`, `add_permission_rule`, `remove_permission_rule`, `set_steering_mode`, `set_follow_up_mode`, `set_auto_compaction`, `set_auto_retry`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- parses_kebab_camel rpc_payload_log_bounds post_turn_bar_respects`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/chat/permissions.rs src/chat/composer.rs src/chat/tray.rs src/chat/annotations.rs src/chat.rs
git commit -m "feat(chat): add live permission/mode RPC hooks, payload log, and composer settings"
```

---

### Task 8: Cross-Window `AppBridge`, `RuntimeRegistry`, Isolated `settings-state.json` & Single-Instance `SettingsWindow` Router

**Files:**
- Create: `src/app_bridge.rs`
- Create: `src/settings_ui/mod.rs` (minimal compilable `SettingsWindow` stub with `select_tab` & X11-safe `observe_window_appearance`)
- Modify: `src/main.rs`
- Modify: `src/hub.rs`
- Modify: `src/hub/login.rs` & `src/hub/setups_page.rs` (update `OpenSettings` imports)
- Modify: `src/open_url.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `HubView`, `ChatView` helpers (Task 7), `pi::Installation`, `pi::PiFlavor`, `pi_updates::Updates`, `machine::Link`.
- Produces:
  - `SettingsTab` (15 variants, `from_slug(&str) -> SettingsTab` falling back to `General`).
  - Global actions: `OpenSettings`, `OpenSettingsTab { pub tab: SettingsTab, pub focus_key: Option<SharedString> }`.
  - `SettingsWindowState { pub width: f32, pub height: f32, pub last_tab: SettingsTab }` persisted atomically in `<app_data_dir>/settings-state.json` (completely isolated from `state.json`).
  - `Entity<RuntimeRegistry>` & `HubCommand` & `AppBridge` (`Global`), using `cx.defer(...)` to close `SettingsWindow` when `main_window` closes.

- [ ] **Step 1: Write failing tests in `src/app_bridge.rs` and `src/open_url.rs`**

1. `app_bridge::tests::settings_tab_slug_parsing_falls_back_to_general` *(Review Focus #5)*.
2. `app_bridge::tests::window_router_prevents_duplicates_and_schedules_deferred_cascade_close` *(Review Focus #5)*.
3. `app_bridge::tests::settings_state_json_round_trips_without_touching_hub_state_json` *(Review Focus #5)*.
4. `open_url::tests::parses_settings_deep_link` *(Review Focus #5)*.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- app_bridge::tests open_url::tests::parses_settings_deep_link`
Expected: FAIL.

- [ ] **Step 3: Implement `src/app_bridge.rs`, minimal `SettingsWindow` stub, and wire `main.rs` / `hub.rs` / `open_url.rs`**

Register global `OpenSettings` / `OpenSettingsTab` in `main.rs`, mirror `HubView` runtime snapshots into `RuntimeRegistry`, dispatch `HubCommand`, cascade-close Settings via `cx.defer`, and route `OpenSettings` / `/login` / `pi-code://settings/<tab>` to the single-instance `SettingsWindow`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- app_bridge::tests open_url::tests i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/app_bridge.rs src/settings_ui/mod.rs src/main.rs src/hub.rs src/hub/login.rs src/hub/setups_page.rs src/open_url.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): add AppBridge global state and single-instance SettingsWindow router"
```

---

### Task 9: `settings_ui` Shell — Navigation, Bilingual Search (`fn() -> String`), Setup Switcher & `FilePreviewModal`

**Files:**
- Modify: `src/settings_ui/mod.rs`
- Create: `src/settings_ui/nav.rs`
- Create: `src/settings_ui/components.rs`
- Create: `src/settings_ui/tabs/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `AppBridge`, `RuntimeRegistry`, `SettingsTab` (Task 8), `FileView` (`src/file_view.rs`), `window_frame::decorate`.
- Produces:
  - Full `SettingsWindow` shell (three-platform frame/titlebar, Setup switcher, remote-project fallback banner, `⌘F` search focus, `⌘W` close, layered `key_context` stack `FileFind > FileView > FilePreviewModal > SettingsWindow`).
  - `SettingSearchEntry` using `title: fn() -> String` & `description: fn() -> String` closures wrapping literal `t!("...")`, `search_settings(&str)`, `max_content_width(SettingsTab) -> f32`.
  - Shared primitives (`SettingsLayoutTier`, `settings_section`, `settings_row`, `settings_adaptive_bar`, `settings_reload_banner`, `settings_untrusted_banner`, `settings_remote_fallback_banner`, `settings_placeholder_page`, `FilePreviewModal`).

- [ ] **Step 1: Write failing tests in `src/settings_ui/nav.rs` and `src/settings_ui/components.rs`**

1. `every_tab_has_group_distinct_icon_width_and_search_entries`.
2. `bilingual_search_matches_english_and_chinese_keywords` (`"worktree"`, `"hashline"`, `"deny"`, `"权限"`).
3. `layout_tier_breakpoints` (`579. -> Compact`, `580. -> Regular`, `860. -> Wide`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code settings_ui::`
Expected: FAIL.

- [ ] **Step 3: Implement `src/settings_ui/{mod,nav,components}.rs`, `tabs/mod.rs`, and `.ftl` strings**

Implement the split-view shell, `fn() -> String` search index + 1.2s section highlight, `FilePreviewModal` embedding `Entity<FileView>` with explicit `key_context` isolation so `⌘F`/`Esc` inside `FileView` find bar work naturally before closing modal/window, and P1/P2 placeholder cards.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui:: i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/ assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): build SettingsWindow shell, bilingual search, and FileView preview modal"
```

---

### Task 10: Personal Tabs (`General`, `Appearance`, `Composer`, `Shortcuts`) + Sidebar Theme Popover

**Files:**
- Create: `src/settings_ui/tabs/general.rs`
- Create: `src/settings_ui/tabs/appearance.rs`
- Create: `src/settings_ui/tabs/composer.rs`
- Create: `src/settings_ui/tabs/shortcuts.rs`
- Create: `src/settings_ui/theme_popover.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/keys.rs` (`ShortcutCatalogEntry` with `title: fn() -> String`)
- Modify: `src/hub.rs` (mount sidebar footer theme button + `SidebarThemePopover`)
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: Task 1 `Settings`, Task 2 `preset_metas`, Task 3 `pi_config::defaults`, Task 5 `installed_external_editors`, Task 9 `settings_ui::components`.
- Produces: complete `General`, `Appearance`, `Composer` (including offline **"Pi Default (clear override)"** option when `available_models` is empty), `Shortcuts`, and `SidebarThemePopover`.

- [ ] **Step 1: Write failing tests in `src/keys.rs`, `src/settings_ui/tabs/shortcuts.rs`, and `src/settings_ui/tabs/composer.rs`**

1. `keys::tests::shortcut_catalog_covers_core_actions_and_translates_platforms`.
2. `shortcuts::tests::filter_matches_title_and_shortcut_hint`.
3. `composer::tests::model_options_always_include_pi_default_reset_even_when_offline`: verifies that when `available_models` is empty and disk has `Some(("openai", "bad-model"))`, options still contain both the saved model label and the `"Pi default"` clear option (`None`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- shortcut_catalog model_options_always_include_pi_default`
Expected: FAIL.

- [ ] **Step 3: Implement Personal tabs, shortcut catalog, sidebar theme popover, and `.ftl` strings**

Ensure all `TextInput` fields (`ui_font_family`, `buffer_font_family`, custom editor) commit only on submit/blur.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- keys::tests settings_ui:: i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/keys.rs src/hub.rs src/settings_ui/ assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Personal tabs and sidebar theme quick-switcher"
```

---

### Task 11: `Pi & Setups` Tab — Local Setups, Flavor-Aware Updates, Trust, Config Files & Unified Diagnostics

**Files:**
- Create: `src/settings_ui/tabs/pi_setups.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/hub/setups_page.rs` (retain sidebar project setup tag & right-click project menu; move Settings list rendering to `pi_setups.rs`)
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `AppBridge`, `RuntimeRegistry`, `trust` (`src/trust.rs`), `pi_config::config_files`, `pi_updates`, `chat::RpcPayloadLog`.
- Produces: `Pi & Setups` tab with Default + Local `pi_setups` CRUD (on-submit/blur), `PiFlavor` & compatibility badges, flavor-aware Update / Update Extensions (`pi update --extensions` on `pi-rs`) + install log modal, Trusted Projects table (`Trust`/`Untrust`/`Forget`), 6 Configuration Files (`auth.json` Reveal-only, others `FilePreviewModal` + Reveal), and unified Diagnostics (`record_rpc_payloads` + `View Payload Log` modal + `Clear`).

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/pi_setups.rs`**

1. `auth_json_is_never_previewable`.
2. `setup_name_validation_rejects_empty_and_case_insensitive_duplicates`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- auth_json_is_never_previewable setup_name_validation_rejects`
Expected: FAIL.

- [ ] **Step 3: Implement `pi_setups.rs` (local setups, updates, trust, config files, diagnostics) and `.ftl` strings**

Leave a clean slot in `pi_setups.rs` where Task 12 mounts the SSH `remote_setups` section.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::pi_setups i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/pi_setups.rs src/settings_ui/tabs/mod.rs src/hub/setups_page.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Pi & Setups tab with trust manager and unified diagnostics"
```

---

### Task 12: Migrate SSH `remote_setups` Management UI into `Pi & Setups`

**Files:**
- Create: `src/settings_ui/tabs/remote_setups_section.rs`
- Modify: `src/settings_ui/tabs/pi_setups.rs`
- Modify: `src/hub/remote_setups.rs` (keep SSH connection watchers & sidebar remote project groups in `HubView`; remove old inline Settings rendering)

**Interfaces:**
- Consumes: `Settings::remote_setups`, `RuntimeRegistry` (`machine::Link` & remote `InstallationState`), `HubCommand::ReconnectRemoteHost`.
- Produces: full SSH `remote_setups` CRUD inside `Pi & Setups` (add host, edit `name`/`host`/`agent_dir`/`executable` on submit/blur, remove, live connection status, reconnect) with zero regression.

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/remote_setups_section.rs`**

Add `remote_setup_edits_preserve_projects_env_and_args_and_reject_duplicate_names` verifying editing `name`/`host`/`agent_dir`/`executable` preserves existing `projects`, `env`, and `args` on the `PiSetup` entry and rejects names colliding with local `pi_setups`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p pi-code remote_setup_edits_preserve`
Expected: FAIL.

- [ ] **Step 3: Implement `remote_setups_section.rs` and mount inside `pi_setups.rs`**

Clean up dead Settings-rendering methods from `src/hub/remote_setups.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- remote_setup_edits_preserve setups::tests i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/remote_setups_section.rs src/settings_ui/tabs/pi_setups.rs src/hub/remote_setups.rs
git commit -m "refactor(setups): migrate SSH remote setups UI into SettingsWindow"
```

---

### Task 13: `Providers` (`pi auth` PTY Controller) & `Plugins & Packages` (`App Plugins` Track)

**Files:**
- Create: `src/settings_ui/tabs/providers.rs`
- Create: `src/settings_ui/tabs/plugins.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `src/hub/login.rs` (extract standalone `ProviderAuthController` GPUI entity usable in `SettingsWindow`, supporting `/login [provider]` deep-link trigger)
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `pi_auth`, `RuntimeRegistry` (both local and SSH remote setups), `PluginRegistry`, `plugins::settings::{PluginSetting, SettingKind}`.
- Produces:
  - `Providers` tab with local + SSH remote Setup switcher, filterable `pi auth` list, interactive PTY login/API-key flow, logout, CLI-only Repair (`pi auth logout` -> re-login; `Reveal auth.json` on parse error), and P1 Custom Providers callout.
  - `Plugins & Packages` tab with 3-track switcher (`App Plugins` fully functional with `contributes.settings` controls + folder open + reload; `Pi Native Plugins` & `Pi JS Packages` P1 placeholders).

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/providers.rs` and `src/settings_ui/tabs/plugins.rs`**

1. `invalid_provider_exposes_cli_repair_without_direct_file_write`.
2. `app_plugin_setting_validation_reverts_out_of_range_numbers`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- invalid_provider_exposes_cli_repair app_plugin_setting_validation`
Expected: FAIL.

- [ ] **Step 3: Extract `ProviderAuthController` into `providers.rs`, implement `plugins.rs`, and add `.ftl` strings**

Ensure `/login` and `/logout` slash commands in `ChatView` open `SettingsWindow` on `SettingsTab::Providers` and start/focus the requested provider login.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::providers settings_ui::tabs::plugins plugins::settings i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/providers.rs src/settings_ui/tabs/plugins.rs src/settings_ui/tabs/mod.rs src/hub/login.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Providers auth tab and App Plugins settings tab"
```

---

### Task 14: Coding Tabs (`Git`, `Permissions`, `Sessions`)

**Files:**
- Create: `src/settings_ui/tabs/git.rs`
- Create: `src/settings_ui/tabs/permissions.rs`
- Create: `src/settings_ui/tabs/sessions.rs`
- Modify: `src/settings_ui/tabs/mod.rs`
- Modify: `assets/languages/en.ftl` & `assets/languages/zh-CN.ftl`

**Interfaces:**
- Consumes: `Settings` (Task 1), `pi_config::{permissions, modes, git_env}` (Tasks 3–4), `AppBridge` / `RuntimeRegistry` / `HubCommand` (Task 8), `settings_ui::components` (Task 9).
- Produces: complete P0 implementations of `Git`, `Permissions`, and `Sessions`.

- [ ] **Step 1: Write failing tests in `src/settings_ui/tabs/permissions.rs` and `src/settings_ui/tabs/sessions.rs`**

1. `permissions::tests::rule_input_validation_trims_and_rejects_empty`.
2. `sessions::tests::effective_modes_prefer_live_chat_over_stored_disk_config`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p pi-code -- rule_input_validation_trims effective_modes_prefer_live_chat`
Expected: FAIL.

- [ ] **Step 3: Implement `git.rs`, `permissions.rs`, `sessions.rs`, and `.ftl` strings**

- `git.rs`: Worktrees & Checkpoints, Diff Viewer, Git executable + `Verify`, GitHub CLI (`gh`) + `Verify`, Current / Discovered child `.git` repos + `Edit Local…` commit identity modal.
- `permissions.rs`: Default mode (`pi_config::permissions`), Active session live RPC mode (`Legacy Pi` fallback), `Deny > Ask > Allow` declarative rules (live RPC `persist: true` when connected, offline `pi_config::permissions` otherwise).
- `sessions.rs`: `Steering`, `Follow-up`, `Auto-compaction`, `Auto-retry` (live RPC + offline `pi_config::modes`), `confirm_delete_session`, read-only sessions folder `Reveal`, hidden sessions count + `Restore Hidden Sessions`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p pi-code -- settings_ui::tabs::git settings_ui::tabs::permissions settings_ui::tabs::sessions i18n::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/settings_ui/tabs/git.rs src/settings_ui/tabs/permissions.rs src/settings_ui/tabs/sessions.rs src/settings_ui/tabs/mod.rs assets/languages/en.ftl assets/languages/zh-CN.ftl
git commit -m "feat(settings): implement Git, Permissions, and Sessions tabs"
```

---

### Task 15: Final Bilingual Audit, Clippy & End-to-End Multi-Window Verification

**Files:**
- Modify (if needed): `assets/languages/en.ftl`, `assets/languages/zh-CN.ftl`, any clippy cleanups in `src/settings_ui/` or `src/pi_config/`

**Interfaces:**
- Consumes: Tasks 1–14 deliverables.
- Produces: clean passing test & clippy suite on `pi-code` and verified multi-window behavior.

- [ ] **Step 1: Run full `pi-code` unit test suite (including strict `en` + `zh-CN` Fluent checks)**

Run: `cargo test -p pi-code`
Expected: PASS (0 failures across all unit tests and `i18n::tests`).

- [ ] **Step 2: Run Clippy on `pi-code`**

Run: `cargo clippy -p pi-code --tests`
Expected: 0 errors, 0 new warnings.

- [ ] **Step 3: Verify `cargo-about` dependency license gate remains clean**

Run: `if command -v cargo-about >/dev/null 2>&1; then cargo about generate about.hbs >/dev/null; fi`
Expected: exit code 0 (zero new unlicensed dependencies introduced in P0).

- [ ] **Step 4: Execute macOS multi-window smoke checklist**

Verify:
- `⌘,` opens single-instance `SettingsWindow` (`940×680`), repeating `⌘,` focuses without duplicating, bounds/tab persist in `settings-state.json` even after toggling projects in Main (`state.json`);
- Theme & font edits repaint Main and Settings windows simultaneously;
- Cross-tab search (`⌘F` -> `"worktree"` / `"权限"`) jumps & highlights target section; inside `FilePreviewModal`, `⌘F` searches file text and `Esc` unwinds `FileFind -> FilePreviewModal -> SettingsWindow`;
- Live Permission Mode & rule edits sync immediately with active `ChatView` and write canonical kebab-case to `<agent_dir>/settings.json`;
- SSH `remote_setups` CRUD and `Providers` `pi auth` work with zero regression;
- Closing Settings (`⌘W`) refocuses Main; closing Main cleanly closes Settings without panic.
