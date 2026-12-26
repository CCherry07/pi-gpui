//! Shortcuts are written the macOS way in the code (`cmd-n`, `⌘N`). On Linux
//! the command key is Ctrl, so bindings and labels are translated here.

/// Shortcuts that would collide with a Linux habit get their own keys there:
/// (macOS binding, Linux binding, macOS label, Linux label).
const LINUX_OVERRIDES: &[(&str, &str, &str, &str)] = &[
    // Ctrl+Shift+C copies in every Linux terminal; it must not compact the session.
    ("cmd-shift-c", "ctrl-alt-c", "⌘⇧C", "Ctrl+Alt+C"),
];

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
    let translated = binding(keys);
    let context_predicate = context
        .map(|ctx| std::rc::Rc::new(gpui::KeyBindingContextPredicate::parse(ctx).unwrap()));
    gpui::KeyBinding::load(
        &translated,
        Box::new(action),
        context_predicate,
        false,
        None,
        cx,
    )
    .unwrap()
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
    pub category: fn() -> String,
    pub title: fn() -> String,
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
    ShortcutCatalogEntry { category: cat_general, title: sc_settings, mac_label: "⌘," },
    ShortcutCatalogEntry { category: cat_general, title: sc_search_sessions, mac_label: "⌘⇧F" },
    ShortcutCatalogEntry { category: cat_general, title: sc_add_project, mac_label: "⌘O" },
    ShortcutCatalogEntry { category: cat_general, title: sc_left_panel, mac_label: "⌘B" },
    ShortcutCatalogEntry { category: cat_general, title: sc_right_panel, mac_label: "⌘R" },
    ShortcutCatalogEntry { category: cat_general, title: sc_bigger_text, mac_label: "⌘+" },
    ShortcutCatalogEntry { category: cat_general, title: sc_smaller_text, mac_label: "⌘-" },
    ShortcutCatalogEntry { category: cat_general, title: sc_default_text, mac_label: "⌘0" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_new_session, mac_label: "⌘N" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_close_session, mac_label: "⌘W" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_change_model, mac_label: "⌘⇧M" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_perm_mode, mac_label: "⌘⇧A" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_session_tree, mac_label: "⌘⇧T" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_compact, mac_label: "⌘⇧C" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_pause_run, mac_label: "⌥⌘P" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_force_abort, mac_label: "⌘." },
    ShortcutCatalogEntry { category: cat_chat, title: sc_follow_up, mac_label: "⌥↩" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_approve_once, mac_label: "⌥⌘Y" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_approve_session, mac_label: "⌥⌘S" },
    ShortcutCatalogEntry { category: cat_chat, title: sc_reject_perm, mac_label: "⌥⌘N" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_terminal, mac_label: "⌘J" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_sidecar, mac_label: "⌥⌘L" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_reload_sessions, mac_label: "⌘⇧R" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_find, mac_label: "⌘F" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_back, mac_label: "⌘[" },
    ShortcutCatalogEntry { category: cat_inspector, title: sc_forward, mac_label: "⌘]" },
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
}
