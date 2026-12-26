//! Cross-window bridge between the main `HubView` window and the standalone
//! single-instance `SettingsWindow`.

use std::path::{Path, PathBuf};

use gpui::{
    App, Bounds, Entity, Focusable as _, Global, SharedString, TitlebarOptions, WeakEntity,
    WindowBounds, WindowHandle, WindowId, WindowOptions, prelude::*, px, size,
};

use crate::chat::ChatView;
use crate::hub::HubView;
use crate::pi::Installation;
use crate::pi_updates;
use crate::plugins::PluginRegistry;
use crate::settings::Settings;
use crate::settings_ui::SettingsWindow;
use crate::setups::SetupKey;

/// All 15 tabs of the Settings Center, organized across 4 groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Composer,
    Shortcuts,
    Features,
    Mcp,
    Skills,
    Plugins,
    PiSetups,
    Providers,
    UsageBudget,
    Projects,
    Git,
    Permissions,
    Sessions,
}

impl SettingsTab {
    #[cfg(test)]
    pub const ALL: [Self; 15] = [
        Self::General,
        Self::Appearance,
        Self::Composer,
        Self::Shortcuts,
        Self::Features,
        Self::Mcp,
        Self::Skills,
        Self::Plugins,
        Self::PiSetups,
        Self::Providers,
        Self::UsageBudget,
        Self::Projects,
        Self::Git,
        Self::Permissions,
        Self::Sessions,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Composer => "composer",
            Self::Shortcuts => "shortcuts",
            Self::Features => "features",
            Self::Mcp => "mcp",
            Self::Skills => "skills",
            Self::Plugins => "plugins",
            Self::PiSetups => "pi-setups",
            Self::Providers => "providers",
            Self::UsageBudget => "usage-budget",
            Self::Projects => "projects",
            Self::Git => "git",
            Self::Permissions => "permissions",
            Self::Sessions => "sessions",
        }
    }

    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().trim_matches('/').to_ascii_lowercase().as_str() {
            "general" => Self::General,
            "appearance" | "theme" | "themes" => Self::Appearance,
            "composer" | "input" => Self::Composer,
            "shortcuts" | "keybindings" | "keys" => Self::Shortcuts,
            "features" => Self::Features,
            "mcp" => Self::Mcp,
            "skills" => Self::Skills,
            "plugins" | "packages" | "plugins-packages" => Self::Plugins,
            "pi-setups" | "pi" | "setups" | "diagnostics" => Self::PiSetups,
            "providers" | "auth" | "models" => Self::Providers,
            "usage-budget" | "usage" | "budget" => Self::UsageBudget,
            "projects" => Self::Projects,
            "git" | "worktree" | "diff" => Self::Git,
            "permissions" | "permission" => Self::Permissions,
            "sessions" | "session" => Self::Sessions,
            _ => Self::General,
        }
    }
}

/// Global action: open or focus the standalone Settings window (keeping its
/// last-visited tab or opening `General`).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = settings_window, no_json)]
pub struct OpenSettings;

/// Global action: open or focus the standalone Settings window at a specific tab
/// and optional search highlight key.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = settings_window, no_json)]
pub struct OpenSettingsTab {
    pub tab: SettingsTab,
    pub focus_key: Option<SharedString>,
}

/// Persisted standalone Settings window geometry and last-opened tab, stored in
/// `<app_data_dir>/settings-state.json` (isolated from `HubView`'s `state.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsWindowState {
    pub width: f32,
    pub height: f32,
    pub last_tab: SettingsTab,
}

impl Default for SettingsWindowState {
    fn default() -> Self {
        Self {
            width: 960.,
            height: 680.,
            last_tab: SettingsTab::General,
        }
    }
}

impl SettingsWindowState {
    pub fn default_path() -> Option<PathBuf> {
        Some(crate::sessions::app_data_directory()?.join("settings-state.json"))
    }

    pub fn load() -> Self {
        Self::default_path()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Self::default();
        };
        let defaults = Self::default();
        let width = value["width"]
            .as_f64()
            .map(|w| (w as f32).clamp(720., 1800.))
            .unwrap_or(defaults.width);
        let height = value["height"]
            .as_f64()
            .map(|h| (h as f32).clamp(520., 1400.))
            .unwrap_or(defaults.height);
        let last_tab = value["last_tab"]
            .as_str()
            .map(SettingsTab::from_slug)
            .unwrap_or(defaults.last_tab);
        Self {
            width,
            height,
            last_tab,
        }
    }

    pub fn save(&self) {
        if let Some(path) = Self::default_path() {
            let _ = self.save_to(&path);
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        crate::pi_config::lock::patch_json_file(path, |map| {
            map.insert("width".into(), serde_json::json!(self.width.round() as u32));
            map.insert(
                "height".into(),
                serde_json::json!(self.height.round() as u32),
            );
            map.insert("last_tab".into(), serde_json::json!(self.last_tab.slug()));
            Ok(())
        })
        .map(drop)
    }
}

/// Pure single-instance router state machine for main + Settings windows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowRouterState {
    pub main_window: Option<WindowId>,
    pub settings_window: Option<WindowId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenSettingsDecision {
    FocusExisting(WindowId),
    CreateNew,
}

impl WindowRouterState {
    pub fn request_open_settings(&self) -> OpenSettingsDecision {
        match self.settings_window {
            Some(id) => OpenSettingsDecision::FocusExisting(id),
            None => OpenSettingsDecision::CreateNew,
        }
    }

    /// Updates router bookkeeping when `closed` is destroyed. Returns
    /// `Some(settings_window_id)` when closing the main window should trigger
    /// a deferred cascade-close of the Settings window.
    pub fn on_window_closed(&mut self, closed: WindowId) -> Option<WindowId> {
        if self.settings_window == Some(closed) {
            self.settings_window = None;
            return None;
        }
        if self.main_window == Some(closed) {
            self.main_window = None;
            return self.settings_window.take();
        }
        None
    }
}

#[derive(Clone, Debug)]
pub enum SetupInstallSnapshot {
    Checking,
    Ready(Installation),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct SetupRuntimeSnapshot {
    pub key: SetupKey,
    pub is_remote: bool,
    pub installation: SetupInstallSnapshot,
    pub updates: pi_updates::Updates,
    pub checking_updates: bool,
    pub updating: bool,
}

/// Live runtime state mirrored from `HubView` so `SettingsWindow` can observe
/// changes reactively without holding a cyclic entity reference.
#[derive(Default)]
pub struct RuntimeRegistry {
    pub active_workspace: Option<PathBuf>,
    pub active_chat: Option<WeakEntity<ChatView>>,
    pub workspaces: Vec<PathBuf>,
    pub hidden_sessions_count: usize,
    pub setups: Vec<SetupRuntimeSnapshot>,
    pub plugins: Option<WeakEntity<PluginRegistry>>,
    pub pending_login_setup: Option<SetupKey>,
    pub pending_login_provider: Option<String>,
    pub last_update_log: Option<(SetupKey, String, bool)>,
}

impl RuntimeRegistry {
    pub fn setup_snapshot(&self, key: &SetupKey) -> Option<&SetupRuntimeSnapshot> {
        self.setups.iter().find(|entry| &entry.key == key)
    }
}

/// Commands dispatched from `SettingsWindow` back to the main `HubView`.
#[derive(Clone, Debug)]
pub enum HubCommand {
    ReloadAllSessions,
    ReloadSetupSessions(SetupKey),
    RecheckPi(SetupKey),
    CheckPiUpdates(SetupKey),
    RunPiUpdate {
        key: SetupKey,
        label: String,
        args: Vec<String>,
    },
    OpenFileInInspector {
        path: PathBuf,
        line: Option<u32>,
    },
    OpenSession {
        workspace: PathBuf,
        session_path: PathBuf,
    },
    ReconnectMachine(String),
    RestoreHiddenSessions,
    NotifyProvidersChanged(SetupKey),
    FocusMainWindow,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingOpenSettings {
    pub tab: Option<SettingsTab>,
    pub focus_key: Option<SharedString>,
    pub pending: bool,
}

impl PendingOpenSettings {
    pub fn record(&mut self, tab: Option<SettingsTab>, focus_key: Option<SharedString>) {
        self.tab = tab;
        self.focus_key = focus_key;
        self.pending = true;
    }

    pub fn take_request(&mut self) -> Option<(Option<SettingsTab>, Option<SharedString>)> {
        if !self.pending {
            return None;
        }
        self.pending = false;
        Some((self.tab.take(), self.focus_key.take()))
    }
}

/// Global coordinator bridging `HubView` and the standalone `SettingsWindow`.
pub struct AppBridge {
    pub main_window: Option<WindowHandle<HubView>>,
    pub main_window_active: bool,
    pub settings_window: Option<WindowHandle<SettingsWindow>>,
    pub opening_settings: bool,
    pub pending_open: PendingOpenSettings,
    pub runtime: Entity<RuntimeRegistry>,
    pub router: WindowRouterState,
    pub window_state: SettingsWindowState,
}

impl Global for AppBridge {}

impl AppBridge {
    pub fn init(cx: &mut App) {
        let runtime = cx.new(|_| RuntimeRegistry::default());
        cx.set_global(Self {
            main_window: None,
            main_window_active: true,
            settings_window: None,
            opening_settings: false,
            pending_open: PendingOpenSettings::default(),
            runtime,
            router: WindowRouterState::default(),
            window_state: SettingsWindowState::load(),
        });
    }

    pub fn runtime(cx: &App) -> Entity<RuntimeRegistry> {
        cx.global::<Self>().runtime.clone()
    }

    pub fn register_main_window(window: WindowHandle<HubView>, cx: &mut App) {
        if cx.has_global::<Self>() {
            let bridge = cx.global_mut::<Self>();
            bridge.main_window = Some(window);
            bridge.main_window_active = true;
            bridge.router.main_window = Some(window.window_id());
        }
    }

    pub fn set_main_window_active(active: bool, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>().main_window_active = active;
        }
    }

    pub fn is_main_window_active(cx: &App) -> bool {
        cx.try_global::<Self>()
            .map(|b| b.main_window_active)
            .unwrap_or(false)
    }

    pub fn is_active_chat(chat_id: gpui::EntityId, cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|b| b.runtime.read(cx).active_chat.as_ref().map(|w| w.entity_id()))
            == Some(chat_id)
    }

    pub fn save_window_state(width: f32, height: f32, last_tab: SettingsTab, cx: &mut App) {
        if cx.has_global::<Self>() {
            let bridge = cx.global_mut::<Self>();
            bridge.window_state = SettingsWindowState {
                width: width.clamp(720., 1800.),
                height: height.clamp(520., 1400.),
                last_tab,
            };
            bridge.window_state.save();
        }
    }

    pub fn open_settings(
        tab: Option<SettingsTab>,
        focus_key: Option<SharedString>,
        cx: &mut App,
    ) {
        // Pull a fresh runtime snapshot from the main HubView before showing Settings.
        if let Some(main_window) = cx.try_global::<Self>().and_then(|b| b.main_window) {
            let _ = main_window.update(cx, |hub, _, cx| hub.sync_runtime_registry(cx));
        }

        if cx.try_global::<Self>().is_some_and(|b| b.opening_settings) {
            if cx.has_global::<Self>() {
                cx.global_mut::<Self>().pending_open.record(tab, focus_key);
            }
            return;
        }
        let Some(bridge) = cx.try_global::<Self>() else {
            return;
        };
        let target_tab = tab.unwrap_or(bridge.window_state.last_tab);

        // Reuse existing window if still open.
        if let OpenSettingsDecision::FocusExisting(_) = bridge.router.request_open_settings()
            && let Some(existing) = bridge.settings_window
        {
            let updated = existing.update(cx, |view, window, cx| {
                if tab.is_some() || focus_key.is_some() {
                    view.select_tab(target_tab, focus_key.clone(), cx);
                }
                window.activate_window();
                window.focus(&view.focus_handle(cx), cx);
            });
            if updated.is_ok() {
                cx.activate(true);
                return;
            }
            // Stale handle: clear and open a fresh window below.
            if cx.has_global::<Self>() {
                let bridge = cx.global_mut::<Self>();
                bridge.settings_window = None;
                bridge.router.settings_window = None;
            }
        }

        let state = cx
            .try_global::<Self>()
            .map(|b| b.window_state)
            .unwrap_or_default();
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>().opening_settings = true;
        }
        let bounds = Bounds::centered(None, size(px(state.width), px(state.height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(t!("settings-title").into()),
                appears_transparent: true,
                traffic_light_position: Some(crate::hub::traffic_light_position(Settings::get(cx))),
            }),
            window_decorations: (!cfg!(target_os = "macos"))
                .then_some(gpui::WindowDecorations::Client),
            app_id: Some("pi-code".into()),
            ..Default::default()
        };

        let open_tab = target_tab;
        cx.spawn(async move |cx| {
            let result = cx
                .open_window(options, move |window, cx| {
                    cx.new(|cx| SettingsWindow::new(open_tab, focus_key.clone(), window, cx))
                })
                .await;
            cx.update(|cx| {
                let pending_req = if cx.has_global::<Self>() {
                    let bridge = cx.global_mut::<Self>();
                    bridge.opening_settings = false;
                    bridge.pending_open.take_request()
                } else {
                    None
                };
                if let Ok(handle) = result {
                    let final_tab = pending_req
                        .as_ref()
                        .and_then(|(t, _)| *t)
                        .unwrap_or(open_tab);
                    if cx.has_global::<Self>() {
                        let bridge = cx.global_mut::<Self>();
                        bridge.settings_window = Some(handle);
                        bridge.router.settings_window = Some(handle.window_id());
                        bridge.window_state.last_tab = final_tab;
                        bridge.window_state.save();
                    }
                    let _ = handle.update(cx, |view, window, cx| {
                        if let Some((p_tab, p_key)) = pending_req
                            && (p_tab.is_some() || p_key.is_some())
                        {
                            view.select_tab(final_tab, p_key, cx);
                        }
                        window.activate_window();
                        window.focus(&view.focus_handle(cx), cx);
                    });
                    cx.activate(true);
                }
            });
        })
        .detach();
    }

    /// Synchronizes closed window state and cascade-closes `SettingsWindow`
    /// via `cx.defer` when the main window closes (preventing GPUI borrow panics).
    pub fn handle_window_closed(cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        let open_ids: Vec<WindowId> = cx.windows().iter().map(|w| w.window_id()).collect();
        let bridge = cx.global_mut::<Self>();
        let mut settings_to_close: Option<WindowHandle<SettingsWindow>> = None;

        if let Some(settings_id) = bridge.router.settings_window
            && !open_ids.contains(&settings_id)
        {
            bridge.router.on_window_closed(settings_id);
            bridge.settings_window = None;
        }
        if let Some(main_id) = bridge.router.main_window
            && !open_ids.contains(&main_id)
        {
            if bridge.router.on_window_closed(main_id).is_some() {
                settings_to_close = bridge.settings_window.take();
            }
            bridge.main_window = None;
        }

        if let Some(settings_handle) = settings_to_close {
            cx.defer(move |cx| {
                let _ = settings_handle.update(cx, |_, window, _| {
                    window.remove_window();
                });
            });
        }
    }

    pub fn dispatch(command: HubCommand, cx: &mut App) {
        let Some(main_window) = cx.try_global::<Self>().and_then(|b| b.main_window) else {
            return;
        };
        let _ = main_window.update(cx, |hub, window, cx| {
            hub.handle_bridge_command(command, window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-bridge-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_tab_slug_parsing_falls_back_to_general() {
        for tab in SettingsTab::ALL {
            assert_eq!(SettingsTab::from_slug(tab.slug()), tab);
        }
        assert_eq!(SettingsTab::from_slug("pi"), SettingsTab::PiSetups);
        assert_eq!(SettingsTab::from_slug("setups"), SettingsTab::PiSetups);
        assert_eq!(SettingsTab::from_slug("usage"), SettingsTab::UsageBudget);
        assert_eq!(SettingsTab::from_slug("unknown-tab"), SettingsTab::General);
        assert_eq!(SettingsTab::from_slug(""), SettingsTab::General);
    }

    #[test]
    fn window_router_prevents_duplicates_and_schedules_deferred_cascade_close() {
        let main_id = WindowId::from(1u64);
        let settings_id = WindowId::from(2u64);
        let mut router = WindowRouterState {
            main_window: Some(main_id),
            settings_window: None,
        };
        assert_eq!(
            router.request_open_settings(),
            OpenSettingsDecision::CreateNew
        );
        router.settings_window = Some(settings_id);
        assert_eq!(
            router.request_open_settings(),
            OpenSettingsDecision::FocusExisting(settings_id)
        );
        // Closing settings clears only settings; no cascade close needed.
        assert_eq!(router.on_window_closed(settings_id), None);
        assert_eq!(router.settings_window, None);
        assert_eq!(router.main_window, Some(main_id));

        // Re-open settings, then close main -> returns settings_id for deferred close.
        router.settings_window = Some(settings_id);
        assert_eq!(router.on_window_closed(main_id), Some(settings_id));
        assert_eq!(router.main_window, None);
    }

    #[test]
    fn settings_state_json_round_trips_without_touching_hub_state_json() {
        let dir = temp_dir("state");
        let hub_state = dir.join("state.json");
        fs::write(&hub_state, r#"{"workspaces":["/tmp/a"]}"#).unwrap();

        let settings_state_path = dir.join("settings-state.json");
        let saved = SettingsWindowState {
            width: 1080.,
            height: 740.,
            last_tab: SettingsTab::Permissions,
        };
        saved.save_to(&settings_state_path).unwrap();
        let loaded = SettingsWindowState::load_from(&settings_state_path);
        assert_eq!(loaded, saved);
        assert_eq!(
            fs::read_to_string(&hub_state).unwrap(),
            r#"{"workspaces":["/tmp/a"]}"#
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_open_request_preserves_latest_concurrent_deep_link() {
        let mut pending = PendingOpenSettings::default();
        assert_eq!(pending.take_request(), None);
        pending.record(Some(SettingsTab::Git), Some("git-worktree".into()));
        pending.record(Some(SettingsTab::Permissions), Some("permissions-rules".into()));
        assert_eq!(
            pending.take_request(),
            Some((
                Some(SettingsTab::Permissions),
                Some(SharedString::from("permissions-rules"))
            ))
        );
        assert_eq!(pending.take_request(), None);
    }
}
