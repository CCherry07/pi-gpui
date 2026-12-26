//! App settings, as in Zed: a JSON file (comments and trailing commas
//! allowed) is the source of truth. The app watches it and applies changes
//! as soon as it is saved, so a person, the Settings page or a pi agent can
//! all edit it. The Settings page rewrites only the value it changes and
//! keeps everything else, comments included.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui::{App, Global, Pixels, SharedString, Task, px};
use serde_json::Value;

use crate::pi::Launch;
use crate::platform;
use crate::setups::{PiSetup, SetupKey};
use crate::ui::theme as ui_theme;

const THEME_SYSTEM: &str = "system";
const THEME_DARK: &str = "dark";
const THEME_LIGHT: &str = "light";
const LEGACY_PIE_DARK: &str = "Pie Dark";
const LEGACY_PIE_LIGHT: &str = "Pie Light";
const LEGACY_AYU_DARK: &str = "Ayu Dark";
const LEGACY_AYU_LIGHT: &str = "Ayu Light";
#[cfg(target_os = "macos")]
pub const DEFAULT_BUFFER_FONT: &str = "SF Mono";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_BUFFER_FONT: &str = "JetBrains Mono NL";
const BUNDLED_BUFFER_FONT: &str = "JetBrains Mono NL";
/// Ships with macOS; used when the configured code font is missing.
const FALLBACK_BUFFER_FONT: &str = "Menlo";
const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// The range of the text sizes, in pixels.
pub const MIN_FONT_SIZE: f32 = 8.;
pub const MAX_FONT_SIZE: f32 = 32.;
/// The range of `ui_font_scale`. The interface was looked at from end to end
/// at both bounds; widths do not scale (see `ui::scale`), so look at it again
/// before raising the maximum.
pub const MIN_UI_SCALE: f32 = 0.8;
pub const MAX_UI_SCALE: f32 = 2.0;

/// `content_max_width` when it is not set.
pub const DEFAULT_CONTENT_WIDTH: f32 = 820.;
/// The value of `content_max_width` that removes the limit.
pub const CONTENT_WIDTH_FULL: &str = "full";

pub const EDITOR_TAB_WIDTH_CHOICES: [u8; 3] = [2, 4, 8];
pub const CHECKPOINT_MAX_UNTRACKED_MB_CHOICES: [u32; 4] = [1, 2, 5, 10];
pub const DIFF_MAX_KB_CHOICES: [u32; 5] = [512, 1024, 2048, 5120, 10240];

#[cfg(target_os = "macos")]
const DEFAULT_FILE: &str = r#"// Pi Code settings.
//
// This file is the source of truth: the app applies changes as soon as it is
// saved, and the Settings page (⌘, or Ctrl+,) writes here too.
// Comments and trailing commas are allowed.
{
  // "system" follows the system light or dark mode with Pie. Use a
  // built-in gpuicn palette ("pie", "neutral", "zinc", "slate", "stone")
  // with an optional mode prefix: "system:zinc", "light:slate", "dark:stone",
  // "light", or "dark".
  "theme": "system",

  // Language of the interface: "system" follows the languages of your system,
  // or a code: "en", "zh-CN", "uk", "be", "pl", "ru", "de", "es", "fr",
  // "pt-BR", "ja", or that of a file in the languages folder.
  "language": "system",

  // New versions of the app: "auto" downloads them in the background and
  // offers to restart, "ask" shows that there is one and downloads it when
  // you click, "off" does not look for them; Check for Updates still does,
  // and then asks. pi and its extensions are only updated when you click.
  "auto_update": "auto",

  // pi setups: a pi of its own for some projects, for example one agent
  // folder (accounts, settings, extensions) per Claude subscription. A
  // project that is in no setup runs on the default pi. Settings edits the
  // name, the agent folder and the pi; "env" and "args" are set here.
  // "pi_setups": [
  //   { "name": "Work", "agent_dir": "~/.pi/work", "projects": ["~/code/acme"] },
  //   {
  //     "name": "Personal",
  //     "agent_dir": "~/.pi/personal",
  //     "executable": "/opt/pi/bin/pi",
  //     "env": { "HTTPS_PROXY": "http://proxy:3128" },
  //     "args": ["--no-mcp"],
  //     "projects": ["~/code/blog"]
  //   }
  // ],

  // Setups on other machines: pi runs there, reached with "ssh <host>" (a
  // name from ~/.ssh/config or user@address; signing in must work without a
  // password). The folders are on that machine, and pi goes on working when
  // the app is closed. "agent_dir", "executable", "env" and "args" work as
  // above, with paths of that machine.
  // "remote_setups": [
  //   { "name": "Server", "host": "me@example.com", "projects": ["~/code/site"] }
  // ],

  // Font of the interface. ".SystemUIFont" is the system font.
  "ui_font_family": ".SystemUIFont",

  // Text size of messages and answers, in pixels.
  "agent_font_size": 14,

  // When scrollbars show: "system" (on macOS as set in System Settings, on
  // Windows and Linux always), "always" or "never".
  "scrollbar": "system",

  // Where files opened from the Files panel open: "tabs" in the main tab bar
  // or "pane" in a pane of their own next to the main area.
  "file_tabs": "tabs",

  // The bar at the bottom of the window with the model, its context and the
  // limits of the plan: "show" or "hide".
  "status_bar": "show",

  // Widest the messages and the message field get, in pixels, or "full" to
  // use the whole width of the window.
  "content_max_width": 820,

  // Size of the interface, from 0.8 to 2: 1.2 makes its text, icons and
  // rows a fifth bigger. Messages and code keep their own sizes
  // ("agent_font_size", "buffer_font_size").
  // "ui_font_scale": 1,

  // Font of code blocks, tool output and inline code, and text size of
  // code blocks and open files. SF Mono (macOS) and JetBrains Mono NL are
  // available out of the box; another missing font falls back to Menlo.
  "buffer_font_family": "SF Mono",
  "buffer_font_size": 13,
}
"#;

#[cfg(not(target_os = "macos"))]
const DEFAULT_FILE: &str = r#"// Pi Code settings.
//
// This file is the source of truth: the app applies changes as soon as it is
// saved, and the Settings page (⌘, or Ctrl+,) writes here too.
// Comments and trailing commas are allowed.
{
  // "system" follows the system light or dark mode with Pie. Use a
  // built-in gpuicn palette ("pie", "neutral", "zinc", "slate", "stone")
  // with an optional mode prefix: "system:zinc", "light:slate", "dark:stone",
  // "light", or "dark".
  "theme": "system",

  // Language of the interface: "system" follows the languages of your system,
  // or a code: "en", "zh-CN", "uk", "be", "pl", "ru", "de", "es", "fr",
  // "pt-BR", "ja", or that of a file in the languages folder.
  "language": "system",

  // New versions of the app: "auto" downloads them in the background and
  // offers to restart, "ask" shows that there is one and downloads it when
  // you click, "off" does not look for them; Check for Updates still does,
  // and then asks. pi and its extensions are only updated when you click.
  "auto_update": "auto",

  // pi setups: a pi of its own for some projects, for example one agent
  // folder (accounts, settings, extensions) per Claude subscription. A
  // project that is in no setup runs on the default pi. Settings edits the
  // name, the agent folder and the pi; "env" and "args" are set here.
  // "pi_setups": [
  //   { "name": "Work", "agent_dir": "~/.pi/work", "projects": ["~/code/acme"] },
  //   {
  //     "name": "Personal",
  //     "agent_dir": "~/.pi/personal",
  //     "executable": "/opt/pi/bin/pi",
  //     "env": { "HTTPS_PROXY": "http://proxy:3128" },
  //     "args": ["--no-mcp"],
  //     "projects": ["~/code/blog"]
  //   }
  // ],

  // Setups on other machines: pi runs there, reached with "ssh <host>" (a
  // name from ~/.ssh/config or user@address; signing in must work without a
  // password). The folders are on that machine, and pi goes on working when
  // the app is closed. "agent_dir", "executable", "env" and "args" work as
  // above, with paths of that machine.
  // "remote_setups": [
  //   { "name": "Server", "host": "me@example.com", "projects": ["~/code/site"] }
  // ],

  // Font of the interface. ".SystemUIFont" is the system font.
  "ui_font_family": ".SystemUIFont",

  // Text size of messages and answers, in pixels.
  "agent_font_size": 14,

  // When scrollbars show: "system" (on macOS as set in System Settings, on
  // Windows and Linux always), "always" or "never".
  "scrollbar": "system",

  // Where files opened from the Files panel open: "tabs" in the main tab bar
  // or "pane" in a pane of their own next to the main area.
  "file_tabs": "tabs",

  // How model thinking/reasoning blocks are displayed: "hidden", "summary"
  // (collapsed by default with expandable steps), or "expanded".
  "thinking_display": "summary",

  // Widest the messages and the message field get, in pixels, or "full" to
  // use the whole width of the window.
  "content_max_width": 820,

  // Size of the interface, from 0.8 to 2: 1.2 makes its text, icons and
  // rows a fifth bigger. Messages and code keep their own sizes
  // ("agent_font_size", "buffer_font_size").
  // "ui_font_scale": 1,

  // Font of code blocks, tool output and inline code, and text size of
  // code blocks and open files. JetBrains Mono NL comes with the app;
  // another font that is not installed falls back to Menlo.
  "buffer_font_family": "JetBrains Mono NL",
  "buffer_font_size": 13,
}
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: String,
    pub active_custom_theme: Option<String>,
    pub theme_overrides: ui_theme::ThemeOverrides,
    /// `"system"` or a language code such as `"uk"` (see `i18n`).
    pub language: String,
    pub ui_font_family: SharedString,
    pub agent_font_size: f32,
    /// Widest the transcript column gets; `None` is the whole window.
    pub content_max_width: Option<f32>,
    pub buffer_font_family: SharedString,
    pub buffer_font_size: f32,
    /// Multiplier of the interface: its text, icons and the rows and
    /// controls that hold them. Message and code text keep the sizes of
    /// `agent_font_size` and `buffer_font_size`. Applied by [`Self::ui_px`].
    pub ui_font_scale: f32,
    pub scrollbar: ScrollbarShow,
    pub file_tabs: FileTabsPlacement,
    pub thinking_display: ThinkingDisplayMode,
    pub status_bar: StatusBar,
    pub auto_update: AutoUpdate,
    pub notifications_enabled: bool,
    pub external_editor: String,
    pub sidecar_link_main_context: bool,
    pub show_selection_action_pill: bool,
    pub editor_tab_width: u8,
    pub transcript_density: TranscriptDensity,
    pub show_turn_metadata: bool,
    pub reduced_motion: Option<bool>,
    pub send_key: SendKey,
    pub post_turn_action_bar: PostTurnActionBar,
    pub default_workspace_mode: WorkspaceMode,
    pub worktree_checkout_submodules: bool,
    pub checkpoint_enabled: bool,
    pub checkpoint_max_untracked_mb: u32,
    pub diff_ignore_whitespace: bool,
    pub diff_show_raw_headers: bool,
    pub diff_wrap_lines: bool,
    pub diff_max_kb: u32,
    pub git_executable: String,
    pub confirm_delete_session: bool,
    pub record_rpc_payloads: bool,
    /// Custom keyboard shortcut overrides (`action_id -> canonical gpui binding`).
    pub keybindings: BTreeMap<String, String>,
    /// Plugin settings: top-level `"<plugin id>.<key>"` values, checked
    /// against each plugin's declarations where they are used.
    pub plugin_values: serde_json::Map<String, Value>,
    /// How pi runs for the projects that do not use the default pi.
    pub pi_setups: Vec<PiSetup>,
    /// Setups on other machines; their projects are paths there.
    pub remote_setups: Vec<PiSetup>,
    /// What is wrong with entries of `pi_setups` and `remote_setups`.
    pub pi_setup_problems: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: THEME_SYSTEM.to_string(),
            active_custom_theme: None,
            theme_overrides: ui_theme::ThemeOverrides::default(),
            language: crate::i18n::SYSTEM.to_string(),
            ui_font_family: ".SystemUIFont".into(),
            agent_font_size: 14.,
            content_max_width: Some(DEFAULT_CONTENT_WIDTH),
            buffer_font_family: DEFAULT_BUFFER_FONT.into(),
            buffer_font_size: 13.,
            ui_font_scale: 1.,
            scrollbar: ScrollbarShow::System,
            file_tabs: FileTabsPlacement::Tabs,
            thinking_display: ThinkingDisplayMode::Summary,
            status_bar: StatusBar::Show,
            auto_update: AutoUpdate::Auto,
            notifications_enabled: false,
            external_editor: "auto".to_string(),
            sidecar_link_main_context: true,
            show_selection_action_pill: true,
            editor_tab_width: 4,
            transcript_density: TranscriptDensity::Comfortable,
            show_turn_metadata: true,
            reduced_motion: None,
            send_key: SendKey::Return,
            post_turn_action_bar: PostTurnActionBar::default(),
            default_workspace_mode: WorkspaceMode::Local,
            worktree_checkout_submodules: true,
            checkpoint_enabled: true,
            checkpoint_max_untracked_mb: 2,
            diff_ignore_whitespace: false,
            diff_show_raw_headers: false,
            diff_wrap_lines: true,
            diff_max_kb: 2048,
            git_executable: String::new(),
            confirm_delete_session: true,
            record_rpc_payloads: false,
            keybindings: BTreeMap::new(),
            plugin_values: serde_json::Map::new(),
            pi_setups: Vec::new(),
            remote_setups: Vec::new(),
            pi_setup_problems: Vec::new(),
        }
    }
}

impl Global for Settings {}

impl Settings {
    pub fn get(cx: &App) -> &Settings {
        cx.global::<Settings>()
    }

    /// Unknown or invalid values fall back to defaults one by one, so a typo
    /// in one setting does not reset the others.
    fn from_json(value: &Value) -> Self {
        let defaults = Self::default();
        let (pi_setups, mut pi_setup_problems) = crate::setups::parse(&value["pi_setups"]);
        let (remote_setups, problems) =
            crate::setups::parse_remote(&value["remote_setups"], &pi_setups);
        pi_setup_problems.extend(problems);
        let text = |key: &str, fallback: SharedString| {
            value[key]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map_or(fallback, |text| SharedString::from(text.to_string()))
        };
        let size = |key: &str, fallback: f32| {
            value[key]
                .as_f64()
                .map(|size| (size as f32).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE))
                .unwrap_or(fallback)
        };
        Self {
            // Any name: custom themes are looked up when the theme is applied.
            theme: value["theme"]
                .as_str()
                .map(str::trim)
                .filter(|theme| !theme.is_empty())
                .map_or(defaults.theme, str::to_string),
            active_custom_theme: value["active_custom_theme"]
                .as_str()
                .map(str::trim)
                .filter(|slug| !slug.is_empty())
                .map(str::to_string),
            theme_overrides: ui_theme::ThemeOverrides::from_json(&value["theme_overrides"]),
            // Any code: the languages are looked up when it is applied.
            language: text("language", defaults.language.into()).to_string(),
            ui_font_family: text("ui_font_family", defaults.ui_font_family),
            agent_font_size: size("agent_font_size", defaults.agent_font_size),
            content_max_width: match &value["content_max_width"] {
                Value::String(text) if text.trim().eq_ignore_ascii_case(CONTENT_WIDTH_FULL) => None,
                // Narrower than this the composer's controls no longer fit.
                Value::Number(width) => width
                    .as_f64()
                    .map(|width| (width as f32).clamp(400., 10_000.))
                    .or(defaults.content_max_width),
                _ => defaults.content_max_width,
            },
            buffer_font_family: text("buffer_font_family", defaults.buffer_font_family),
            buffer_font_size: size("buffer_font_size", defaults.buffer_font_size),
            ui_font_scale: value["ui_font_scale"]
                .as_f64()
                .map(|scale| (scale as f32).clamp(MIN_UI_SCALE, MAX_UI_SCALE))
                .unwrap_or(defaults.ui_font_scale),
            scrollbar: value["scrollbar"]
                .as_str()
                .and_then(ScrollbarShow::from_setting)
                .unwrap_or(defaults.scrollbar),
            file_tabs: value["file_tabs"]
                .as_str()
                .and_then(FileTabsPlacement::from_setting)
                .unwrap_or(defaults.file_tabs),
            thinking_display: value["thinking_display"]
                .as_str()
                .and_then(ThinkingDisplayMode::from_setting)
                .unwrap_or(defaults.thinking_display),
            status_bar: value["status_bar"]
                .as_str()
                .and_then(StatusBar::from_setting)
                .unwrap_or(defaults.status_bar),
            auto_update: value["auto_update"]
                .as_str()
                .and_then(AutoUpdate::from_setting)
                .unwrap_or(defaults.auto_update),
            notifications_enabled: value["notifications_enabled"]
                .as_bool()
                .unwrap_or(defaults.notifications_enabled),
            external_editor: value["external_editor"]
                .as_str()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map_or(defaults.external_editor, str::to_string),
            sidecar_link_main_context: value["sidecar_link_main_context"]
                .as_bool()
                .unwrap_or(defaults.sidecar_link_main_context),
            show_selection_action_pill: value["show_selection_action_pill"]
                .as_bool()
                .unwrap_or(defaults.show_selection_action_pill),
            editor_tab_width: value["editor_tab_width"]
                .as_u64()
                .and_then(|v| u8::try_from(v).ok())
                .filter(|v| EDITOR_TAB_WIDTH_CHOICES.contains(v))
                .unwrap_or(defaults.editor_tab_width),
            transcript_density: value["transcript_density"]
                .as_str()
                .and_then(TranscriptDensity::from_setting)
                .unwrap_or(defaults.transcript_density),
            show_turn_metadata: value["show_turn_metadata"]
                .as_bool()
                .unwrap_or(defaults.show_turn_metadata),
            reduced_motion: value["reduced_motion"].as_bool(),
            send_key: value["send_key"]
                .as_str()
                .and_then(SendKey::from_setting)
                .unwrap_or(defaults.send_key),
            post_turn_action_bar: PostTurnActionBar::from_json(&value["post_turn_action_bar"]),
            default_workspace_mode: value["default_workspace_mode"]
                .as_str()
                .and_then(WorkspaceMode::from_setting)
                .unwrap_or(defaults.default_workspace_mode),
            worktree_checkout_submodules: value["worktree_checkout_submodules"]
                .as_bool()
                .unwrap_or(defaults.worktree_checkout_submodules),
            checkpoint_enabled: value["checkpoint_enabled"]
                .as_bool()
                .unwrap_or(defaults.checkpoint_enabled),
            checkpoint_max_untracked_mb: value["checkpoint_max_untracked_mb"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| CHECKPOINT_MAX_UNTRACKED_MB_CHOICES.contains(v))
                .unwrap_or(defaults.checkpoint_max_untracked_mb),
            diff_ignore_whitespace: value["diff_ignore_whitespace"]
                .as_bool()
                .unwrap_or(defaults.diff_ignore_whitespace),
            diff_show_raw_headers: value["diff_show_raw_headers"]
                .as_bool()
                .unwrap_or(defaults.diff_show_raw_headers),
            diff_wrap_lines: value["diff_wrap_lines"]
                .as_bool()
                .unwrap_or(defaults.diff_wrap_lines),
            diff_max_kb: value["diff_max_kb"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| DIFF_MAX_KB_CHOICES.contains(v))
                .unwrap_or(defaults.diff_max_kb),
            git_executable: value["git_executable"]
                .as_str()
                .map(str::trim)
                .map_or(defaults.git_executable, str::to_string),
            confirm_delete_session: value["confirm_delete_session"]
                .as_bool()
                .unwrap_or(defaults.confirm_delete_session),
            record_rpc_payloads: value["record_rpc_payloads"]
                .as_bool()
                .unwrap_or(defaults.record_rpc_payloads),
            keybindings: value["keybindings"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, v)| {
                    let id = k.trim();
                    if id.is_empty() {
                        return None;
                    }
                    let raw = v.as_str()?;
                    let normalized = crate::keys::normalize_binding_input(raw).ok()?;
                    Some((id.to_string(), normalized))
                })
                .collect(),
            plugin_values: value
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(key, _)| key.contains('.'))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            pi_setups,
            remote_setups,
            pi_setup_problems,
        }
    }

    /// The setup `project` runs on: its name, or `None` for the default one.
    pub fn setup_key(&self, project: &Path) -> SetupKey {
        let setups = if crate::remote_path::is_remote(project) {
            &self.remote_setups
        } else {
            &self.pi_setups
        };
        crate::setups::of_project(setups, project).map(|setup| setup.name.clone())
    }

    /// Every setup of `settings.json`, the local ones first.
    pub fn all_setups(&self) -> impl Iterator<Item = &PiSetup> {
        self.pi_setups.iter().chain(&self.remote_setups)
    }

    /// How the setup `key` runs pi. A setup that is gone from the file runs
    /// as the default one.
    pub fn launch(&self, key: &SetupKey) -> Launch {
        crate::setups::named(&self.pi_setups, key)
            .or_else(|| crate::setups::named(&self.remote_setups, key))
            .map(|setup| setup.launch.clone())
            .unwrap_or_default()
    }

    /// Line height for transcript text. Like `agent_font_size`, not scaled
    /// by `ui_font_scale`.
    pub fn agent_line_height(&self) -> f32 {
        (self.agent_font_size * 1.5).round()
    }

    /// Line height for code. Like `buffer_font_size`, not scaled by
    /// `ui_font_scale`.
    pub fn buffer_line_height(&self) -> f32 {
        (self.buffer_font_size * 1.618).round()
    }

    /// An interface size, written for scale 1, at `ui_font_scale`. The only
    /// place the scale is multiplied in; `ui::scale` says what goes through
    /// it. Render code calls it as `ui_px(value, cx)`.
    pub fn ui_px(&self, value: f32) -> Pixels {
        px(value * self.ui_font_scale)
    }

    pub fn checkpoint_max_untracked_bytes(&self) -> u64 {
        u64::from(self.checkpoint_max_untracked_mb.max(1)) * 1024 * 1024
    }

    pub fn diff_max_bytes(&self) -> u64 {
        u64::from(self.diff_max_kb.max(128)) * 1024
    }

    pub fn resolved_git_executable(&self) -> PathBuf {
        let trimmed = self.git_executable.trim();
        if trimmed.is_empty() {
            PathBuf::from("git")
        } else {
            crate::setups::expand(trimmed)
        }
    }
}

/// The scale one step of the Settings page's stepper away from `current`:
/// the next tenth above or below it, within the range. A scale typed into
/// the file between two tenths, like 1.25, goes to 1.3 or 1.2. In `f64`, so
/// that the file gets `1.1` and not the digits of an `f32`.
pub fn step_ui_scale(current: f32, up: bool) -> f64 {
    // An `f32` tenth is a hair off the real one: 1.1 is stored as 1.10000002.
    const SLACK: f64 = 1e-4;
    let tenths = f64::from(current) * 10.;
    let next = if up {
        (tenths + SLACK).floor() + 1.
    } else {
        (tenths - SLACK).ceil() - 1.
    };
    let (min, max) = (f64::from(MIN_UI_SCALE) * 10., f64::from(MAX_UI_SCALE) * 10.);
    next.clamp(min.round(), max.round()) / 10.
}

/// How the Settings page shows a scale: `1.2×`, or `1.25×` for one typed
/// into the file between two tenths.
pub fn ui_scale_label(scale: f32) -> String {
    let hundredths = (f64::from(scale) * 100.).round() as i64;
    if hundredths % 10 == 0 {
        format!("{:.1}\u{d7}", hundredths as f64 / 100.)
    } else {
        format!("{:.2}\u{d7}", hundredths as f64 / 100.)
    }
}

/// The settings file and its watcher.
pub struct SettingsFile {
    pub path: PathBuf,
    /// Why the last saved version could not be read; the previous settings
    /// stay in effect meanwhile.
    pub error: Option<String>,
    modified: Option<SystemTime>,
    _watch: Task<()>,
}

impl Global for SettingsFile {}

/// Where the user's own languages are: `<code>.ftl` files (see `i18n`).
pub fn languages_directory() -> Option<PathBuf> {
    Some(crate::sessions::app_data_directory()?.join("languages"))
}

pub fn path() -> PathBuf {
    crate::sessions::app_data_directory()
        .unwrap_or_default()
        .join("settings.json")
}

#[cfg(target_os = "macos")]
fn macos_sf_mono_font_bytes() -> Vec<Vec<u8>> {
    const FACES: &[&str] = &[
        "SF-Mono-Regular.otf",
        "SF-Mono-RegularItalic.otf",
        "SF-Mono-Medium.otf",
        "SF-Mono-MediumItalic.otf",
        "SF-Mono-Semibold.otf",
        "SF-Mono-SemiboldItalic.otf",
        "SF-Mono-Bold.otf",
        "SF-Mono-BoldItalic.otf",
    ];
    const DIRS: &[&str] = &[
        "/System/Applications/Utilities/Terminal.app/Contents/Resources/Fonts",
        "/Applications/Utilities/Terminal.app/Contents/Resources/Fonts",
    ];
    for dir in DIRS {
        let dir = Path::new(dir);
        let loaded: Vec<Vec<u8>> = FACES
            .iter()
            .filter_map(|face| std::fs::read(dir.join(face)).ok())
            .collect();
        if !loaded.is_empty() {
            return loaded;
        }
    }
    Vec::new()
}

/// Registers bundled JetBrains Mono NL plus macOS's built-in SF Mono faces
/// (from `Terminal.app`, which CoreText does not expose globally by family name).
fn load_bundled_fonts(cx: &mut App) {
    let mut fonts = vec![
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Bold.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Italic.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-BoldItalic.ttf").as_slice(),
        ),
    ];
    #[cfg(target_os = "macos")]
    for bytes in macos_sf_mono_font_bytes() {
        fonts.push(std::borrow::Cow::Owned(bytes));
    }
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("pi-gpui: could not load the bundled fonts: {error}");
    }
}

/// Loads (or creates) the settings file, applies it and starts watching it.
pub fn init(cx: &mut App) {
    load_bundled_fonts(cx);
    let path = path();
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::write(&path, DEFAULT_FILE) {
            eprintln!("pi-gpui: could not create {}: {error}", path.display());
        }
    }
    cx.set_global(Settings::default());
    let watch = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            cx.update(reload_if_changed);
        }
    });
    cx.set_global(SettingsFile {
        path,
        error: None,
        modified: None,
        _watch: watch,
    });
    let mut languages = crate::i18n::UserLanguages::new(languages_directory());
    languages.apply(&Settings::default().language);
    cx.set_global(languages);
    reload_if_changed(cx);
    apply_theme(cx);
}

/// Reads the file again although it did not change: what it means did (the
/// home folder of another machine became known).
pub fn reload(cx: &mut App) {
    cx.global_mut::<SettingsFile>().modified = None;
    reload_if_changed(cx);
}

fn reload_if_changed(cx: &mut App) {
    // A language file that was saved shows at once too.
    if cx.global::<crate::i18n::UserLanguages>().changed() {
        let language = Settings::get(cx).language.clone();
        cx.global_mut::<crate::i18n::UserLanguages>()
            .apply(&language);
        cx.refresh_windows();
    }
    let file = cx.global::<SettingsFile>();
    let modified = std::fs::metadata(&file.path)
        .and_then(|metadata| metadata.modified())
        .ok();
    if modified.is_some() && modified == file.modified {
        return;
    }
    let path = file.path.clone();
    let parsed = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text));
    let file = cx.global_mut::<SettingsFile>();
    file.modified = modified;
    match parsed {
        Ok(mut settings) => {
            file.error = None;
            // A code font that is not installed would fall back to a
            // proportional font; prefer bundled JetBrains Mono NL or Menlo instead.
            let all_fonts = cx.text_system().all_font_names();
            let installed = all_fonts
                .iter()
                .any(|name| *name == settings.buffer_font_family.as_ref());
            if !installed {
                let fallback = if all_fonts.iter().any(|name| name == BUNDLED_BUFFER_FONT) {
                    BUNDLED_BUFFER_FONT
                } else {
                    FALLBACK_BUFFER_FONT
                };
                eprintln!(
                    "pi-gpui: code font \"{}\" is not installed; using {fallback}",
                    settings.buffer_font_family
                );
                settings.buffer_font_family = fallback.into();
            }
            let prev = Settings::get(cx);
            let theme_changed = prev.theme != settings.theme
                || prev.active_custom_theme != settings.active_custom_theme
                || prev.theme_overrides != settings.theme_overrides
                || prev.ui_font_scale != settings.ui_font_scale
                || prev.ui_font_family != settings.ui_font_family
                || prev.buffer_font_family != settings.buffer_font_family;
            let language_changed = prev.language != settings.language;
            let keybindings_changed = prev.keybindings != settings.keybindings;
            if *prev != settings {
                if language_changed {
                    cx.global_mut::<crate::i18n::UserLanguages>()
                        .apply(&settings.language);
                }
                // Sessions are also looked for where each setup keeps them.
                crate::sessions::set_setup_launches(
                    settings
                        .all_setups()
                        .map(|setup| setup.launch.clone())
                        .collect(),
                );
                let hosts: Vec<String> = settings
                    .remote_setups
                    .iter()
                    .filter_map(|setup| setup.launch.host.clone())
                    .collect();
                crate::machine::keep_only(&hosts);
                cx.set_global(settings);
                if theme_changed {
                    apply_theme(cx);
                }
                if keybindings_changed && cx.has_global::<crate::app_bridge::AppBridge>() {
                    crate::rebind_all_keys(cx);
                }
            }
        }
        Err(error) => {
            eprintln!("pi-gpui: {}: {error}", path.display());
            file.error = Some(error);
        }
    }
    cx.refresh_windows();
}

/// When scrollbars show (`"scrollbar"` in settings.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollbarShow {
    /// As the system does: on macOS the "Show scroll bars" preference, on
    /// Windows and Linux always.
    System,
    Always,
    Never,
}

impl ScrollbarShow {
    pub const OPTIONS: [Self; 3] = [Self::System, Self::Always, Self::Never];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Always => "always",
            Self::Never => "never",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::System => t!("settings-scrollbar-system"),
            Self::Always => t!("settings-scrollbar-always"),
            Self::Never => t!("settings-scrollbar-never"),
        }
    }
}

/// Where files opened from the Files panel go (`"file_tabs"` in settings.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTabsPlacement {
    /// In the main tab bar, next to the sessions.
    Tabs,
    /// In a pane of their own, to the right of the main area.
    Pane,
}

impl FileTabsPlacement {
    pub const OPTIONS: [Self; 2] = [Self::Tabs, Self::Pane];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Tabs => "tabs",
            Self::Pane => "pane",
        }
    }
}

/// How assistant thinking blocks are shown in the transcript (`"thinking_display"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThinkingDisplayMode {
    Hidden,
    Summary,
    Expanded,
}

impl ThinkingDisplayMode {
    pub const OPTIONS: [Self; 3] = [Self::Hidden, Self::Summary, Self::Expanded];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::Summary => "summary",
            Self::Expanded => "expanded",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Hidden => t!("settings-thinking-hidden"),
            Self::Summary => t!("settings-thinking-summary"),
            Self::Expanded => t!("settings-thinking-expanded"),
        }
    }
}

/// The bar at the bottom of the window (`"status_bar"` in settings.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusBar {
    Show,
    Hide,
}

impl StatusBar {
    pub const OPTIONS: [Self; 2] = [Self::Show, Self::Hide];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Hide => "hide",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Show => t!("settings-status-bar-show"),
            Self::Hide => t!("settings-status-bar-hide"),
        }
    }
}

/// What the app does about new versions of itself (`"auto_update"` in
/// settings.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoUpdate {
    /// Checks in the background and downloads what it finds.
    Auto,
    /// Checks in the background; downloads when the user clicks.
    Ask,
    /// Checks only when the user asks for it; downloads when they click.
    Off,
}

impl AutoUpdate {
    pub const OPTIONS: [Self; 3] = [Self::Auto, Self::Ask, Self::Off];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ask => "ask",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Auto => t!("settings-auto-update-auto"),
            Self::Ask => t!("settings-auto-update-ask"),
            Self::Off => t!("settings-auto-update-off"),
        }
    }
}

/// Vertical spacing density for transcript rows (`"transcript_density"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranscriptDensity {
    Comfortable,
    Compact,
}

impl TranscriptDensity {
    pub const OPTIONS: [Self; 2] = [Self::Comfortable, Self::Compact];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

/// Composer submit key binding (`"send_key"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendKey {
    Return,
    ModReturn,
}

impl SendKey {
    pub const OPTIONS: [Self; 2] = [Self::Return, Self::ModReturn];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Return => "return",
            Self::ModReturn => "mod_return",
        }
    }
}

/// Default workspace isolation strategy for new Git chats (`"default_workspace_mode"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceMode {
    Local,
    Worktree,
}

impl WorkspaceMode {
    pub const OPTIONS: [Self; 2] = [Self::Local, Self::Worktree];

    pub fn from_setting(text: &str) -> Option<Self> {
        Self::OPTIONS
            .into_iter()
            .find(|option| option.setting().eq_ignore_ascii_case(text.trim()))
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Worktree => "worktree",
        }
    }
}

/// Post-turn action bar visibility and per-button switches (`"post_turn_action_bar"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PostTurnActionBar {
    pub enabled: bool,
    pub review_changes: bool,
    pub terminal: bool,
}

impl Default for PostTurnActionBar {
    fn default() -> Self {
        Self {
            enabled: true,
            review_changes: true,
            terminal: true,
        }
    }
}

impl PostTurnActionBar {
    pub fn from_json(value: &Value) -> Self {
        let defaults = Self::default();
        let Some(object) = value.as_object() else {
            return defaults;
        };
        Self {
            enabled: object
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.enabled),
            review_changes: object
                .get("review_changes")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.review_changes),
            terminal: object
                .get("terminal")
                .and_then(Value::as_bool)
                .unwrap_or(defaults.terminal),
        }
    }

    pub fn to_json(self) -> Value {
        serde_json::json!({
            "enabled": self.enabled,
            "review_changes": self.review_changes,
            "terminal": self.terminal,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const OPTIONS: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> String {
        match self {
            Self::System => t!("settings-mode-system"),
            Self::Light => t!("settings-mode-light"),
            Self::Dark => t!("settings-mode-dark"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinTheme {
    pub preset: &'static str,
    pub mode: ThemeMode,
}

impl Default for BuiltinTheme {
    fn default() -> Self {
        Self {
            preset: "pie",
            mode: ThemeMode::System,
        }
    }
}

impl BuiltinTheme {
    pub fn setting(self) -> String {
        match (self.preset, self.mode) {
            ("pie", ThemeMode::System) => THEME_SYSTEM.into(),
            ("pie", ThemeMode::Light) => THEME_LIGHT.into(),
            ("pie", ThemeMode::Dark) => THEME_DARK.into(),
            (preset, ThemeMode::System) => format!("system:{preset}"),
            (preset, ThemeMode::Light) => format!("light:{preset}"),
            (preset, ThemeMode::Dark) => format!("dark:{preset}"),
        }
    }

    pub fn from_setting(name: &str) -> Self {
        let trimmed = name.trim();
        let named = match trimmed {
            THEME_SYSTEM => Some(("pie", ThemeMode::System)),
            THEME_LIGHT | LEGACY_PIE_LIGHT | LEGACY_AYU_LIGHT => Some(("pie", ThemeMode::Light)),
            THEME_DARK | LEGACY_PIE_DARK | LEGACY_AYU_DARK => Some(("pie", ThemeMode::Dark)),
            _ => None,
        };
        if let Some((preset, mode)) = named {
            return Self { preset, mode };
        }
        if let Some((mode, preset)) = trimmed.split_once(':') {
            let mode = match mode.to_ascii_lowercase().as_str() {
                "system" => Some(ThemeMode::System),
                "light" => Some(ThemeMode::Light),
                "dark" => Some(ThemeMode::Dark),
                _ => None,
            };
            if let (Some(mode), Some(preset)) = (mode, ui_theme::preset_id(preset)) {
                return Self { preset, mode };
            }
        }
        if let Some(preset) = ui_theme::preset_id(trimmed) {
            return Self {
                preset,
                mode: ThemeMode::System,
            };
        }
        Self::default()
    }

    fn is_dark(self, system_is_dark: bool) -> bool {
        match self.mode {
            ThemeMode::System => system_is_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    #[cfg(test)]
    fn ui_theme(self, system_is_dark: bool) -> (SharedString, ui_theme::UiTheme) {
        let dark = self.is_dark(system_is_dark);
        let label = format!(
            "{} {}",
            ui_theme::preset_label(self.preset),
            if dark { "Dark" } else { "Light" }
        );
        (label.into(), ui_theme::build_ui_theme(self.preset, dark))
    }
}

/// Sets the single `gpuicn::UiTheme` global from settings and system appearance.
pub fn apply_theme(cx: &mut App) {
    apply_theme_for(cx.window_appearance(), cx);
}

/// Inside `observe_window_appearance` pass `window.appearance()`: asking the
/// platform again from that callback panics on X11 (its client is borrowed).
pub fn apply_theme_for(appearance: gpui::WindowAppearance, cx: &mut App) {
    let system_is_dark = matches!(
        appearance,
        gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
    );
    let settings = Settings::get(cx).clone();
    crate::chat::RpcPayloadLog::set_recording(settings.record_rpc_payloads);
    let choice = BuiltinTheme::from_setting(&settings.theme);
    let dark = choice.is_dark(system_is_dark);
    let custom = settings
        .active_custom_theme
        .as_deref()
        .and_then(ui_theme::load_custom_theme);
    let label_base = custom
        .as_ref()
        .map(|theme| theme.name.as_str())
        .unwrap_or_else(|| ui_theme::preset_label(choice.preset));
    let name: SharedString = format!("{} {}", label_base, if dark { "Dark" } else { "Light" }).into();
    let mut ui_theme = ui_theme::build_ui_theme_with_overrides(
        choice.preset,
        custom.as_ref(),
        &settings.theme_overrides,
        dark,
    );
    ui_theme.text_scale = settings.ui_font_scale;
    ui_theme.fonts.body = settings.ui_font_family.clone();
    ui_theme.fonts.heading = settings.ui_font_family;
    ui_theme.fonts.mono = settings.buffer_font_family;
    let dark = ui_theme.mode == ui_theme::UiThemeMode::Dark;
    platform::set_app_appearance(dark);
    ui_theme::install_ui_theme_with_overrides(
        cx,
        choice.preset,
        custom.as_ref(),
        &settings.theme_overrides,
        dark,
        name,
        ui_theme,
    );
}

/// Writes one setting into the file, keeping the rest of it as it is, and
/// applies it right away.
pub fn set(cx: &mut App, key: &str, value: Value) {
    set_many(cx, &[(key, value)]);
}

/// Atomically patches multiple top-level JSONC keys in a single disk write and
/// single theme/window refresh, preserving all comments and trailing commas.
pub fn set_many(cx: &mut App, pairs: &[(&str, Value)]) {
    if pairs.is_empty() {
        return;
    }
    let path = cx.global::<SettingsFile>().path.clone();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
    let updated = set_many_top_level_values(&text, pairs);
    if let Err(error) = std::fs::write(&path, updated) {
        cx.global_mut::<SettingsFile>().error = Some(t!("settings-could-not-save", error = error));
        cx.refresh_windows();
        return;
    }
    reload_if_changed(cx);
}

fn set_many_top_level_values(text: &str, pairs: &[(&str, Value)]) -> String {
    let mut current = text.to_string();
    for (key, value) in pairs {
        current = set_top_level_value(&current, key, value);
    }
    current
}

fn parse(text: &str) -> Result<Settings, String> {
    let value: Value =
        serde_json::from_str(&strip_jsonc(text)).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err(t!("settings-not-an-object"));
    }
    Ok(Settings::from_json(&value))
}

/// JSON with comments and trailing commas → plain JSON. Positions of the
/// remaining characters are kept (comments become spaces), so parse errors
/// point at the right line.
pub fn strip_jsonc(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            out.push(byte);
            if byte == b'\\' && index + 1 < bytes.len() {
                out.push(bytes[index + 1]);
                index += 2;
                continue;
            }
            in_string = byte != b'"';
            index += 1;
            continue;
        }
        match (byte, bytes.get(index + 1)) {
            (b'"', _) => {
                in_string = true;
                out.push(byte);
                index += 1;
            }
            (b'/', Some(b'/')) => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    out.push(b' ');
                    index += 1;
                }
            }
            (b'/', Some(b'*')) => {
                out.extend_from_slice(b"  ");
                index += 2;
                while index < bytes.len()
                    && !(bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/'))
                {
                    out.push(if bytes[index] == b'\n' { b'\n' } else { b' ' });
                    index += 1;
                }
                out.extend_from_slice(b"  ");
                index += 2;
            }
            (b',', _) => {
                // A trailing comma: the next meaningful character closes.
                let closes = matches!(next_meaningful(bytes, index + 1), Some(b'}' | b']'));
                out.push(if closes { b' ' } else { b',' });
                index += 1;
            }
            _ => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The first character from `index` on that is neither white space nor in a
/// comment, so a trailing comma before a comment is still seen as trailing.
fn next_meaningful(bytes: &[u8], mut index: usize) -> Option<u8> {
    loop {
        match (bytes.get(index)?, bytes.get(index + 1)) {
            (byte, _) if byte.is_ascii_whitespace() => index += 1,
            (b'/', Some(b'/')) => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            (b'/', Some(b'*')) => {
                index += 2;
                while index < bytes.len()
                    && !(bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/'))
                {
                    index += 1;
                }
                index += 2;
            }
            (byte, _) => return Some(*byte),
        }
    }
}

/// Replaces the value of a top-level `key` in a JSONC document, or adds the
/// key before the closing brace. Everything else stays byte for byte.
fn set_top_level_value(text: &str, key: &str, value: &Value) -> String {
    let rendered = value.to_string();
    if let Some(span) = top_level_value_span(text, key) {
        return format!("{}{rendered}{}", &text[..span.start], &text[span.end..]);
    }
    // Not present: insert before the last closing brace.
    let stripped = strip_jsonc(text);
    let Some(close) = stripped.rfind('}') else {
        return format!("{{\n  \"{key}\": {rendered}\n}}\n");
    };
    let mut insert_at = stripped[..close].trim_end().len();
    // The stripped copy has a trailing comma as a space; it stays.
    if text.as_bytes().get(insert_at) == Some(&b',') {
        insert_at += 1;
    }
    let needs_comma = !text[..insert_at].ends_with(['{', ',']);
    // Right after the last value, so comments before the closing brace
    // stay. No trailing comma: versions up to 0.2.24 cannot read one that
    // is followed by a comment.
    format!(
        "{}{}\n  \"{key}\": {rendered}{}",
        &text[..insert_at],
        if needs_comma { "," } else { "" },
        &text[insert_at..]
    )
}

/// Byte range of the value of a top-level key, found on the comment-free
/// copy (same positions as the original).
fn top_level_value_span(text: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let stripped = strip_jsonc(text);
    let bytes = stripped.as_bytes();
    let mut depth = 0usize;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let start = index + 1;
                let end = string_end(bytes, start)?;
                let is_key = depth == 1 && {
                    let mut after = end + 1;
                    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
                        after += 1;
                    }
                    bytes.get(after) == Some(&b':')
                };
                if is_key && &stripped[start..end] == key {
                    let mut value_start = end + 1;
                    while bytes[value_start] != b':' {
                        value_start += 1;
                    }
                    value_start += 1;
                    while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
                        value_start += 1;
                    }
                    return Some(value_start..value_end(bytes, value_start)?);
                }
                index = end;
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn string_end(bytes: &[u8], mut index: usize) -> Option<usize> {
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index),
            _ => index += 1,
        }
    }
    None
}

/// End of a JSON value starting at `start` (string, number, literal, or a
/// nested object or array).
fn value_end(bytes: &[u8], start: usize) -> Option<usize> {
    match bytes.get(start)? {
        b'"' => string_end(bytes, start + 1).map(|end| end + 1),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut index = start;
            while index < bytes.len() {
                match bytes[index] {
                    b'"' => index = string_end(bytes, index + 1)?,
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            None
        }
        _ => {
            let mut index = start;
            while index < bytes.len()
                && !matches!(
                    bytes[index],
                    b',' | b'}' | b']' | b'\n' | b' ' | b'\t' | b'\r'
                )
            {
                index += 1;
            }
            Some(index)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_file_parses_to_defaults() {
        assert_eq!(parse(DEFAULT_FILE), Ok(Settings::default()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_defaults_to_sf_mono_and_loads_system_sf_mono_faces() {
        assert_eq!(DEFAULT_BUFFER_FONT, "SF Mono");
        let defaults = Settings::default();
        assert_eq!(defaults.buffer_font_family.as_ref(), "SF Mono");
        assert_eq!(defaults.buffer_font_size, 13.);
        let faces = macos_sf_mono_font_bytes();
        assert!(
            faces.len() >= 4,
            "expected macOS SF Mono OTF faces from Terminal.app, found {}",
            faces.len()
        );
    }

    #[test]
    fn builtin_palettes_round_trip_with_each_mode() {
        for (preset, _) in ui_theme::presets() {
            for mode in ThemeMode::OPTIONS {
                let choice = BuiltinTheme { preset, mode };
                let parsed = BuiltinTheme::from_setting(&choice.setting());
                assert_eq!(parsed, choice);
                for system_is_dark in [false, true] {
                    let expected_dark =
                        mode == ThemeMode::Dark || mode == ThemeMode::System && system_is_dark;
                    let (_, ui) = parsed.ui_theme(system_is_dark);
                    assert_eq!(ui.mode == ui_theme::UiThemeMode::Dark, expected_dark);
                }
            }
        }
    }

    #[test]
    fn builtin_themes_accept_legacy_and_named_presets() {
        for (value, preset, mode) in [
            ("system", "pie", ThemeMode::System),
            ("light", "pie", ThemeMode::Light),
            ("dark", "pie", ThemeMode::Dark),
            ("Pie Light", "pie", ThemeMode::Light),
            ("Pie Dark", "pie", ThemeMode::Dark),
            ("Ayu Light", "pie", ThemeMode::Light),
            ("Ayu Dark", "pie", ThemeMode::Dark),
            ("Neutral", "neutral", ThemeMode::System),
            ("Zinc", "zinc", ThemeMode::System),
            ("system:slate", "slate", ThemeMode::System),
            ("light:Stone", "stone", ThemeMode::Light),
            ("dark:pure-black", "pure-black", ThemeMode::Dark),
            ("Pure Black", "pure-black", ThemeMode::System),
            ("light:tokyo-night", "tokyo-night", ThemeMode::Light),
            ("dark:catppuccin", "catppuccin", ThemeMode::Dark),
            ("ayu", "ayu", ThemeMode::System),
            ("system:missing", "pie", ThemeMode::System),
        ] {
            assert_eq!(
                BuiltinTheme::from_setting(value),
                BuiltinTheme { preset, mode }
            );
        }
    }

    #[test]
    fn invalid_values_fall_back_one_by_one() {
        let settings =
            parse(r#"{ "theme": 7, "agent_font_size": 16, "buffer_font_size": "big" }"#).unwrap();
        assert_eq!(settings.theme, THEME_SYSTEM);
        assert_eq!(settings.agent_font_size, 16.);
        assert_eq!(settings.buffer_font_size, 13.);
        assert!(parse("{ broken").is_err());
    }

    #[test]
    fn interface_sizes_follow_the_scale_and_text_sizes_do_not() {
        let at = |scale: f32| Settings {
            ui_font_scale: scale,
            ..Settings::default()
        };
        assert_eq!(at(1.).ui_px(28.), px(28.));
        assert_eq!(at(2.).ui_px(28.), px(56.));
        assert_eq!(at(0.8).ui_px(20.), px(16.));
        // The message and code sizes have their own steppers.
        assert_eq!(at(2.).agent_font_size, at(1.).agent_font_size);
        assert_eq!(at(2.).agent_line_height(), at(1.).agent_line_height());
        assert_eq!(at(2.).buffer_font_size, at(1.).buffer_font_size);
        assert_eq!(at(2.).buffer_line_height(), at(1.).buffer_line_height());
    }

    #[test]
    fn the_scale_stepper_moves_by_clean_tenths() {
        // What `ui_font_scale` holds after the file says `text`.
        let read = |text: &str| {
            parse(&format!(r#"{{ "ui_font_scale": {text} }}"#))
                .unwrap()
                .ui_font_scale
        };
        // What the stepper writes into the file.
        let written = |scale: f32, up: bool| json!(step_ui_scale(scale, up)).to_string();

        // Every step up from the bottom and back down, each read back from
        // the file as the app does.
        let mut scale = read("0.8");
        for tenths in 9..=20 {
            let text = written(scale, true);
            assert_eq!(text, format!("{}.{}", tenths / 10, tenths % 10));
            scale = read(&text);
        }
        for tenths in (8..=19).rev() {
            let text = written(scale, false);
            assert_eq!(text, format!("{}.{}", tenths / 10, tenths % 10));
            scale = read(&text);
        }
        // The ends of the range stay where they are.
        assert_eq!(written(read("2"), true), "2.0");
        assert_eq!(written(read("0.8"), false), "0.8");
        // A scale typed between two tenths goes to the nearest one each way.
        assert_eq!(written(read("1.25"), true), "1.3");
        assert_eq!(written(read("1.25"), false), "1.2");
        assert_eq!(written(read("1.04"), false), "1.0");
    }

    #[test]
    fn the_scale_is_shown_as_typed() {
        assert_eq!(ui_scale_label(1.), "1.0\u{d7}");
        assert_eq!(ui_scale_label(1.1), "1.1\u{d7}");
        assert_eq!(ui_scale_label(1.25), "1.25\u{d7}");
        assert_eq!(ui_scale_label(2.), "2.0\u{d7}");
    }

    #[test]
    fn ui_font_scale_is_read_and_clamped() {
        assert_eq!(
            parse(r#"{ "ui_font_scale": 1.4 }"#).unwrap().ui_font_scale,
            1.4
        );
        assert_eq!(
            parse(r#"{ "ui_font_scale": 9 }"#).unwrap().ui_font_scale,
            MAX_UI_SCALE
        );
        assert_eq!(
            parse(r#"{ "ui_font_scale": 0 }"#).unwrap().ui_font_scale,
            MIN_UI_SCALE
        );
        assert_eq!(parse("{}").unwrap().ui_font_scale, 1.);
    }

    #[test]
    fn file_tabs_setting_is_tabs_or_pane() {
        let placement = |text: &str| parse(text).unwrap().file_tabs;
        assert_eq!(placement("{}"), FileTabsPlacement::Tabs);
        assert_eq!(
            placement(r#"{ "file_tabs": "tabs" }"#),
            FileTabsPlacement::Tabs
        );
        assert_eq!(
            placement(r#"{ "file_tabs": "pane" }"#),
            FileTabsPlacement::Pane
        );
        assert_eq!(
            placement(r#"{ "file_tabs": " Pane " }"#),
            FileTabsPlacement::Pane
        );
        assert_eq!(
            placement(r#"{ "file_tabs": "split" }"#),
            FileTabsPlacement::Tabs
        );
        assert_eq!(placement(r#"{ "file_tabs": 3 }"#), FileTabsPlacement::Tabs);

        let updated = set_top_level_value(
            DEFAULT_FILE,
            "file_tabs",
            &json!(FileTabsPlacement::Pane.setting()),
        );
        assert_eq!(parse(&updated).unwrap().file_tabs, FileTabsPlacement::Pane);
    }

    #[test]
    fn auto_update_setting_is_auto_ask_or_off() {
        let setting = |text: &str| parse(text).unwrap().auto_update;
        assert_eq!(setting("{}"), AutoUpdate::Auto);
        for option in AutoUpdate::OPTIONS {
            let text = set_top_level_value(DEFAULT_FILE, "auto_update", &json!(option.setting()));
            assert_eq!(setting(&text), option);
        }
        assert_eq!(setting(r#"{ "auto_update": " Ask " }"#), AutoUpdate::Ask);
        assert_eq!(setting(r#"{ "auto_update": "never" }"#), AutoUpdate::Auto);
    }

    #[test]
    fn content_width_is_pixels_or_full() {
        let width = |text: &str| parse(text).unwrap().content_max_width;
        assert_eq!(width("{}"), Some(DEFAULT_CONTENT_WIDTH));
        assert_eq!(width(r#"{ "content_max_width": 1200 }"#), Some(1200.));
        assert_eq!(width(r#"{ "content_max_width": "full" }"#), None);
        assert_eq!(width(r#"{ "content_max_width": 10 }"#), Some(400.));
        assert_eq!(
            width(r#"{ "content_max_width": "wide" }"#),
            Some(DEFAULT_CONTENT_WIDTH)
        );
    }

    #[test]
    fn setting_a_value_keeps_comments_and_other_keys() {
        let updated = set_top_level_value(DEFAULT_FILE, "theme", &json!(THEME_LIGHT));
        assert!(updated.contains(r#""theme": "light""#));
        assert!(updated.contains("// \"system\" follows the system"));
        assert_eq!(parse(&updated).unwrap().theme, THEME_LIGHT);

        let sized = set_top_level_value(&updated, "agent_font_size", &json!(16));
        assert_eq!(parse(&sized).unwrap().agent_font_size, 16.);
        assert_eq!(sized.len(), updated.len());
    }

    #[test]
    fn without_pi_setups_every_project_runs_on_the_default_pi() {
        let settings = parse(DEFAULT_FILE).unwrap();
        assert!(settings.pi_setups.is_empty() && settings.pi_setup_problems.is_empty());
        for project in ["/code/acme", "/", "relative/path"] {
            assert_eq!(settings.setup_key(Path::new(project)), None);
        }
        assert_eq!(settings.launch(&None), Launch::default());
    }

    #[test]
    fn a_project_whose_setup_is_gone_runs_on_the_default_pi() {
        let with = parse(r#"{ "pi_setups": [ { "name": "Work", "agent_dir": "/a", "projects": ["/code/acme"] } ] }"#)
            .unwrap();
        let key = with.setup_key(Path::new("/code/acme"));
        assert_eq!(key, Some("Work".into()));
        assert_eq!(
            with.launch(&key).agent_dir.as_deref(),
            Some(Path::new("/a"))
        );
        // The setup was deleted from the file; the app may still hold its name.
        let without = parse("{}").unwrap();
        assert_eq!(without.setup_key(Path::new("/code/acme")), None);
        assert_eq!(without.launch(&key), Launch::default());
    }

    /// Whether versions up to 0.2.24 can read `text`: they took a comma for
    /// a trailing one only when nothing but white space came before the
    /// closing bracket, so the app must not write one before a comment.
    fn readable_by_0_2_24(text: &str) -> bool {
        let stripped = strip_jsonc(text);
        // Commas that the parser drops, and not those inside line comments.
        let dropped = |index: usize| {
            let line = text[..index].rfind('\n').map_or(0, |end| end + 1);
            let in_comment = text[line..index]
                .match_indices("//")
                .any(|(start, _)| stripped.as_bytes()[line + start] == b' ');
            stripped.as_bytes()[index] == b' ' && !in_comment
        };
        (0..text.len())
            .filter(|index| text.as_bytes()[*index] == b',' && dropped(*index))
            .all(|index| {
                matches!(
                    text[index + 1..].trim_start().as_bytes().first(),
                    Some(b'}' | b']')
                )
            })
    }

    #[test]
    fn a_trailing_comma_before_a_comment_is_read() {
        let text = "{\n  \"theme\": \"Nord\",\n  // more later\n  /* or not */\n}\n";
        assert_eq!(parse(text).unwrap().theme, "Nord");
        assert!(!readable_by_0_2_24(text));
    }

    #[test]
    fn other_settings_and_pi_setups_are_written_without_touching_each_other() {
        let setups =
            json!([{ "name": "Work", "agent_dir": "~/.pi/work", "projects": ["/code/acme"] }]);
        // Added to the default file: the comments, the commented-out example
        // and the other values stay.
        let added = set_top_level_value(DEFAULT_FILE, "pi_setups", &setups);
        assert!(added.contains("// \"system\" follows the system"));
        assert!(added.contains("//   { \"name\": \"Work\", \"agent_dir\": \"~/.pi/work\""));
        assert!(readable_by_0_2_24(DEFAULT_FILE) && readable_by_0_2_24(&added));
        let parsed = parse(&added).unwrap();
        assert_eq!(parsed.pi_setups.len(), 1);
        assert_eq!(
            Settings {
                pi_setups: Vec::new(),
                remote_setups: Vec::new(),
                ..parsed
            },
            Settings::default()
        );

        // Changing the theme or the language leaves pi_setups byte for byte.
        let value_of =
            |text: &str| text[top_level_value_span(text, "pi_setups").unwrap()].to_string();
        let themed = set_top_level_value(&added, "theme", &json!("Ayu Light"));
        let translated = set_top_level_value(&themed, "language", &json!("uk"));
        assert_eq!(value_of(&translated), value_of(&added));
        assert_eq!(parse(&translated).unwrap().pi_setups, parsed.pi_setups);

        // Changing pi_setups changes nothing outside its value.
        let span = top_level_value_span(&translated, "pi_setups").unwrap();
        let moved = set_top_level_value(&translated, "pi_setups", &json!([]));
        let new_span = top_level_value_span(&moved, "pi_setups").unwrap();
        assert_eq!(&moved[..new_span.start], &translated[..span.start]);
        assert_eq!(&moved[new_span.end..], &translated[span.end..]);
        assert_eq!(&moved[new_span], "[]");
        assert!(readable_by_0_2_24(&translated) && readable_by_0_2_24(&moved));

        // A file written by hand keeps its own comments too.
        let text = "{\n  // mine\n  \"pi_setups\": [ /* none yet */ ],\n  \"theme\": \"Nord\" // dark\n}\n";
        let themed = set_top_level_value(text, "theme", &json!("Ayu Dark"));
        assert!(themed.contains("[ /* none yet */ ]") && themed.contains("// dark"));
        let replaced = set_top_level_value(text, "pi_setups", &setups);
        assert!(readable_by_0_2_24(&replaced));
        assert!(replaced.contains("// mine") && replaced.contains("\"Nord\" // dark"));
        assert_eq!(parse(&replaced).unwrap().pi_setups.len(), 1);
    }

    #[test]
    fn adding_a_key_keeps_the_comments_before_the_closing_brace() {
        for text in [
            "{\n  \"theme\": \"Nord\"\n  // my note\n}\n",
            "{\n  \"theme\": \"Nord\",\n  // my note\n}\n",
        ] {
            let added = set_top_level_value(text, "language", &json!("uk"));
            assert!(added.contains("// my note"), "{added}");
            assert!(readable_by_0_2_24(&added), "{added}");
            let settings = parse(&added).unwrap();
            assert_eq!(
                (settings.theme.as_str(), settings.language.as_str()),
                ("Nord", "uk")
            );
        }
    }

    #[test]
    fn missing_keys_are_added_and_nested_keys_ignored() {
        let text = "{\n  // note\n  \"nested\": { \"theme\": \"x\" }\n}\n";
        let updated = set_top_level_value(text, "theme", &json!("Ayu Dark"));
        let value: Value = serde_json::from_str(&strip_jsonc(&updated)).unwrap();
        assert_eq!(value["theme"], "Ayu Dark");
        assert_eq!(value["nested"]["theme"], "x");
        assert!(updated.contains("// note"));
    }

    #[test]
    fn p0_settings_defaults_and_round_trip() {
        let defaults = Settings::default();
        assert!(!defaults.notifications_enabled);
        assert_eq!(defaults.external_editor, "auto");
        assert!(defaults.sidecar_link_main_context);
        assert!(defaults.show_selection_action_pill);
        assert_eq!(defaults.editor_tab_width, 4);
        assert_eq!(defaults.transcript_density, TranscriptDensity::Comfortable);
        assert!(defaults.show_turn_metadata);
        assert_eq!(defaults.reduced_motion, None);
        assert_eq!(defaults.send_key, SendKey::Return);
        assert_eq!(
            defaults.post_turn_action_bar,
            PostTurnActionBar {
                enabled: true,
                review_changes: true,
                terminal: true,
            }
        );
        assert_eq!(defaults.default_workspace_mode, WorkspaceMode::Local);
        assert!(defaults.worktree_checkout_submodules);
        assert!(defaults.checkpoint_enabled);
        assert_eq!(defaults.checkpoint_max_untracked_mb, 2);
        assert_eq!(defaults.checkpoint_max_untracked_bytes(), 2 * 1024 * 1024);
        assert!(!defaults.diff_ignore_whitespace);
        assert!(!defaults.diff_show_raw_headers);
        assert!(defaults.diff_wrap_lines);
        assert_eq!(defaults.diff_max_kb, 2048);
        assert_eq!(defaults.diff_max_bytes(), 2048 * 1024);
        assert_eq!(defaults.git_executable, "");
        assert_eq!(defaults.resolved_git_executable(), PathBuf::from("git"));
        assert!(defaults.confirm_delete_session);
        assert!(!defaults.record_rpc_payloads);

        let mut text = DEFAULT_FILE.to_string();
        text = set_top_level_value(&text, "notifications_enabled", &json!(true));
        text = set_top_level_value(&text, "external_editor", &json!("cursor"));
        text = set_top_level_value(&text, "sidecar_link_main_context", &json!(false));
        text = set_top_level_value(&text, "show_selection_action_pill", &json!(false));
        text = set_top_level_value(&text, "editor_tab_width", &json!(2));
        text = set_top_level_value(&text, "transcript_density", &json!("compact"));
        text = set_top_level_value(&text, "show_turn_metadata", &json!(false));
        text = set_top_level_value(&text, "reduced_motion", &json!(true));
        text = set_top_level_value(&text, "send_key", &json!("mod_return"));
        text = set_top_level_value(
            &text,
            "post_turn_action_bar",
            &PostTurnActionBar {
                enabled: true,
                review_changes: false,
                terminal: true,
            }
            .to_json(),
        );
        text = set_top_level_value(&text, "default_workspace_mode", &json!("worktree"));
        text = set_top_level_value(&text, "worktree_checkout_submodules", &json!(false));
        text = set_top_level_value(&text, "checkpoint_enabled", &json!(false));
        text = set_top_level_value(&text, "checkpoint_max_untracked_mb", &json!(10));
        text = set_top_level_value(&text, "diff_ignore_whitespace", &json!(true));
        text = set_top_level_value(&text, "diff_show_raw_headers", &json!(true));
        text = set_top_level_value(&text, "diff_wrap_lines", &json!(false));
        text = set_top_level_value(&text, "diff_max_kb", &json!(5120));
        text = set_top_level_value(&text, "git_executable", &json!("/opt/homebrew/bin/git"));
        text = set_top_level_value(&text, "confirm_delete_session", &json!(false));
        text = set_top_level_value(&text, "record_rpc_payloads", &json!(true));

        let parsed = parse(&text).unwrap();
        assert!(parsed.notifications_enabled);
        assert_eq!(parsed.external_editor, "cursor");
        assert!(!parsed.sidecar_link_main_context);
        assert!(!parsed.show_selection_action_pill);
        assert_eq!(parsed.editor_tab_width, 2);
        assert_eq!(parsed.transcript_density, TranscriptDensity::Compact);
        assert!(!parsed.show_turn_metadata);
        assert_eq!(parsed.reduced_motion, Some(true));
        assert_eq!(parsed.send_key, SendKey::ModReturn);
        assert!(!parsed.post_turn_action_bar.review_changes);
        assert!(parsed.post_turn_action_bar.terminal);
        assert_eq!(parsed.default_workspace_mode, WorkspaceMode::Worktree);
        assert!(!parsed.worktree_checkout_submodules);
        assert!(!parsed.checkpoint_enabled);
        assert_eq!(parsed.checkpoint_max_untracked_mb, 10);
        assert!(parsed.diff_ignore_whitespace);
        assert!(parsed.diff_show_raw_headers);
        assert!(!parsed.diff_wrap_lines);
        assert_eq!(parsed.diff_max_kb, 5120);
        assert_eq!(
            parsed.resolved_git_executable(),
            PathBuf::from("/opt/homebrew/bin/git")
        );
        assert!(!parsed.confirm_delete_session);
        assert!(parsed.record_rpc_payloads);
        assert!(text.contains("// \"system\" follows the system"));
    }

    #[test]
    fn partial_post_turn_and_invalid_numeric_fields_fall_back_per_field() {
        let raw = r#"{
            // keep this comment
            "post_turn_action_bar": { "review_changes": false },
            "editor_tab_width": 99,
            "checkpoint_max_untracked_mb": 0,
            "diff_max_kb": -5,
            "send_key": "mod_return",
            "transcript_density": "compact"
        }"#;
        let parsed = parse(raw).unwrap();
        assert!(parsed.post_turn_action_bar.enabled);
        assert!(!parsed.post_turn_action_bar.review_changes);
        assert!(parsed.post_turn_action_bar.terminal);
        assert_eq!(parsed.editor_tab_width, 4);
        assert_eq!(parsed.checkpoint_max_untracked_mb, 2);
        assert_eq!(parsed.diff_max_kb, 2048);
        assert_eq!(parsed.send_key, SendKey::ModReturn);
        assert_eq!(parsed.transcript_density, TranscriptDensity::Compact);

        let updated = set_top_level_value(raw, "send_key", &json!("return"));
        assert!(updated.contains("// keep this comment"));
        assert_eq!(
            parse(&updated).unwrap().transcript_density,
            TranscriptDensity::Compact
        );
    }

    #[test]
    fn active_custom_theme_and_theme_overrides_preserve_jsonc_comments() {
        let raw = r#"{
            // preserve custom studio comment
            "theme": "dark:pie",
            "agent_font_size": 14,
        }"#;
        let with_custom = set_top_level_value(raw, "active_custom_theme", &json!("midnight-studio"));
        let overrides = json!({
            "light": { "accent": "#0066cc", "background": "not-a-hex" },
            "dark": { "accent": "#ff55aa", "userBubble": "#1a2b3c" }
        });
        let updated = set_top_level_value(&with_custom, "theme_overrides", &overrides);
        assert!(updated.contains("// preserve custom studio comment"));
        let parsed = parse(&updated).unwrap();
        assert_eq!(
            parsed.active_custom_theme.as_deref(),
            Some("midnight-studio")
        );
        assert_eq!(parsed.theme_overrides.light.accent, Some(0x0066CC));
        assert_eq!(parsed.theme_overrides.light.background, None); // invalid hex ignored per-field
        assert_eq!(parsed.theme_overrides.dark.accent, Some(0xFF55AA));
        assert_eq!(parsed.theme_overrides.dark.user_bubble, Some(0x1A2B3C));

        // Batched `set_many_top_level_values` updates both keys in one pass while keeping comments
        let batched = set_many_top_level_values(
            &updated,
            &[
                ("active_custom_theme", Value::Null),
                ("theme_overrides", json!({})),
            ],
        );
        assert!(batched.contains("// preserve custom studio comment"));
        let reparsed = parse(&batched).unwrap();
        assert_eq!(reparsed.active_custom_theme, None);
        assert!(reparsed.theme_overrides.is_empty());
    }

    #[test]
    fn keybindings_parse_normalize_ignore_invalid_and_preserve_jsonc_comments() {
        let raw = r#"{
            // preserve keybindings comment
            "agent_font_size": 14,
            "keybindings": {
                "open_settings": "Shift+Cmd+,",
                "change_model": "alt-cmd-m",
                "bad_bare": "a",
                "bad_type": 123,
                "   ": "cmd-k"
            }
        }"#;
        let parsed = parse(raw).unwrap();
        assert_eq!(
            parsed.keybindings.get("open_settings").map(String::as_str),
            Some("cmd-shift-,")
        );
        assert_eq!(
            parsed.keybindings.get("change_model").map(String::as_str),
            Some("alt-cmd-m")
        );
        assert!(!parsed.keybindings.contains_key("bad_bare"));
        assert!(!parsed.keybindings.contains_key("bad_type"));
        assert_eq!(parsed.keybindings.len(), 2);

        let updated = set_top_level_value(
            raw,
            "keybindings",
            &json!({ "open_settings": "alt-cmd-," }),
        );
        assert!(updated.contains("// preserve keybindings comment"));
        let reparsed = parse(&updated).unwrap();
        assert_eq!(reparsed.keybindings.len(), 1);
        assert_eq!(
            reparsed.keybindings.get("open_settings").map(String::as_str),
            Some("alt-cmd-,")
        );
    }
}
