//! Shortcuts are written the macOS way in the code (`cmd-n`, `⌘N`). On Linux
//! the command key is Ctrl, so bindings and labels are translated here.

use std::collections::{BTreeMap, HashMap};

/// Shortcuts that would collide with a Linux habit get their own keys there:
/// (macOS binding, Linux binding, macOS label, Linux label).
const LINUX_OVERRIDES: &[(&str, &str, &str, &str)] = &[
    // Ctrl+Shift+C copies in every Linux terminal; it must not compact the session.
    ("cmd-shift-c", "ctrl-alt-c", "⌘⇧C", "Ctrl+Alt+C"),
];

/// Scope in which a shortcut is active, used for conflict detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutScope {
    Global,
    Hub,
    Chat,
    Composer,
    Plugin,
}

impl ShortcutScope {
    /// Whether two shortcuts can both be active on the same focus chain.
    /// In `pi-code`, `Hub` wraps `Chat`, `Composer`, and `Plugin` commands, so
    /// all main-window scopes share the same dispatch chain.
    pub fn overlaps(self, _other: Self) -> bool {
        true
    }
}

/// Validation failure returned when parsing user-entered shortcut text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeybindingError {
    Empty,
    ModifierOnly,
    BarePrintableKey,
    InvalidSyntax,
}

impl KeybindingError {
    pub fn message(self) -> String {
        match self {
            Self::Empty => t!("settings-shortcuts-err-empty"),
            Self::ModifierOnly => t!("settings-shortcuts-err-modifier-only"),
            Self::BarePrintableKey => t!("settings-shortcuts-err-bare-key"),
            Self::InvalidSyntax => t!("settings-shortcuts-err-invalid"),
        }
    }
}

/// Reference to a plugin-contributed shortcut for conflict detection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginShortcutRef {
    pub id: String,
    pub title: String,
    pub binding: String,
}

/// A key binding: `cmd-shift-t` on macOS, `ctrl-shift-t` elsewhere.
pub fn binding(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        keys.to_string()
    } else {
        linux_binding(keys)
    }
}

/// Builds a `gpui::KeyBinding` from a macOS-style shortcut string, translating
/// `cmd-` to `ctrl-` (and Linux overrides) on non-macOS systems.
pub fn key_binding<A: gpui::Action>(
    keys: &str,
    action: A,
    context: Option<&str>,
    cx: &gpui::App,
) -> gpui::KeyBinding {
    try_key_binding(keys, Box::new(action), context, cx).unwrap()
}

fn try_key_binding(
    keys: &str,
    action: Box<dyn gpui::Action>,
    context: Option<&str>,
    cx: &gpui::App,
) -> Result<gpui::KeyBinding, gpui::InvalidKeystrokeError> {
    let translated = binding(keys);
    let context_predicate = context
        .map(|ctx| std::rc::Rc::new(gpui::KeyBindingContextPredicate::parse(ctx).unwrap()));
    gpui::KeyBinding::load(&translated, action, context_predicate, false, None, cx)
}

/// Builds a `gpui::KeyBinding` consulting `Settings::keybindings[id]` first,
/// falling back safely to `default_keys` if unset or invalid.
pub fn key_binding_for<A: gpui::Action>(
    id: &str,
    default_keys: &str,
    action: A,
    context: Option<&str>,
    cx: &gpui::App,
) -> gpui::KeyBinding {
    if let Some(custom) = cx
        .try_global::<crate::settings::Settings>()
        .and_then(|s| s.keybindings.get(id))
    {
        match try_key_binding(custom, action.boxed_clone(), context, cx) {
            Ok(kb) => return kb,
            Err(error) => {
                eprintln!(
                    "pi-code: invalid keybinding override \"{custom}\" for \"{id}\": {error}; falling back to \"{default_keys}\""
                );
            }
        }
    }
    key_binding(default_keys, action, context, cx)
}

/// Whether `Settings::keybindings` has a custom override for `id`.
pub fn is_overridden(id: &str, cx: &gpui::App) -> bool {
    cx.try_global::<crate::settings::Settings>()
        .is_some_and(|s| s.keybindings.contains_key(id))
}

/// Returns the effective binding string for an action given the override map.
pub fn effective_binding(
    id: &str,
    default_binding: &str,
    overrides: &BTreeMap<String, String>,
) -> String {
    overrides
        .get(id)
        .cloned()
        .unwrap_or_else(|| default_binding.to_string())
}

/// Parses a dynamic keystroke string using the host operating system.
pub fn parse_keystroke(keys: &str) -> Result<gpui::Keystroke, gpui::InvalidKeystrokeError> {
    let os = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        gpui::OperatingSystem::Windows
    } else {
        gpui::OperatingSystem::Linux
    };
    gpui::Keystroke::parse_with_os(keys, os)
}

fn is_named_non_printable_key(key: &str) -> bool {
    if matches!(
        key,
        "enter"
            | "tab"
            | "backspace"
            | "delete"
            | "escape"
            | "up"
            | "down"
            | "left"
            | "right"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "insert"
    ) {
        return true;
    }
    if let Some(rest) = key.strip_prefix('f')
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
        && let Ok(num) = rest.parse::<u8>()
    {
        return (1..=24).contains(&num);
    }
    false
}

fn is_allowed_key(key: &str) -> bool {
    if key == "space" || is_named_non_printable_key(key) {
        return true;
    }
    key.len() == 1 && key.as_bytes()[0].is_ascii_graphic()
}

fn expand_shortcut_symbols(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for ch in raw.chars() {
        match ch {
            '⌘' => out.push_str("cmd-"),
            '⇧' => out.push_str("shift-"),
            '⌥' => out.push_str("alt-"),
            '⌃' => out.push_str("ctrl-"),
            '↩' => out.push_str("enter"),
            '⌫' => out.push_str("backspace"),
            '⎋' => out.push_str("escape"),
            '⇥' => out.push_str("tab"),
            '↑' => out.push_str("up"),
            '↓' => out.push_str("down"),
            '←' => out.push_str("left"),
            '→' => out.push_str("right"),
            other => out.push(other),
        }
    }
    out
}

fn normalize_single_stroke(raw_stroke: &str) -> Result<String, KeybindingError> {
    let expanded = expand_shortcut_symbols(raw_stroke.trim());
    if expanded.is_empty() {
        return Err(KeybindingError::Empty);
    }
    let lowered = expanded.to_ascii_lowercase();

    // Support `+`-separated input (e.g. `Shift+Cmd+M`, `cmd++`) when `-` is absent.
    let hyphenated = if !lowered.contains('-') && lowered.contains('+') {
        if let Some(prefix) = lowered.strip_suffix("++") {
            let mut parts: Vec<&str> = prefix.split('+').filter(|p| !p.is_empty()).collect();
            parts.push("+");
            parts.join("-")
        } else {
            let parts: Vec<&str> = lowered.split('+').filter(|p| !p.is_empty()).collect();
            if parts.is_empty() {
                return Err(KeybindingError::InvalidSyntax);
            }
            parts.join("-")
        }
    } else {
        lowered
    };

    // Preserve a trailing literal `-` key (e.g., `cmd--`).
    let (prefix_str, trailing_minus) = if let Some(prefix) = hyphenated.strip_suffix("--") {
        (prefix, true)
    } else if hyphenated == "-" {
        ("", true)
    } else {
        (hyphenated.as_str(), false)
    };

    let mut raw_parts: Vec<&str> = if prefix_str.is_empty() {
        Vec::new()
    } else {
        prefix_str.split('-').collect()
    };
    if trailing_minus {
        raw_parts.push("-");
    }
    if raw_parts.is_empty() || raw_parts.iter().any(|p| p.is_empty()) {
        return Err(KeybindingError::InvalidSyntax);
    }

    let last_idx = raw_parts.len() - 1;
    let mut normalized_parts: Vec<&str> = Vec::with_capacity(raw_parts.len());
    for (idx, part) in raw_parts.into_iter().enumerate() {
        if idx < last_idx {
            let mapped = match part {
                "command" | "meta" | "super" | "win" => "cmd",
                "option" | "opt" => "alt",
                "control" => "ctrl",
                other => other,
            };
            normalized_parts.push(mapped);
        } else {
            let mapped = match part {
                "command" | "meta" => "cmd",
                "option" | "opt" => "alt",
                "control" => "ctrl",
                "return" => "enter",
                "esc" => "escape",
                "del" => "delete",
                "bs" => "backspace",
                "pgup" => "pageup",
                "pgdn" => "pagedown",
                other => other,
            };
            normalized_parts.push(mapped);
        }
    }

    let candidate = normalized_parts.join("-");
    let ks = gpui::Keystroke::parse_with_os(&candidate, gpui::OperatingSystem::Mac)
        .map_err(|_| KeybindingError::InvalidSyntax)?;

    if ks.key.is_empty() {
        return Err(KeybindingError::Empty);
    }
    if ks.is_modifier_key() {
        return Err(KeybindingError::ModifierOnly);
    }
    if !is_allowed_key(&ks.key) {
        return Err(KeybindingError::InvalidSyntax);
    }
    let has_primary_mod =
        ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt || ks.modifiers.function;
    if !has_primary_mod && !is_named_non_printable_key(&ks.key) {
        return Err(KeybindingError::BarePrintableKey);
    }

    Ok(ks.unparse(gpui::OperatingSystem::Mac))
}

/// Validates and normalizes user-entered keybinding text into canonical macOS-style
/// GPUI binding syntax (e.g. `"Shift+Cmd+M"` / `"⌘⇧M"` -> `"cmd-shift-m"`).
pub fn normalize_binding_input(raw: &str) -> Result<String, KeybindingError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(KeybindingError::Empty);
    }
    let mut strokes = Vec::new();
    for token in trimmed.split_whitespace() {
        strokes.push(normalize_single_stroke(token)?);
    }
    if strokes.is_empty() {
        return Err(KeybindingError::Empty);
    }
    Ok(strokes.join(" "))
}

/// Formats a canonical GPUI binding string into a platform-native badge label
/// (`⌘⇧M` on macOS, `Ctrl+Shift+M` on Linux/Windows).
pub fn format_binding_label(binding_str: &str) -> String {
    format_binding_label_for_os(binding_str, cfg!(target_os = "macos"))
}

/// OS-parameterized helper for deterministic cross-platform tests.
pub fn format_binding_label_for_os(binding_str: &str, is_mac: bool) -> String {
    let effective = if is_mac {
        binding_str.to_string()
    } else {
        linux_binding(binding_str)
    };
    let os = if is_mac {
        gpui::OperatingSystem::Mac
    } else {
        gpui::OperatingSystem::Linux
    };
    effective
        .split_whitespace()
        .map(|stroke| {
            let Ok(ks) = gpui::Keystroke::parse_with_os(stroke, os) else {
                return stroke.to_string();
            };
            if is_mac {
                let mut out = String::new();
                if ks.modifiers.control {
                    out.push('⌃');
                }
                if ks.modifiers.alt {
                    out.push('⌥');
                }
                if ks.modifiers.platform {
                    out.push('⌘');
                }
                if ks.modifiers.shift {
                    out.push('⇧');
                }
                match ks.key.as_str() {
                    "enter" => out.push('↩'),
                    "backspace" => out.push('⌫'),
                    "delete" => out.push('⌦'),
                    "escape" => out.push('⎋'),
                    "tab" => out.push('⇥'),
                    "space" => out.push_str("Space"),
                    "up" => out.push('↑'),
                    "down" => out.push('↓'),
                    "left" => out.push('←'),
                    "right" => out.push('→'),
                    other => out.push_str(&other.to_ascii_uppercase()),
                }
                out
            } else {
                let mut parts: Vec<String> = Vec::new();
                if ks.modifiers.control {
                    parts.push("Ctrl".to_string());
                }
                if ks.modifiers.alt {
                    parts.push("Alt".to_string());
                }
                if ks.modifiers.platform {
                    parts.push("Super".to_string());
                }
                if ks.modifiers.shift {
                    parts.push("Shift".to_string());
                }
                let key_label = match ks.key.as_str() {
                    "enter" => "Enter".to_string(),
                    "backspace" => "Backspace".to_string(),
                    "delete" => "Delete".to_string(),
                    "escape" => "Esc".to_string(),
                    "tab" => "Tab".to_string(),
                    "space" => "Space".to_string(),
                    "up" => "Up".to_string(),
                    "down" => "Down".to_string(),
                    "left" => "Left".to_string(),
                    "right" => "Right".to_string(),
                    "home" => "Home".to_string(),
                    "end" => "End".to_string(),
                    "pageup" => "PageUp".to_string(),
                    "pagedown" => "PageDown".to_string(),
                    "insert" => "Insert".to_string(),
                    other => other.to_ascii_uppercase(),
                };
                parts.push(key_label);
                parts.join("+")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Detects overlapping keybinding conflicts across all core shortcuts (including
/// active default aliases), loaded plugin shortcuts, and reserved Quit (`cmd-q`).
/// Returns `entry_id -> Vec<conflicting_title>` (plugin entries use `"plugin:<id>"`).
pub fn detect_shortcut_conflicts(
    overrides: &BTreeMap<String, String>,
    plugins: &[PluginShortcutRef],
) -> HashMap<String, Vec<String>> {
    struct ActiveBinding {
        id: String,
        title: String,
        scope: ShortcutScope,
        platform_key: String,
    }

    let mut active: Vec<ActiveBinding> = Vec::new();
    let canonical_platform = |raw: &str| -> String {
        let translated = binding(raw);
        let os = if cfg!(target_os = "macos") {
            gpui::OperatingSystem::Mac
        } else {
            gpui::OperatingSystem::Linux
        };
        translated
            .split_whitespace()
            .map(|stroke| {
                gpui::Keystroke::parse_with_os(stroke, os)
                    .map(|ks| ks.unparse(os))
                    .unwrap_or_else(|_| stroke.to_ascii_lowercase())
            })
            .collect::<Vec<_>>()
            .join(" ")
    };

    for entry in shortcut_catalog() {
        let title = (entry.title)();
        let is_custom = overrides.contains_key(entry.id);
        let eff = effective_binding(entry.id, entry.default_binding, overrides);
        active.push(ActiveBinding {
            id: entry.id.to_string(),
            title: title.clone(),
            scope: entry.scope,
            platform_key: canonical_platform(&eff),
        });
        if !is_custom {
            for alias in entry.default_aliases {
                active.push(ActiveBinding {
                    id: entry.id.to_string(),
                    title: title.clone(),
                    scope: entry.scope,
                    platform_key: canonical_platform(alias),
                });
            }
        }
    }

    for plugin in plugins {
        active.push(ActiveBinding {
            id: format!("plugin:{}", plugin.id),
            title: plugin.title.clone(),
            scope: ShortcutScope::Plugin,
            platform_key: canonical_platform(&plugin.binding),
        });
    }

    const RESERVED_QUIT_ID: &str = "__reserved_quit__";
    active.push(ActiveBinding {
        id: RESERVED_QUIT_ID.to_string(),
        title: t!("menu-quit"),
        scope: ShortcutScope::Global,
        platform_key: canonical_platform("cmd-q"),
    });

    let mut conflicts: HashMap<String, Vec<String>> = HashMap::new();
    for i in 0..active.len() {
        for j in 0..active.len() {
            if i == j || active[i].id == active[j].id {
                continue;
            }
            if active[i].id == RESERVED_QUIT_ID {
                continue;
            }
            if active[i].scope.overlaps(active[j].scope)
                && active[i].platform_key == active[j].platform_key
            {
                let list = conflicts.entry(active[i].id.clone()).or_default();
                if !list.contains(&active[j].title) {
                    list.push(active[j].title.clone());
                }
            }
        }
    }
    conflicts
}

/// A shortcut label: `⌘⇧T` on macOS, `Ctrl+Shift+T` elsewhere.
pub fn label(keys: &str) -> String {
    if cfg!(target_os = "macos") {
        keys.to_string()
    } else {
        linux_label(keys)
    }
}

/// Shortcut labels inside a sentence, e.g. "… reload them (⌘⇧R)".
pub fn in_text(text: &str) -> String {
    if cfg!(target_os = "macos") {
        text.to_string()
    } else {
        linux_text(text)
    }
}

fn linux_binding(keys: &str) -> String {
    if let Some(found) = LINUX_OVERRIDES.iter().find(|entry| entry.0 == keys) {
        return found.1.to_string();
    }
    // A plugin may ask for `ctrl-cmd-x`; both are Ctrl here.
    keys.replace("cmd-", "ctrl-").replace("ctrl-ctrl-", "ctrl-")
}

fn linux_label(keys: &str) -> String {
    if let Some(found) = LINUX_OVERRIDES.iter().find(|entry| entry.2 == keys) {
        return found.3.to_string();
    }
    keys.split(' ')
        .map(|keystroke| {
            let (mut ctrl, mut alt, mut shift) = (false, false, false);
            let mut key = String::new();
            for character in keystroke.chars() {
                match character {
                    '⌘' | '⌃' => ctrl = true,
                    '⌥' => alt = true,
                    '⇧' => shift = true,
                    '↩' => key.push_str("Enter"),
                    other => key.push(other),
                }
            }
            let mut parts = Vec::new();
            if ctrl {
                parts.push("Ctrl");
            }
            if alt {
                parts.push("Alt");
            }
            if shift {
                parts.push("Shift");
            }
            if !key.is_empty() {
                parts.push(&key);
            }
            parts.join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Translates every run that starts with a modifier symbol and ends at the
/// next character that cannot be part of a shortcut.
fn linux_text(text: &str) -> String {
    let is_modifier = |character: char| "⌘⌃⌥⇧".contains(character);
    let mut result = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if !is_modifier(character) {
            result.push(character);
            continue;
        }
        let mut shortcut = String::from(character);
        while let Some(&next) = characters.peek() {
            // Latin letters only: in Chinese the sentence goes on without a space.
            if is_modifier(next) || next.is_ascii_alphanumeric() || next == '↩' || next == ',' {
                shortcut.push(next);
                characters.next();
            } else {
                break;
            }
        }
        result.push_str(&linux_label(&shortcut));
    }
    result
}

/// One entry in the unified keyboard shortcuts catalog displayed in Settings.
#[derive(Clone, Copy)]
pub struct ShortcutCatalogEntry {
    pub id: &'static str,
    pub category: fn() -> String,
    pub title: fn() -> String,
    pub default_binding: &'static str,
    pub default_aliases: &'static [&'static str],
    pub scope: ShortcutScope,
    #[cfg_attr(not(test), allow(dead_code))]
    pub mac_label: &'static str,
}

fn cat_general() -> String { t!("shortcuts-cat-general") }
fn cat_chat() -> String { t!("shortcuts-cat-chat") }
fn cat_inspector() -> String { t!("shortcuts-cat-inspector") }

fn sc_settings() -> String { t!("menu-settings") }
fn sc_search_sessions() -> String { t!("menu-search-sessions") }
fn sc_add_project() -> String { t!("menu-add-project") }
fn sc_left_panel() -> String { t!("menu-left-panel") }
fn sc_right_panel() -> String { t!("menu-right-panel") }
fn sc_bigger_text() -> String { t!("menu-bigger-text") }
fn sc_smaller_text() -> String { t!("menu-smaller-text") }
fn sc_default_text() -> String { t!("menu-default-text-size") }
fn sc_new_session() -> String { t!("menu-new-session") }
fn sc_close_session() -> String { t!("menu-close-session") }
fn sc_change_model() -> String { t!("menu-change-model") }
fn sc_perm_mode() -> String { t!("shortcuts-permission-mode") }
fn sc_session_tree() -> String { t!("menu-session-tree") }
fn sc_compact() -> String { t!("chat-compact-context") }
fn sc_pause_run() -> String { t!("shortcuts-pause-run") }
fn sc_force_abort() -> String { t!("shortcuts-force-abort") }
fn sc_follow_up() -> String { t!("chat-follow-up") }
fn sc_approve_once() -> String { t!("shortcuts-approve-once") }
fn sc_approve_session() -> String { t!("shortcuts-approve-session") }
fn sc_reject_perm() -> String { t!("shortcuts-reject-permission") }
fn sc_terminal() -> String { t!("menu-terminal") }
fn sc_sidecar() -> String { t!("menu-sidecar") }
fn sc_reload_sessions() -> String { t!("menu-reload-sessions") }
fn sc_find() -> String { t!("menu-find") }
fn sc_back() -> String { t!("titlebar-history-back") }
fn sc_forward() -> String { t!("titlebar-history-forward") }

const SHORTCUT_CATALOG: &[ShortcutCatalogEntry] = &[
    ShortcutCatalogEntry {
        id: "open_settings",
        category: cat_general,
        title: sc_settings,
        default_binding: "cmd-,",
        default_aliases: &[],
        scope: ShortcutScope::Global,
        mac_label: "⌘,",
    },
    ShortcutCatalogEntry {
        id: "search_sessions",
        category: cat_general,
        title: sc_search_sessions,
        default_binding: "cmd-shift-f",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘⇧F",
    },
    ShortcutCatalogEntry {
        id: "add_project",
        category: cat_general,
        title: sc_add_project,
        default_binding: "cmd-o",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘O",
    },
    ShortcutCatalogEntry {
        id: "toggle_left_panel",
        category: cat_general,
        title: sc_left_panel,
        default_binding: "cmd-b",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘B",
    },
    ShortcutCatalogEntry {
        id: "toggle_right_panel",
        category: cat_general,
        title: sc_right_panel,
        default_binding: "cmd-r",
        default_aliases: &["alt-cmd-i"],
        scope: ShortcutScope::Hub,
        mac_label: "⌘R",
    },
    ShortcutCatalogEntry {
        id: "increase_text_size",
        category: cat_general,
        title: sc_bigger_text,
        default_binding: "cmd-+",
        default_aliases: &["cmd-="],
        scope: ShortcutScope::Hub,
        mac_label: "⌘+",
    },
    ShortcutCatalogEntry {
        id: "decrease_text_size",
        category: cat_general,
        title: sc_smaller_text,
        default_binding: "cmd--",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘-",
    },
    ShortcutCatalogEntry {
        id: "reset_text_size",
        category: cat_general,
        title: sc_default_text,
        default_binding: "cmd-0",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘0",
    },
    ShortcutCatalogEntry {
        id: "new_session",
        category: cat_chat,
        title: sc_new_session,
        default_binding: "cmd-n",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘N",
    },
    ShortcutCatalogEntry {
        id: "close_session",
        category: cat_chat,
        title: sc_close_session,
        default_binding: "cmd-w",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘W",
    },
    ShortcutCatalogEntry {
        id: "change_model",
        category: cat_chat,
        title: sc_change_model,
        default_binding: "cmd-shift-m",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘⇧M",
    },
    ShortcutCatalogEntry {
        id: "permission_mode",
        category: cat_chat,
        title: sc_perm_mode,
        default_binding: "cmd-shift-a",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘⇧A",
    },
    ShortcutCatalogEntry {
        id: "session_tree",
        category: cat_chat,
        title: sc_session_tree,
        default_binding: "cmd-shift-t",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘⇧T",
    },
    ShortcutCatalogEntry {
        id: "compact",
        category: cat_chat,
        title: sc_compact,
        default_binding: "cmd-shift-c",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘⇧C",
    },
    ShortcutCatalogEntry {
        id: "pause_run",
        category: cat_chat,
        title: sc_pause_run,
        default_binding: "alt-cmd-p",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌥⌘P",
    },
    ShortcutCatalogEntry {
        id: "force_abort",
        category: cat_chat,
        title: sc_force_abort,
        default_binding: "cmd-.",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘.",
    },
    ShortcutCatalogEntry {
        id: "follow_up",
        category: cat_chat,
        title: sc_follow_up,
        default_binding: "alt-enter",
        default_aliases: &[],
        scope: ShortcutScope::Composer,
        mac_label: "⌥↩",
    },
    ShortcutCatalogEntry {
        id: "approve_once",
        category: cat_chat,
        title: sc_approve_once,
        default_binding: "alt-cmd-y",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌥⌘Y",
    },
    ShortcutCatalogEntry {
        id: "approve_session",
        category: cat_chat,
        title: sc_approve_session,
        default_binding: "alt-cmd-s",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌥⌘S",
    },
    ShortcutCatalogEntry {
        id: "reject_permission",
        category: cat_chat,
        title: sc_reject_perm,
        default_binding: "alt-cmd-n",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌥⌘N",
    },
    ShortcutCatalogEntry {
        id: "toggle_terminal",
        category: cat_inspector,
        title: sc_terminal,
        default_binding: "cmd-j",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘J",
    },
    ShortcutCatalogEntry {
        id: "toggle_sidecar",
        category: cat_inspector,
        title: sc_sidecar,
        default_binding: "alt-cmd-l",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌥⌘L",
    },
    ShortcutCatalogEntry {
        id: "reload_sessions",
        category: cat_inspector,
        title: sc_reload_sessions,
        default_binding: "cmd-shift-r",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘⇧R",
    },
    ShortcutCatalogEntry {
        id: "find",
        category: cat_inspector,
        title: sc_find,
        default_binding: "cmd-f",
        default_aliases: &[],
        scope: ShortcutScope::Chat,
        mac_label: "⌘F",
    },
    ShortcutCatalogEntry {
        id: "history_back",
        category: cat_inspector,
        title: sc_back,
        default_binding: "cmd-[",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘[",
    },
    ShortcutCatalogEntry {
        id: "history_forward",
        category: cat_inspector,
        title: sc_forward,
        default_binding: "cmd-]",
        default_aliases: &[],
        scope: ShortcutScope::Hub,
        mac_label: "⌘]",
    },
];

pub fn shortcut_catalog() -> &'static [ShortcutCatalogEntry] {
    SHORTCUT_CATALOG
}

#[cfg(test)]
mod tests {
    use super::{linux_binding, linux_label, linux_text};

    #[test]
    fn linux_bindings() {
        assert_eq!(linux_binding("cmd-n"), "ctrl-n");
        assert_eq!(linux_binding("cmd-shift-t"), "ctrl-shift-t");
        assert_eq!(linux_binding("ctrl-cmd-x"), "ctrl-x");
        assert_eq!(linux_binding("escape"), "escape");
        // Not the terminal's copy shortcut.
        assert_eq!(linux_binding("cmd-shift-c"), "ctrl-alt-c");
    }

    #[test]
    fn linux_labels() {
        assert_eq!(linux_label("⌘N"), "Ctrl+N");
        assert_eq!(linux_label("⌘⇧T"), "Ctrl+Shift+T");
        assert_eq!(linux_label("⌥Enter"), "Alt+Enter");
        assert_eq!(linux_label("⌘↩"), "Ctrl+Enter");
        assert_eq!(linux_label("⌘1"), "Ctrl+1");
        assert_eq!(linux_label("⌘,"), "Ctrl+,");
        assert_eq!(linux_label("⌘⇧C"), "Ctrl+Alt+C");
    }

    #[test]
    fn linux_labels_in_sentences() {
        assert_eq!(
            linux_text("until you reload them (⌘⇧R)."),
            "until you reload them (Ctrl+Shift+R)."
        );
        assert_eq!(linux_text("no shortcut here"), "no shortcut here");
        // Translated texts: the letters of the sentence are not the key.
        assert_eq!(
            linux_text("Перезагрузите сессии (⌘⇧R), когда работа закончится"),
            "Перезагрузите сессии (Ctrl+Shift+R), когда работа закончится"
        );
        assert_eq!(
            linux_text("按⌘⇧R重新加载（⌘⇧R）之前"),
            "按Ctrl+Shift+R重新加载（Ctrl+Shift+R）之前"
        );
    }

    #[test]
    fn shortcut_catalog_covers_core_actions_and_translates_platforms() {
        let catalog = super::shortcut_catalog();
        assert!(catalog.len() >= 15);
        for entry in catalog {
            assert!(!(entry.title)().trim().is_empty());
            assert!(!entry.mac_label.trim().is_empty());
            assert!(!super::label(entry.mac_label).trim().is_empty());
        }
        assert!(catalog.iter().any(|e| e.mac_label == "⌘,"));
        assert!(catalog.iter().any(|e| e.mac_label == "⌘N"));
        assert!(catalog.iter().any(|e| e.mac_label == "⌘⇧M"));
        assert!(catalog.iter().any(|e| e.mac_label == "⌘⇧A"));
        assert_eq!(linux_label("⌘⇧C"), "Ctrl+Alt+C");
    }

    #[test]
    fn normalize_binding_input_validates_aliases_symbols_and_rejects_unsafe_bare_keys() {
        assert_eq!(
            super::normalize_binding_input("Shift+Cmd+M").unwrap(),
            "cmd-shift-m"
        );
        assert_eq!(
            super::normalize_binding_input("option-return").unwrap(),
            "alt-enter"
        );
        assert_eq!(
            super::normalize_binding_input("⌘⇧M").unwrap(),
            "cmd-shift-m"
        );
        assert_eq!(super::normalize_binding_input("⌥↩").unwrap(), "alt-enter");
        assert_eq!(super::normalize_binding_input("cmd--").unwrap(), "cmd--");
        assert_eq!(super::normalize_binding_input("cmd-+").unwrap(), "cmd-+");
        assert_eq!(super::normalize_binding_input("cmd-,").unwrap(), "cmd-,");
        assert_eq!(super::normalize_binding_input("f12").unwrap(), "f12");
        assert_eq!(
            super::normalize_binding_input("cmd-k cmd-s").unwrap(),
            "cmd-k cmd-s"
        );

        assert!(super::normalize_binding_input("").is_err());
        assert!(super::normalize_binding_input("   ").is_err());
        assert!(super::normalize_binding_input("cmd").is_err());
        assert!(super::normalize_binding_input("shift").is_err());
        assert!(super::normalize_binding_input("a").is_err());
        assert!(super::normalize_binding_input("shift-a").is_err());
        assert!(super::normalize_binding_input("space").is_err());
        assert!(super::normalize_binding_input("cmd-foo-bar").is_err());
    }

    #[test]
    fn format_binding_label_renders_platform_badges() {
        assert_eq!(super::format_binding_label_for_os("cmd-shift-m", true), "⌘⇧M");
        assert_eq!(
            super::format_binding_label_for_os("cmd-shift-m", false),
            "Ctrl+Shift+M"
        );
        assert_eq!(super::format_binding_label_for_os("alt-cmd-p", true), "⌥⌘P");
        assert_eq!(
            super::format_binding_label_for_os("alt-cmd-p", false),
            "Ctrl+Alt+P"
        );
        assert_eq!(super::format_binding_label_for_os("cmd-shift-c", true), "⌘⇧C");
        assert_eq!(
            super::format_binding_label_for_os("cmd-shift-c", false),
            "Ctrl+Alt+C"
        );
        assert_eq!(super::format_binding_label_for_os("alt-enter", true), "⌥↩");
        assert_eq!(
            super::format_binding_label_for_os("alt-enter", false),
            "Alt+Enter"
        );
        assert_eq!(super::format_binding_label_for_os("cmd--", true), "⌘-");
        assert_eq!(super::format_binding_label_for_os("cmd--", false), "Ctrl+-");
        assert_eq!(super::format_binding_label_for_os("f12", true), "F12");
        assert_eq!(super::format_binding_label_for_os("f12", false), "F12");
    }

    #[test]
    fn catalog_entries_have_unique_ids_valid_defaults_and_zero_default_conflicts() {
        let mut seen = std::collections::HashSet::new();
        for entry in super::shortcut_catalog() {
            assert!(!entry.id.is_empty());
            assert!(seen.insert(entry.id), "duplicate id {}", entry.id);
            assert!(
                super::normalize_binding_input(entry.default_binding).is_ok(),
                "invalid default binding {} for {}",
                entry.default_binding,
                entry.id
            );
        }
        let conflicts = super::detect_shortcut_conflicts(&std::collections::BTreeMap::new(), &[]);
        assert!(conflicts.is_empty(), "unexpected default conflicts: {conflicts:?}");
    }

    #[test]
    fn detect_shortcut_conflicts_catches_core_plugin_and_quit_collisions() {
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert("change_model".to_string(), "cmd-n".to_string());
        let conflicts = super::detect_shortcut_conflicts(&overrides, &[]);
        assert!(conflicts.contains_key("change_model"));
        assert!(conflicts.contains_key("new_session"));

        let mut plugin_overrides = std::collections::BTreeMap::new();
        plugin_overrides.insert("change_model".to_string(), "cmd-shift-d".to_string());
        let plugin_cmds = vec![super::PluginShortcutRef {
            id: "demo.go".to_string(),
            title: "Demo Go".to_string(),
            binding: "cmd-shift-d".to_string(),
        }];
        let plugin_conflicts = super::detect_shortcut_conflicts(&plugin_overrides, &plugin_cmds);
        assert!(
            plugin_conflicts
                .get("change_model")
                .is_some_and(|list| list.iter().any(|t| t == "Demo Go"))
        );
        assert!(plugin_conflicts.contains_key("plugin:demo.go"));

        let mut quit_overrides = std::collections::BTreeMap::new();
        quit_overrides.insert("change_model".to_string(), "cmd-q".to_string());
        let quit_conflicts = super::detect_shortcut_conflicts(&quit_overrides, &[]);
        assert!(quit_conflicts.contains_key("change_model"));

        let mut alias_overrides = std::collections::BTreeMap::new();
        alias_overrides.insert("change_model".to_string(), "cmd-=".to_string());
        let alias_conflicts = super::detect_shortcut_conflicts(&alias_overrides, &[]);
        assert!(alias_conflicts.contains_key("change_model"));
        assert!(alias_conflicts.contains_key("increase_text_size"));

        let mut clean_overrides = std::collections::BTreeMap::new();
        clean_overrides.insert("change_model".to_string(), "alt-cmd-m".to_string());
        assert!(super::detect_shortcut_conflicts(&clean_overrides, &[]).is_empty());
    }
}
