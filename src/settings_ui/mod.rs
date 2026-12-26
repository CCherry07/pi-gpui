//! Standalone Settings Center window: three-platform frame, 4-group × 15-tab
//! navigation sidebar, bilingual cross-tab search, local Setup switcher, and
//! embedded `FilePreviewModal`.

pub mod components;
pub mod nav;
pub mod tabs;
pub mod theme_popover;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, Focusable, FontWeight, KeyBinding,
    MouseButton, Render, ScrollHandle, SharedString, Subscription, Task, Window, WindowControlArea,
    actions, div, prelude::*, px,
};

use crate::app_bridge::{AppBridge, RuntimeRegistry, SettingsTab};
use crate::pi::Launch;
use crate::settings::Settings;
use crate::setups::SetupKey;
use crate::text_input::TextInput;
use crate::ui::prelude::*;
use components::{
    FILE_PREVIEW_MODAL_CONTEXT, FilePreviewModal, SettingsLayoutTier, render_file_preview_modal,
    settings_remote_fallback_banner,
};
use nav::{SettingsGroup, all_tabs, max_content_width, search_settings, tab_meta};

const SETTINGS_WINDOW_CONTEXT: &str = "SettingsWindow";
const SIDEBAR_WIDTH: f32 = 228.;
const TITLE_BAR_HEIGHT: f32 = 38.;
const TRAFFIC_LIGHT_PADDING: f32 = 84.;

actions!(
    settings_window_actions,
    [CloseSettingsWindow, FocusSettingsSearch, ClosePreviewModal]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        crate::keys::key_binding(
            "cmd-w",
            CloseSettingsWindow,
            Some(SETTINGS_WINDOW_CONTEXT),
            cx,
        ),
        crate::keys::key_binding(
            "cmd-f",
            FocusSettingsSearch,
            Some(SETTINGS_WINDOW_CONTEXT),
            cx,
        ),
        KeyBinding::new("escape", ClosePreviewModal, Some(FILE_PREVIEW_MODAL_CONTEXT)),
        KeyBinding::new("escape", ClosePreviewModal, Some(SETTINGS_WINDOW_CONTEXT)),
    ]);
}

pub struct RemoteSetupInputs {
    pub name: Entity<TextInput>,
    pub host: Entity<TextInput>,
    pub agent_dir: Entity<TextInput>,
    pub executable: Entity<TextInput>,
}

pub struct GitIdentityEditor {
    pub repo_path: PathBuf,
    pub label: String,
    pub current: crate::pi_config::git_env::GitRepoIdentity,
    pub name_input: Entity<TextInput>,
    pub email_input: Entity<TextInput>,
}

pub struct SettingsWindow {
    pub active_tab: SettingsTab,
    pub selected_setup: SetupKey,
    pub search_input: Entity<TextInput>,
    pub ui_font_input: Entity<TextInput>,
    pub code_font_input: Entity<TextInput>,
    pub custom_editor_input: Entity<TextInput>,
    pub shortcuts_filter_input: Entity<TextInput>,
    pub shortcuts_editing_id: Option<&'static str>,
    pub shortcuts_edit_input: Entity<TextInput>,
    pub git_executable_input: Entity<TextInput>,
    pub permission_rule_input: Entity<TextInput>,
    pub permission_rule_bucket: crate::pi_config::permissions::PermissionRuleBucket,
    pub new_setup_name: Entity<TextInput>,
    pub new_setup_exec: Entity<TextInput>,
    pub new_setup_agent_dir: Entity<TextInput>,
    pub local_setup_fields: HashMap<String, (Entity<TextInput>, Entity<TextInput>)>,
    pub new_remote_host: Entity<TextInput>,
    pub remote_setup_fields: HashMap<usize, RemoteSetupInputs>,
    pub providers_controller: Entity<tabs::providers::ProviderAuthController>,
    pub custom_providers_slot: ConfigLoadSlot<Vec<crate::pi_config::providers::CustomProviderSummary>>,
    pub custom_provider_confirm_delete: Option<String>,
    pub custom_provider_editor: Option<tabs::providers::CustomProviderEditorState>,
    pub plugin_track: tabs::plugins::PluginTrack,
    pub plugin_fields: HashMap<String, Entity<TextInput>>,
    pub native_plugins_scope: crate::pi_config::plugins::PiPluginScope,
    pub native_plugins_slot: ConfigLoadSlot<Vec<crate::pi_config::plugins::NativePluginEntry>>,
    pub native_plugins_busy: bool,
    pub native_plugin_install_input: Entity<TextInput>,
    pub js_packages_scope: crate::pi_config::plugins::PiPluginScope,
    pub js_packages_slot: ConfigLoadSlot<Vec<crate::pi_config::plugins::JsPackageEntry>>,
    pub js_packages_busy: bool,
    pub js_package_install_input: Entity<TextInput>,
    pub npm_gallery_search_input: Entity<TextInput>,
    pub npm_gallery_loading: bool,
    pub npm_gallery_results: Option<Result<Vec<crate::pi_config::plugins::NpmGalleryItem>, String>>,
    pub npm_gallery_gen: u64,
    pub show_update_log: bool,
    pub show_rpc_log: bool,
    pub installed_editors: Vec<crate::platform::ExternalEditorDescriptor>,
    pub agent_defaults_slot: ConfigLoadSlot<crate::pi_config::defaults::AgentDefaults>,
    pub features_slot: ConfigLoadSlot<crate::pi_config::features::FeaturesSnapshot>,
    pub feature_scope: crate::pi_config::features::FeatureScope,
    pub mcp_slot: ConfigLoadSlot<crate::pi_config::mcp::McpSnapshot>,
    pub mcp_mutations: MutationTracker,
    pub mcp_live_probing: bool,
    pub mcp_scope_filter: tabs::mcp::McpScopeFilter,
    pub mcp_expanded_tools: HashSet<String>,
    pub mcp_confirm_delete: Option<(crate::pi_config::mcp::McpScope, String)>,
    pub mcp_editor: Option<tabs::mcp::McpEditorState>,
    pub mcp_oauth_in_flight: Option<(String, crate::pi::CancelHandle)>,
    pub skills_slot: ConfigLoadSlot<crate::pi_config::skills::SkillsSnapshot>,
    pub skills_mutations: MutationTracker,
    pub skills_scope_filter: tabs::skills::SkillScopeFilter,
    pub skills_search_input: Entity<TextInput>,
    pub skills_show_all: bool,
    pub skill_confirm_trash: Option<PathBuf>,
    pub new_skill_editor: Option<tabs::skills::NewSkillEditorState>,
    pub permissions_slot: ConfigLoadSlot<crate::pi_config::permissions::StoredPermissionsConfig>,
    pub session_modes_slot: ConfigLoadSlot<crate::pi_config::modes::AgentModes>,
    pub budget_slot: ConfigLoadSlot<crate::pi_config::budget::BudgetDashboardSnapshot>,
    pub budget_draft_config: Option<crate::pi_config::budget::BudgetConfig>,
    pub budget_range: crate::pi_config::budget::BudgetTimeRange,
    pub budget_dimension: crate::pi_config::budget::BreakdownDimension,
    pub budget_metric: tabs::usage_budget::BudgetMetricMode,
    pub budget_breakdown_show_all: bool,
    pub budget_rule_editor: Option<tabs::usage_budget::BudgetRuleEditorState>,
    pub budget_sync_modal: Option<tabs::usage_budget::BudgetSyncModalState>,
    pub projects_slot: ConfigLoadSlot<crate::pi_config::project_insights::ProjectInsightsSnapshot>,
    pub projects_selected_root: Option<PathBuf>,
    pub projects_focused_subrepo: Option<PathBuf>,
    pub projects_session_sort: tabs::projects::ProjectSessionSort,
    pub projects_sessions_show_all: bool,
    pub projects_skill_filter: tabs::projects::ProjectSkillFilter,
    pub projects_skills_show_all: bool,
    pub projects_skill_search_input: Entity<TextInput>,
    pub color_studio_dark_track: bool,
    pub color_studio_show_semantic: bool,
    pub color_studio_hex_inputs: HashMap<&'static str, Entity<TextInput>>,
    pub color_studio_save_name_input: Entity<TextInput>,
    pub color_studio_save_open: bool,
    pub custom_themes_cache: Vec<(String, crate::ui::theme::ExportedPieTheme)>,
    pub color_studio_pending: PendingColorEdits,
    pub color_studio_debounce_gen: u64,
    pub color_studio_list_gen: u64,
    pub git_env_cache: Option<crate::pi_config::git_env::GitEnvInfo>,
    pub gh_env_cache: Option<crate::pi_config::git_env::GhEnvInfo>,
    pub git_probing: bool,
    pub discovered_repos_ws: Option<PathBuf>,
    pub discovered_repos: Vec<(
        crate::pi_config::git_env::DiscoveredRepo,
        Option<crate::pi_config::git_env::GitRepoIdentity>,
    )>,
    pub editing_git_identity: Option<GitIdentityEditor>,
    pub needs_reload_banner: bool,
    pub highlight_section: Option<SharedString>,
    pub preview_modal: Option<FilePreviewModal>,
    pub notice: Option<(String, Color)>,
    pub runtime: Entity<RuntimeRegistry>,
    sidebar_scroll: ScrollHandle,
    content_scroll: ScrollHandle,
    focus_handle: FocusHandle,
    _highlight_task: Task<()>,
    _editors_task: Task<()>,
    _defaults_task: Task<()>,
    _features_task: Task<()>,
    _mcp_task: Task<()>,
    _mcp_live_task: Task<()>,
    _mcp_oauth_task: Task<()>,
    _skills_task: Task<()>,
    _native_plugins_task: Task<()>,
    _js_packages_task: Task<()>,
    _npm_gallery_task: Task<()>,
    _custom_providers_task: Task<()>,
    _load_models_task: Task<()>,
    _trust_task: Task<()>,
    _permissions_task: Task<()>,
    _modes_task: Task<()>,
    _budget_task: Task<()>,
    _budget_sync_task: Task<()>,
    _projects_task: Task<()>,
    _color_studio_debounce_task: Task<()>,
    _color_studio_list_task: Task<()>,
    _color_studio_dialog_task: Task<()>,
    _git_probe_task: Task<()>,
    _git_repos_task: Task<()>,
    _git_identity_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    pub fn new(
        initial_tab: SettingsTab,
        focus_key: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let search_input = cx.new(|cx| TextInput::single_line(t!("settings-search-placeholder"), cx));
        let settings_snapshot = Settings::get(cx).clone();
        let ui_font_input = cx.new(|cx| {
            let mut input = TextInput::single_line(".SystemUIFont", cx);
            input.set_text(settings_snapshot.ui_font_family.clone(), cx);
            input
        });
        let code_font_input = cx.new(|cx| {
            let mut input = TextInput::single_line(crate::settings::DEFAULT_BUFFER_FONT, cx);
            input.set_text(settings_snapshot.buffer_font_family.clone(), cx);
            input
        });
        let custom_editor_input = cx.new(|cx| {
            let mut input = TextInput::single_line(t!("settings-editor-custom-placeholder"), cx);
            if !settings_snapshot.external_editor.eq_ignore_ascii_case("auto") {
                input.set_text(settings_snapshot.external_editor.clone(), cx);
            }
            input
        });
        let shortcuts_filter_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-shortcuts-filter-placeholder"), cx)
        });
        let shortcuts_edit_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-shortcuts-edit-placeholder"), cx)
        });
        let skills_search_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-skills-search-placeholder"), cx)
        });
        let projects_skill_search_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-skills-search-placeholder"), cx)
        });
        let color_studio_save_name_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-studio-save-name-ph"), cx)
        });
        let color_studio_dark_track = cx.theme().is_dark();
        let initial_choice = crate::settings::BuiltinTheme::from_setting(&settings_snapshot.theme);
        let initial_custom = settings_snapshot
            .active_custom_theme
            .as_deref()
            .and_then(crate::ui::theme::load_custom_theme);
        let initial_palette = crate::ui::theme::resolve_studio_palette(
            initial_choice.preset,
            initial_custom.as_ref(),
            &settings_snapshot.theme_overrides,
            color_studio_dark_track,
        );
        let mut color_studio_hex_inputs = HashMap::new();
        for spec in tabs::color_studio::STUDIO_TOKENS {
            let initial_hex = crate::ui::theme::format_hex_rgb(initial_palette.get(spec.key));
            let entity = cx.new(|cx| {
                let mut input = TextInput::single_line("#000000", cx);
                input.set_text(initial_hex, cx);
                input
            });
            color_studio_hex_inputs.insert(spec.key, entity);
        }
        let native_plugin_install_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-plugins-native-install-ph"), cx)
        });
        let js_package_install_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-plugins-js-install-ph"), cx)
        });
        let npm_gallery_search_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-plugins-gallery-ph"), cx)
        });
        let git_executable_input = cx.new(|cx| {
            let mut input = TextInput::single_line("git", cx);
            if !settings_snapshot.git_executable.trim().is_empty() {
                input.set_text(settings_snapshot.git_executable.clone(), cx);
            }
            input
        });
        let permission_rule_input = cx.new(|cx| {
            TextInput::single_line(t!("settings-perm-rule-placeholder"), cx)
        });
        let new_setup_name =
            cx.new(|cx| TextInput::single_line(t!("settings-setup-name-placeholder"), cx));
        let new_setup_exec =
            cx.new(|cx| TextInput::single_line(t!("settings-setup-exec-placeholder"), cx));
        let new_setup_agent_dir =
            cx.new(|cx| TextInput::single_line(t!("settings-setup-dir-placeholder"), cx));
        let new_remote_host = cx.new(|cx| TextInput::single_line("me@example.com", cx));
        let runtime = AppBridge::runtime(cx);

        // Pick the active local project's setup if available, otherwise Default (`None`).
        let selected_setup = {
            let active_ws = runtime.read(cx).active_workspace.clone();
            let settings = Settings::get(cx);
            active_ws
                .as_deref()
                .filter(|path| !crate::remote_path::is_remote(path))
                .and_then(|path| settings.setup_key(path))
        };
        let initial_provider_setup = {
            let reg = runtime.read(cx);
            if let Some(pending) = reg.pending_login_setup.clone() {
                pending
            } else {
                let active_ws = reg.active_workspace.clone();
                active_ws
                    .as_deref()
                    .and_then(|path| Settings::get(cx).setup_key(path))
            }
        };
        let providers_controller = cx.new({
            let runtime = runtime.clone();
            move |cx| {
                tabs::providers::ProviderAuthController::new(initial_provider_setup, runtime, cx)
            }
        });

        let mut subscriptions = vec![
            // X11-safe: always pass `window.appearance()` inside observe_window_appearance.
            cx.observe_window_appearance(window, |_, window, cx| {
                crate::settings::apply_theme_for(window.appearance(), cx);
            }),
            cx.observe_global::<Settings>(|this, cx| {
                this.sync_plugin_fields_from_settings(cx);
                this.sync_color_studio_inputs_from_settings(false, cx);
                cx.notify();
            }),
            cx.observe_global::<crate::settings::SettingsFile>(|_, cx| cx.notify()),
            cx.observe_global::<crate::ui::Theme>(|_, cx| cx.notify()),
            cx.observe(&runtime, |this, _, cx| {
                match this.active_tab {
                    SettingsTab::Git => this.scan_workspace_repos(false, cx),
                    SettingsTab::Features => this.load_features_async(false, cx),
                    SettingsTab::Mcp => this.load_mcp_async(false, cx),
                    SettingsTab::Skills => this.load_skills_async(false, cx),
                    SettingsTab::UsageBudget => this.load_budget_async(false, cx),
                    SettingsTab::Projects => this.load_projects_insights_async(false, cx),
                    SettingsTab::Plugins => match this.plugin_track {
                        tabs::plugins::PluginTrack::PiNativePlugins => {
                            this.load_native_plugins_async(false, cx);
                        }
                        tabs::plugins::PluginTrack::PiJsPackages => {
                            this.load_js_packages_async(false, cx);
                        }
                        tabs::plugins::PluginTrack::AppPlugins => {}
                    },
                    _ => {}
                }
                cx.notify();
            }),
            cx.observe(&providers_controller, |this, _, cx| {
                if this.active_tab == SettingsTab::Providers {
                    this.load_custom_providers_async(false, cx);
                }
                cx.notify();
            }),
            cx.observe(&search_input, |_, _, cx| cx.notify()),
            cx.observe(&shortcuts_filter_input, |_, _, cx| cx.notify()),
            cx.observe(&shortcuts_edit_input, |_, _, cx| cx.notify()),
            cx.observe(&skills_search_input, |_, _, cx| cx.notify()),
            cx.observe(&projects_skill_search_input, |_, _, cx| cx.notify()),
            cx.observe(&color_studio_save_name_input, |_, _, cx| cx.notify()),
            cx.observe(&npm_gallery_search_input, |this, _, cx| {
                if this.active_tab == SettingsTab::Plugins
                    && this.plugin_track == tabs::plugins::PluginTrack::PiJsPackages
                {
                    this.schedule_npm_gallery_search(cx);
                }
            }),
        ];
        for (&key, input) in &color_studio_hex_inputs {
            subscriptions.push(cx.observe(input, move |this, entity, cx| {
                let raw = entity.read(cx).text().to_string();
                this.on_color_studio_hex_edited(key, raw, cx);
            }));
        }
        // Persist bounds, cancel any in-flight MCP OAuth child, and refocus main window on close.
        let weak_self = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let tab = weak_self
                .upgrade()
                .map(|entity| {
                    entity.update(cx, |this, cx| {
                        this.flush_color_studio_pending(cx);
                        this.cancel_mcp_oauth(cx);
                        this.active_tab
                    })
                })
                .unwrap_or_default();
            let size = window.window_bounds().get_bounds().size;
            AppBridge::save_window_state(f32::from(size.width), f32::from(size.height), tab, cx);
            AppBridge::dispatch(crate::app_bridge::HubCommand::FocusMainWindow, cx);
            true
        });
        if let Some(plugins) = runtime.read(cx).plugins.as_ref().and_then(|w| w.upgrade()) {
            subscriptions.push(cx.observe(&plugins, |_, _, cx| cx.notify()));
        }

        let custom_pref = settings_snapshot.external_editor.clone();
        let probe_editors = cx.background_spawn(async move {
            crate::platform::installed_external_editors(&custom_pref)
        });
        let editors_task = cx.spawn(async move |this, cx| {
            let found = probe_editors.await;
            let _ = this.update(cx, |this, cx| {
                this.installed_editors = found;
                cx.notify();
            });
        });

        let mut this = Self {
            active_tab: initial_tab,
            selected_setup,
            search_input,
            ui_font_input,
            code_font_input,
            custom_editor_input,
            shortcuts_filter_input,
            shortcuts_editing_id: None,
            shortcuts_edit_input,
            git_executable_input,
            permission_rule_input,
            permission_rule_bucket: crate::pi_config::permissions::PermissionRuleBucket::Deny,
            new_setup_name,
            new_setup_exec,
            new_setup_agent_dir,
            local_setup_fields: HashMap::new(),
            new_remote_host,
            remote_setup_fields: HashMap::new(),
            providers_controller,
            custom_providers_slot: ConfigLoadSlot::default(),
            custom_provider_confirm_delete: None,
            custom_provider_editor: None,
            plugin_track: tabs::plugins::PluginTrack::AppPlugins,
            plugin_fields: HashMap::new(),
            native_plugins_scope: crate::pi_config::plugins::PiPluginScope::Global,
            native_plugins_slot: ConfigLoadSlot::default(),
            native_plugins_busy: false,
            native_plugin_install_input,
            js_packages_scope: crate::pi_config::plugins::PiPluginScope::Global,
            js_packages_slot: ConfigLoadSlot::default(),
            js_packages_busy: false,
            js_package_install_input,
            npm_gallery_search_input,
            npm_gallery_loading: false,
            npm_gallery_results: None,
            npm_gallery_gen: 0,
            show_update_log: false,
            show_rpc_log: false,
            installed_editors: Vec::new(),
            agent_defaults_slot: ConfigLoadSlot::default(),
            features_slot: ConfigLoadSlot::default(),
            feature_scope: crate::pi_config::features::FeatureScope::Global,
            mcp_slot: ConfigLoadSlot::default(),
            mcp_mutations: MutationTracker::default(),
            mcp_live_probing: false,
            mcp_scope_filter: tabs::mcp::McpScopeFilter::All,
            mcp_expanded_tools: HashSet::new(),
            mcp_confirm_delete: None,
            mcp_editor: None,
            mcp_oauth_in_flight: None,
            skills_slot: ConfigLoadSlot::default(),
            skills_mutations: MutationTracker::default(),
            skills_scope_filter: tabs::skills::SkillScopeFilter::All,
            skills_search_input,
            skills_show_all: false,
            skill_confirm_trash: None,
            new_skill_editor: None,
            permissions_slot: ConfigLoadSlot::default(),
            session_modes_slot: ConfigLoadSlot::default(),
            budget_slot: ConfigLoadSlot::default(),
            budget_draft_config: None,
            budget_range: crate::pi_config::budget::BudgetTimeRange::CurrentCycle,
            budget_dimension: crate::pi_config::budget::BreakdownDimension::Provider,
            budget_metric: tabs::usage_budget::BudgetMetricMode::Cost,
            budget_breakdown_show_all: false,
            budget_rule_editor: None,
            budget_sync_modal: None,
            projects_slot: ConfigLoadSlot::default(),
            projects_selected_root: None,
            projects_focused_subrepo: None,
            projects_session_sort: tabs::projects::ProjectSessionSort::Recent,
            projects_sessions_show_all: false,
            projects_skill_filter: tabs::projects::ProjectSkillFilter::All,
            projects_skills_show_all: false,
            projects_skill_search_input,
            color_studio_dark_track,
            color_studio_show_semantic: false,
            color_studio_hex_inputs,
            color_studio_save_name_input,
            color_studio_save_open: false,
            custom_themes_cache: Vec::new(),
            color_studio_pending: PendingColorEdits::default(),
            color_studio_debounce_gen: 0,
            color_studio_list_gen: 0,
            git_env_cache: None,
            gh_env_cache: None,
            git_probing: false,
            discovered_repos_ws: None,
            discovered_repos: Vec::new(),
            editing_git_identity: None,
            needs_reload_banner: false,
            highlight_section: None,
            preview_modal: None,
            notice: None,
            runtime,
            sidebar_scroll: ScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
            focus_handle,
            _highlight_task: Task::ready(()),
            _editors_task: editors_task,
            _defaults_task: Task::ready(()),
            _features_task: Task::ready(()),
            _mcp_task: Task::ready(()),
            _mcp_live_task: Task::ready(()),
            _mcp_oauth_task: Task::ready(()),
            _skills_task: Task::ready(()),
            _native_plugins_task: Task::ready(()),
            _js_packages_task: Task::ready(()),
            _npm_gallery_task: Task::ready(()),
            _custom_providers_task: Task::ready(()),
            _load_models_task: Task::ready(()),
            _trust_task: Task::ready(()),
            _permissions_task: Task::ready(()),
            _modes_task: Task::ready(()),
            _budget_task: Task::ready(()),
            _budget_sync_task: Task::ready(()),
            _projects_task: Task::ready(()),
            _color_studio_debounce_task: Task::ready(()),
            _color_studio_list_task: Task::ready(()),
            _color_studio_dialog_task: Task::ready(()),
            _git_probe_task: Task::ready(()),
            _git_repos_task: Task::ready(()),
            _git_identity_task: Task::ready(()),
            _subscriptions: subscriptions,
        };
        if let Some(key) = focus_key {
            this.pulse_highlight(key, cx);
        }
        this.refresh_tab_data(cx);
        this
    }

    pub fn refresh_tab_data(&mut self, cx: &mut Context<Self>) {
        self.refresh_tab_data_inner(false, cx);
    }

    pub fn refresh_tab_data_forced(&mut self, cx: &mut Context<Self>) {
        self.refresh_tab_data_inner(true, cx);
    }

    fn refresh_tab_data_inner(&mut self, force: bool, cx: &mut Context<Self>) {
        match self.active_tab {
            SettingsTab::Appearance => self.load_custom_themes_async(cx),
            SettingsTab::Composer => self.load_agent_defaults_async(force, cx),
            SettingsTab::Features => self.load_features_async(force, cx),
            SettingsTab::Mcp => self.load_mcp_async(force, cx),
            SettingsTab::Skills => self.load_skills_async(force, cx),
            SettingsTab::Plugins => match self.plugin_track {
                tabs::plugins::PluginTrack::PiNativePlugins => {
                    self.load_native_plugins_async(force, cx);
                }
                tabs::plugins::PluginTrack::PiJsPackages => {
                    self.load_js_packages_async(force, cx);
                    if self.npm_gallery_results.is_none() && !self.npm_gallery_loading {
                        self.run_npm_gallery_search_now(cx);
                    }
                }
                tabs::plugins::PluginTrack::AppPlugins => {}
            },
            SettingsTab::Providers => self.load_custom_providers_async(force, cx),
            SettingsTab::Permissions => self.load_permissions_async(force, cx),
            SettingsTab::Sessions => self.load_session_modes_async(force, cx),
            SettingsTab::UsageBudget => self.load_budget_async(force, cx),
            SettingsTab::Projects => self.load_projects_insights_async(force, cx),
            SettingsTab::Git => {
                if force || (self.git_env_cache.is_none() && !self.git_probing) {
                    self.probe_git_and_gh(cx);
                }
                self.scan_workspace_repos(force, cx);
            }
            _ => {}
        }
    }

    pub fn selected_installation(&self, cx: &App) -> Option<crate::pi::Installation> {
        let reg = self.runtime.read(cx);
        match &reg.setup_snapshot(&self.selected_setup)?.installation {
            crate::app_bridge::SetupInstallSnapshot::Ready(inst) => Some(inst.clone()),
            _ => None,
        }
    }

    pub fn selected_flavor(&self, cx: &App) -> Option<crate::pi::PiFlavor> {
        self.selected_installation(cx).map(|inst| inst.flavor)
    }

    pub fn active_local_project(&self, cx: &App) -> Option<PathBuf> {
        self.runtime
            .read(cx)
            .active_workspace
            .clone()
            .filter(|path| !crate::remote_path::is_remote(path))
    }

    pub fn trust_active_project(&mut self, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let Some(project) = self.active_local_project(cx) else {
            return;
        };
        let bg = cx.background_spawn(async move {
            crate::trust::set_decision(&project, &agent_dir, Some(true))
                .map_err(|error| error.to_string())
        });
        self._trust_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.notice = Some((t!("settings-project-trusted-notice"), Color::Success));
                        this.refresh_tab_data_forced(cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn active_workspace_preset_name(&self, cx: &App) -> Option<String> {
        let active_project = self.active_local_project(cx);
        let settings = Settings::get(cx);
        let chat = self
            .runtime
            .read(cx)
            .active_chat
            .as_ref()
            .and_then(|weak| weak.upgrade())?;
        let view = chat.read(cx);
        tabs::features::resolve_active_workspace_preset(
            view.workspace_path(),
            active_project.as_deref(),
            &self.selected_setup,
            settings,
            view.workspace_preset_name(),
        )
    }

    pub fn load_features_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let project = self.active_local_project(cx);
        let workspace_preset = self.active_workspace_preset_name(cx);
        let cache_key = dir.as_deref().map(|d| {
            tabs::features::features_cache_key(d, project.as_deref(), workspace_preset.as_deref())
        });
        if !force && self.features_slot.dir == cache_key && self.features_slot.value.is_some() {
            return;
        }
        let token = self.features_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            match dir {
                Some(agent_dir) => crate::pi_config::features::load_effective(
                    &agent_dir,
                    project.as_deref(),
                    workspace_preset.as_deref(),
                ),
                None => Err("no local agent directory available".to_string()),
            }
        });
        self._features_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.features_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn set_feature_flag(
        &mut self,
        scope: crate::pi_config::features::FeatureScope,
        key: &'static str,
        value: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let workspace_preset = self.active_workspace_preset_name(cx);
        let cache_key = Some(tabs::features::features_cache_key(
            &agent_dir,
            project.as_deref(),
            workspace_preset.as_deref(),
        ));
        let token = self.features_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            crate::pi_config::features::set_feature(
                &agent_dir,
                project.as_deref(),
                &scope,
                key,
                value,
            )?;
            crate::pi_config::features::load_effective(
                &agent_dir,
                project.as_deref(),
                workspace_preset.as_deref(),
            )
        });
        self._features_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &res {
                    Ok(_) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err.clone(), Color::Warning)),
                }
                if this.features_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn reset_feature_scope(
        &mut self,
        scope: crate::pi_config::features::FeatureScope,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let workspace_preset = self.active_workspace_preset_name(cx);
        let cache_key = Some(tabs::features::features_cache_key(
            &agent_dir,
            project.as_deref(),
            workspace_preset.as_deref(),
        ));
        let token = self.features_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            crate::pi_config::features::reset_scope(&agent_dir, project.as_deref(), &scope)?;
            crate::pi_config::features::load_effective(
                &agent_dir,
                project.as_deref(),
                workspace_preset.as_deref(),
            )
        });
        self._features_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &res {
                    Ok(_) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err.clone(), Color::Warning)),
                }
                if this.features_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn load_mcp_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let project = self.active_local_project(cx);
        let cache_key = dir.clone().map(|d| match &project {
            Some(p) => d.join(format!("__mcp__{}", p.display())),
            None => d,
        });
        if !force && self.mcp_slot.dir == cache_key && self.mcp_slot.value.is_some() {
            return;
        }
        self.mcp_live_probing = false;
        let token = self.mcp_slot.begin(cache_key.clone());
        let installation = self.selected_installation(cx);
        let bg_disk = cx.background_spawn({
            let dir = dir.clone();
            let project = project.clone();
            async move {
                match dir {
                    Some(agent_dir) => Ok(crate::pi_config::mcp::load_disk(
                        &agent_dir,
                        project.as_deref(),
                    )),
                    None => Err("no local agent directory available".to_string()),
                }
            }
        });
        self._mcp_task = cx.spawn(async move |this, cx| {
            let disk_res = bg_disk.await;
            let _ = this.update(cx, |this, cx| {
                let loaded_ok = disk_res.is_ok();
                if this.mcp_slot.finish(token, cache_key.clone(), disk_res) {
                    if loaded_ok
                        && let Some(inst) = installation.clone()
                        && !tabs::features::is_pi_rs_only_blocked(Some(inst.flavor))
                    {
                        this.probe_mcp_live_async(token, cache_key, inst, project, cx);
                    }
                    cx.notify();
                }
            });
        });
    }

    fn probe_mcp_live_async(
        &mut self,
        expected_gen: u64,
        expected_key: Option<PathBuf>,
        installation: crate::pi::Installation,
        project: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.mcp_live_probing = true;
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::probe_live(
                &installation,
                project.as_deref(),
                Duration::from_secs(15),
            )
        });
        self._mcp_live_task = cx.spawn(async move |this, cx| {
            let probe_res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.mcp_slot.generation != expected_gen || this.mcp_slot.dir != expected_key {
                    return;
                }
                this.mcp_live_probing = false;
                if let Some(Ok(snap)) = &mut this.mcp_slot.value {
                    match probe_res {
                        Ok(json_stdout) => {
                            if let Err(err) =
                                crate::pi_config::mcp::merge_live_inspection(snap, &json_stdout)
                            {
                                snap.errors.push(err);
                            }
                        }
                        Err(err) => {
                            snap.errors.push(err);
                        }
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn open_mcp_editor(
        &mut self,
        entry: Option<&crate::pi_config::mcp::McpServerEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = match entry {
            Some(existing) => tabs::mcp::McpEditorState::from_entry(existing, cx),
            None => {
                let scope = if self.mcp_scope_filter == tabs::mcp::McpScopeFilter::Project
                    && self.active_local_project(cx).is_some()
                {
                    crate::pi_config::mcp::McpScope::Project
                } else {
                    crate::pi_config::mcp::McpScope::Global
                };
                tabs::mcp::McpEditorState::new_blank(scope, cx)
            }
        };
        let focus = editor.name_input.read(cx).focus_handle(cx);
        self.mcp_editor = Some(editor);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn save_mcp_editor(&mut self, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let (scope, draft) = {
            let Some(editor) = &mut self.mcp_editor else {
                return;
            };
            match editor.build_draft(cx) {
                Ok(draft) => (editor.scope, draft),
                Err(err) => {
                    editor.error = Some(err);
                    cx.notify();
                    return;
                }
            }
        };
        self.mcp_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::upsert_server(&agent_dir, project.as_deref(), scope, &draft)
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.mcp_mutations.finish();
                match res {
                    Ok(()) => {
                        this.mcp_editor = None;
                        this.needs_reload_banner = true;
                        if settled {
                            this.load_mcp_async(true, cx);
                        }
                        cx.notify();
                    }
                    Err(err) => {
                        if let Some(editor) = &mut this.mcp_editor {
                            editor.error = Some(err);
                        } else {
                            this.notice = Some((err, Color::Warning));
                        }
                        if settled {
                            this.load_mcp_async(true, cx);
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn set_mcp_enabled(
        &mut self,
        scope: crate::pi_config::mcp::McpScope,
        name: String,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        self.mcp_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::set_server_enabled(
                &agent_dir,
                project.as_deref(),
                scope,
                &name,
                enabled,
            )
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.mcp_mutations.finish();
                match res {
                    Ok(()) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_mcp_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_mcp_exposure(
        &mut self,
        scope: crate::pi_config::mcp::McpScope,
        name: String,
        exposure: crate::pi_config::mcp::McpExposure,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        self.mcp_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::set_server_exposure(
                &agent_dir,
                project.as_deref(),
                scope,
                &name,
                exposure,
            )
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.mcp_mutations.finish();
                match res {
                    Ok(()) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_mcp_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_mcp_server(
        &mut self,
        scope: crate::pi_config::mcp::McpScope,
        name: String,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        self.mcp_confirm_delete = None;
        self.mcp_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::remove_server(&agent_dir, project.as_deref(), scope, &name)
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.mcp_mutations.finish();
                match res {
                    Ok(()) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_mcp_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_mcp_oauth(&mut self, cx: &mut Context<Self>) {
        if let Some((_, handle)) = self.mcp_oauth_in_flight.take() {
            handle.cancel();
            cx.notify();
        }
    }

    pub fn start_mcp_oauth_login(
        &mut self,
        scope: crate::pi_config::mcp::McpScope,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.cancel_mcp_oauth(cx);
        let Some(installation) = self.selected_installation(cx) else {
            self.notice = Some((t!("settings-mcp-no-pi"), Color::Warning));
            cx.notify();
            return;
        };
        let project = self.active_local_project(cx);
        match crate::pi_config::mcp::start_oauth_login(
            &installation,
            project.as_deref(),
            scope,
            &name,
        ) {
            Ok(child) => {
                let handle = child.cancel_handle();
                self.mcp_oauth_in_flight = Some((name.clone(), handle));
                let bg = cx.background_spawn(async move {
                    child.wait_with_timeout(Duration::from_secs(125))
                });
                self._mcp_oauth_task = cx.spawn(async move |this, cx| {
                    let res = bg.await;
                    let _ = this.update(cx, |this, cx| {
                        this.mcp_oauth_in_flight = None;
                        match res {
                            Ok(out) if out.success => {
                                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                                this.notice = Some((
                                    if msg.is_empty() {
                                        t!("settings-mcp-oauth-done", name = name)
                                    } else {
                                        msg
                                    },
                                    Color::Success,
                                ));
                                this.load_mcp_async(true, cx);
                            }
                            Ok(out) => {
                                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                                this.notice = Some((
                                    if err.is_empty() { out.status } else { err },
                                    Color::Warning,
                                ));
                            }
                            Err(err) => {
                                this.notice = Some((err, Color::Warning));
                            }
                        }
                        cx.notify();
                    });
                });
                cx.notify();
            }
            Err(err) => {
                self.notice = Some((err, Color::Warning));
                cx.notify();
            }
        }
    }

    pub fn run_mcp_oauth_logout(
        &mut self,
        scope: crate::pi_config::mcp::McpScope,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.cancel_mcp_oauth(cx);
        let Some(installation) = self.selected_installation(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let bg = cx.background_spawn(async move {
            crate::pi_config::mcp::run_oauth_logout(&installation, project.as_deref(), scope, &name)
        });
        self._mcp_oauth_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(msg) => {
                        this.notice = Some((
                            if msg.is_empty() {
                                t!("settings-mcp-signed-out")
                            } else {
                                msg
                            },
                            Color::Success,
                        ));
                        this.load_mcp_async(true, cx);
                    }
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                cx.notify();
            });
        });
    }

    pub fn load_skills_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let project = self.active_local_project(cx);
        let cache_key = dir.clone().map(|d| match &project {
            Some(p) => d.join(format!("__skills__{}", p.display())),
            None => d,
        });
        if !force && self.skills_slot.dir == cache_key && self.skills_slot.value.is_some() {
            return;
        }
        let token = self.skills_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            match dir {
                Some(agent_dir) => {
                    crate::pi_config::skills::load_skills(&agent_dir, project.as_deref())
                }
                None => Err("no local agent directory available".to_string()),
            }
        });
        self._skills_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.skills_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn set_enable_skill_commands(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        self.skills_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::skills::set_enable_skill_commands(&agent_dir, enabled)
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.skills_mutations.finish();
                match res {
                    Ok(_) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_skills_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_new_skill_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = if self.skills_scope_filter == tabs::skills::SkillScopeFilter::Project
            && self.active_local_project(cx).is_some()
        {
            crate::pi_config::skills::SkillScope::Project
        } else {
            crate::pi_config::skills::SkillScope::Global
        };
        let editor = tabs::skills::NewSkillEditorState::new(scope, cx);
        let focus = editor.name_input.read(cx).focus_handle(cx);
        self.new_skill_editor = Some(editor);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn submit_new_skill(&mut self, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let Some(draft) = self.new_skill_editor.as_ref().map(|ed| ed.build_draft(cx)) else {
            return;
        };
        self.skills_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::skills::create_skill(&agent_dir, project.as_deref(), &draft)
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.skills_mutations.finish();
                match res {
                    Ok(created_path) => {
                        this.new_skill_editor = None;
                        this.needs_reload_banner = true;
                        if settled {
                            this.load_skills_async(true, cx);
                        }
                        AppBridge::dispatch(
                            crate::app_bridge::HubCommand::OpenFileInInspector {
                                path: created_path,
                                line: None,
                            },
                            cx,
                        );
                        cx.notify();
                    }
                    Err(err) => {
                        if let Some(ed) = &mut this.new_skill_editor {
                            ed.error = Some(err);
                        } else {
                            this.notice = Some((err, Color::Warning));
                        }
                        if settled {
                            this.load_skills_async(true, cx);
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn prompt_import_skill(
        &mut self,
        scope: crate::pi_config::skills::SkillScope,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings-skills-import-prompt").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(source) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, _| this.skills_mutations.begin());
            let bg = cx.background_spawn(async move {
                crate::pi_config::skills::import_skill(
                    &agent_dir,
                    project.as_deref(),
                    scope,
                    &source,
                )
            });
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.skills_mutations.finish();
                match res {
                    Ok(_) => {
                        this.needs_reload_banner = true;
                        this.notice = Some((t!("settings-skills-imported"), Color::Success));
                    }
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_skills_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trash_skill_entry(
        &mut self,
        skill: crate::pi_config::skills::SkillEntry,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        self.skill_confirm_trash = None;
        self.skills_mutations.begin();
        let bg = cx.background_spawn(async move {
            crate::pi_config::skills::trash_skill(&agent_dir, project.as_deref(), &skill)
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                let settled = this.skills_mutations.finish();
                match res {
                    Ok(()) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                if settled {
                    this.load_skills_async(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_native_plugins_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let project = self.active_local_project(cx);
        let scope = self.native_plugins_scope;
        let cache_key = dir.clone().map(|d| {
            d.join(format!(
                "__native_{scope:?}__{}",
                project
                    .as_deref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ))
        });
        if !force
            && self.native_plugins_slot.dir == cache_key
            && self.native_plugins_slot.value.is_some()
        {
            return;
        }
        let token = self.native_plugins_slot.begin(cache_key.clone());
        let installation = self.selected_installation(cx);
        let bg = cx.background_spawn(async move {
            let Some(inst) = installation else {
                return Err("selected setup has no ready pi executable".to_string());
            };
            crate::pi_config::plugins::list_native_plugins(&inst, project.as_deref(), scope)
        });
        self._native_plugins_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.native_plugins_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn run_native_plugin_action(
        &mut self,
        action: crate::pi_config::plugins::NativePluginAction,
        cx: &mut Context<Self>,
    ) {
        let Some(installation) = self.selected_installation(cx) else {
            self.notice = Some((t!("settings-mcp-no-pi"), Color::Warning));
            cx.notify();
            return;
        };
        let is_install = matches!(
            action,
            crate::pi_config::plugins::NativePluginAction::Install { .. }
        );
        let project = self.active_local_project(cx);
        self.native_plugins_busy = true;
        let bg = cx.background_spawn(async move {
            crate::pi_config::plugins::run_native_plugin_cmd(
                &installation,
                project.as_deref(),
                action,
            )
        });
        self._native_plugins_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.native_plugins_busy = false;
                match res {
                    Ok(msg) => {
                        if is_install {
                            this.native_plugin_install_input
                                .update(cx, |i, cx| i.clear(cx));
                        }
                        this.needs_reload_banner = true;
                        if !msg.is_empty() {
                            this.notice = Some((msg, Color::Success));
                        }
                        this.load_native_plugins_async(true, cx);
                    }
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    pub fn load_js_packages_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let project = self.active_local_project(cx);
        let cache_key = dir.clone().map(|d| match &project {
            Some(p) => d.join(format!("__js_pkgs__{}", p.display())),
            None => d,
        });
        if !force
            && self.js_packages_slot.dir == cache_key
            && self.js_packages_slot.value.is_some()
        {
            return;
        }
        let token = self.js_packages_slot.begin(cache_key.clone());
        let updates = self
            .runtime
            .read(cx)
            .setup_snapshot(&self.selected_setup)
            .map(|snap| snap.updates.packages.clone())
            .unwrap_or_default();
        let bg = cx.background_spawn(async move {
            match dir {
                Some(agent_dir) => crate::pi_config::plugins::load_js_packages(
                    &agent_dir,
                    project.as_deref(),
                    &updates,
                ),
                None => Err("no local agent directory available".to_string()),
            }
        });
        self._js_packages_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.js_packages_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn run_js_package_action(
        &mut self,
        action: crate::pi_config::plugins::JsPackageAction,
        cx: &mut Context<Self>,
    ) {
        let Some(installation) = self.selected_installation(cx) else {
            self.notice = Some((t!("settings-mcp-no-pi"), Color::Warning));
            cx.notify();
            return;
        };
        let is_install = matches!(
            action,
            crate::pi_config::plugins::JsPackageAction::Install { .. }
        );
        let project = self.active_local_project(cx);
        self.js_packages_busy = true;
        let bg = cx.background_spawn(async move {
            crate::pi_config::plugins::run_js_package_cmd(
                &installation,
                project.as_deref(),
                action,
            )
        });
        self._js_packages_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.js_packages_busy = false;
                match res {
                    Ok(msg) => {
                        if is_install {
                            this.js_package_install_input
                                .update(cx, |i, cx| i.clear(cx));
                        }
                        this.needs_reload_banner = true;
                        if !msg.is_empty() {
                            this.notice = Some((msg, Color::Success));
                        }
                        this.load_js_packages_async(true, cx);
                    }
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    pub fn remove_js_package(
        &mut self,
        scope: crate::pi_config::plugins::PiPluginScope,
        source: String,
        cx: &mut Context<Self>,
    ) {
        if self.selected_installation(cx).is_some() {
            self.run_js_package_action(
                crate::pi_config::plugins::JsPackageAction::Remove { source, scope },
                cx,
            );
            return;
        }
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let project = self.active_local_project(cx);
        self.js_packages_busy = true;
        let bg = cx.background_spawn(async move {
            crate::pi_config::plugins::remove_js_package_from_settings(
                &agent_dir,
                project.as_deref(),
                scope,
                &source,
            )
        });
        self._js_packages_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.js_packages_busy = false;
                match res {
                    Ok(()) => {
                        this.needs_reload_banner = true;
                        this.load_js_packages_async(true, cx);
                    }
                    Err(err) => this.notice = Some((err, Color::Warning)),
                }
                cx.notify();
            });
        });
    }

    pub fn schedule_npm_gallery_search(&mut self, cx: &mut Context<Self>) {
        self.npm_gallery_gen = self.npm_gallery_gen.wrapping_add(1);
        let token = self.npm_gallery_gen;
        let query = self.npm_gallery_search_input.read(cx).text().to_string();
        self._npm_gallery_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let should_run = this
                .update(cx, |this, cx| {
                    if this.npm_gallery_gen != token {
                        return false;
                    }
                    this.npm_gallery_loading = true;
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !should_run {
                return;
            }
            let res = cx
                .background_spawn(async move {
                    crate::pi_config::plugins::search_npm_pi_packages(&query)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.npm_gallery_gen == token {
                    this.npm_gallery_loading = false;
                    this.npm_gallery_results = Some(res);
                    cx.notify();
                }
            });
        });
    }

    pub fn run_npm_gallery_search_now(&mut self, cx: &mut Context<Self>) {
        self.npm_gallery_gen = self.npm_gallery_gen.wrapping_add(1);
        let token = self.npm_gallery_gen;
        let query = self.npm_gallery_search_input.read(cx).text().to_string();
        self.npm_gallery_loading = true;
        let bg = cx.background_spawn(async move {
            crate::pi_config::plugins::search_npm_pi_packages(&query)
        });
        self._npm_gallery_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.npm_gallery_gen == token {
                    this.npm_gallery_loading = false;
                    this.npm_gallery_results = Some(res);
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    pub fn load_custom_providers_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let provider_setup = self.providers_controller.read(cx).setup().clone();
        let target = tabs::providers::resolve_custom_providers_target(
            &provider_setup,
            Settings::get(cx),
        );
        let dir = match target {
            tabs::providers::CustomProvidersTarget::Local { agent_dir, .. } => Some(agent_dir),
            _ => None,
        };
        if !force
            && self.custom_providers_slot.dir == dir
            && self.custom_providers_slot.value.is_some()
        {
            return;
        }
        let token = self.custom_providers_slot.begin(dir.clone());
        let bg = cx.background_spawn({
            let dir = dir.clone();
            async move {
                match dir {
                    Some(agent_dir) => crate::pi_config::providers::load_custom_providers(&agent_dir),
                    None => Ok(Vec::new()),
                }
            }
        });
        self._custom_providers_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.custom_providers_slot.finish(token, dir, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn open_custom_provider_editor(
        &mut self,
        setup_key: SetupKey,
        agent_dir: PathBuf,
        existing: Option<&crate::pi_config::providers::CustomProviderSummary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = match existing {
            Some(summary) => tabs::providers::CustomProviderEditorState::from_summary(
                setup_key,
                agent_dir,
                summary,
                cx,
            ),
            None => tabs::providers::CustomProviderEditorState::new_blank(setup_key, agent_dir, cx),
        };
        let focus = editor.id_input.read(cx).focus_handle(cx);
        self.custom_provider_editor = Some(editor);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn load_custom_provider_models(&mut self, cx: &mut Context<Self>) {
        let (agent_dir, original_id, base_url, api, api_key_input, clear_api_key) = {
            let Some(ed) = &mut self.custom_provider_editor else {
                return;
            };
            ed.loading_models = true;
            ed.error = None;
            let base_url = ed.base_url_input.read(cx).text().trim().to_string();
            let api = ed.api.clone();
            let raw_key = ed.api_key_input.read(cx).text().trim().to_string();
            let api_key_input = if raw_key.is_empty() {
                None
            } else {
                Some(raw_key)
            };
            (
                ed.target_agent_dir.clone(),
                ed.original_id.clone(),
                base_url,
                api,
                api_key_input,
                ed.clear_api_key,
            )
        };
        cx.notify();
        let bg = cx.background_spawn(async move {
            // Resolve any stored plaintext key strictly inside the background thread; never return it to UI state.
            let effective_key = crate::pi_config::providers::resolve_stored_api_key_for_probe(
                &agent_dir,
                original_id.as_deref(),
                api_key_input.as_deref(),
                clear_api_key,
            );
            crate::pi_config::providers::fetch_endpoint_models(
                &base_url,
                &api,
                effective_key.as_deref(),
            )
        });
        self._load_models_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(found) => {
                    let rows: Vec<tabs::providers::CustomModelRowEditor> = found
                        .iter()
                        .take(30)
                        .map(|m| tabs::providers::CustomModelRowEditor::new(Some(m), cx))
                        .collect();
                    if let Some(ed) = &mut this.custom_provider_editor {
                        ed.loading_models = false;
                        if rows.is_empty() {
                            ed.error = Some(t!("settings-providers-load-models-empty"));
                        } else {
                            ed.models = rows;
                        }
                    }
                    cx.notify();
                }
                Err(err) => {
                    if let Some(ed) = &mut this.custom_provider_editor {
                        ed.loading_models = false;
                        ed.error = Some(err);
                    }
                    cx.notify();
                }
            });
        });
    }

    pub fn save_custom_provider_editor(&mut self, cx: &mut Context<Self>) {
        let (setup_key, agent_dir, draft) = {
            let Some(ed) = &mut self.custom_provider_editor else {
                return;
            };
            match ed.build_draft(cx) {
                Ok(draft) => (ed.target_setup.clone(), ed.target_agent_dir.clone(), draft),
                Err(err) => {
                    ed.error = Some(err);
                    cx.notify();
                    return;
                }
            }
        };
        let token = self.custom_providers_slot.begin(Some(agent_dir.clone()));
        let dir_for_task = agent_dir.clone();
        let bg = cx.background_spawn(async move {
            crate::pi_config::providers::upsert_custom_provider(&dir_for_task, &draft)
        });
        self._custom_providers_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| match res {
                Ok(updated) => {
                    this.custom_provider_editor = None;
                    let _ = this
                        .custom_providers_slot
                        .finish(token, Some(agent_dir), Ok(updated));
                    AppBridge::dispatch(
                        crate::app_bridge::HubCommand::NotifyProvidersChanged(setup_key),
                        cx,
                    );
                    cx.notify();
                }
                Err(err) => {
                    if let Some(ed) = &mut this.custom_provider_editor {
                        ed.error = Some(err);
                    } else {
                        this.notice = Some((err, Color::Warning));
                    }
                    cx.notify();
                }
            });
        });
    }

    pub fn remove_custom_provider_entry(
        &mut self,
        setup_key: SetupKey,
        agent_dir: PathBuf,
        id: String,
        cx: &mut Context<Self>,
    ) {
        self.custom_provider_confirm_delete = None;
        let token = self.custom_providers_slot.begin(Some(agent_dir.clone()));
        let dir_for_task = agent_dir.clone();
        let bg = cx.background_spawn(async move {
            crate::pi_config::providers::remove_custom_provider(&dir_for_task, &id)
        });
        self._custom_providers_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &res {
                    Ok(_) => AppBridge::dispatch(
                        crate::app_bridge::HubCommand::NotifyProvidersChanged(setup_key),
                        cx,
                    ),
                    Err(err) => this.notice = Some((err.clone(), Color::Warning)),
                }
                if this.custom_providers_slot.finish(token, Some(agent_dir), res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn commit_font_field(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let input = match key {
            "ui_font_family" => &self.ui_font_input,
            _ => &self.code_font_input,
        };
        let value = input.read(cx).text().trim().to_string();
        if value.is_empty() {
            let current = Settings::get(cx);
            let fallback = if key == "ui_font_family" {
                current.ui_font_family.clone()
            } else {
                current.buffer_font_family.clone()
            };
            input.update(cx, |field, cx| field.set_text(fallback, cx));
            return;
        }
        crate::settings::set(cx, key, serde_json::json!(value));
    }

    pub fn commit_custom_editor(&mut self, cx: &mut Context<Self>) {
        let value = self.custom_editor_input.read(cx).text().trim().to_string();
        let next = if value.is_empty() { "auto" } else { &value };
        crate::settings::set(cx, "external_editor", serde_json::json!(next));
    }

    pub fn ensure_plugin_fields(&mut self, cx: &mut Context<Self>) {
        let Some(plugins) = self
            .runtime
            .read(cx)
            .plugins
            .as_ref()
            .and_then(|w| w.upgrade())
        else {
            return;
        };
        let settings = Settings::get(cx).clone();
        let missing: Vec<crate::plugins::PluginSetting> = plugins
            .read(cx)
            .settings_sections()
            .into_iter()
            .flat_map(|(_, items)| items)
            .filter(|setting| {
                matches!(
                    setting.kind,
                    crate::plugins::SettingKind::Text { .. }
                        | crate::plugins::SettingKind::Number { .. }
                ) && !self.plugin_fields.contains_key(&setting.full_key())
            })
            .collect();
        for setting in missing {
            let value = setting.text(&setting.value(&settings));
            let placeholder = match &setting.kind {
                crate::plugins::SettingKind::Text { placeholder, .. } => placeholder.clone(),
                _ => SharedString::default(),
            };
            let secret = matches!(
                setting.kind,
                crate::plugins::SettingKind::Text { secret: true, .. }
            );
            let input = cx.new(|cx| {
                let mut input = TextInput::single_line(placeholder, cx);
                input.set_text(value, cx);
                if secret {
                    input.set_masked(true, cx);
                }
                input
            });
            self.plugin_fields.insert(setting.full_key(), input);
        }
    }

    pub fn sync_plugin_fields_from_settings(&mut self, cx: &mut Context<Self>) {
        let Some(plugins) = self
            .runtime
            .read(cx)
            .plugins
            .as_ref()
            .and_then(|w| w.upgrade())
        else {
            return;
        };
        let settings = Settings::get(cx).clone();
        for (key, input) in &self.plugin_fields {
            let Some(setting) = plugins.read(cx).setting(key).cloned() else {
                continue;
            };
            let value = setting.text(&setting.value(&settings));
            input.update(cx, |field, cx| {
                if field.text() != value {
                    field.set_text(value, cx);
                }
            });
        }
    }

    pub fn commit_plugin_field(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(input) = self.plugin_fields.get(key).cloned() else {
            return;
        };
        let Some(plugins) = self
            .runtime
            .read(cx)
            .plugins
            .as_ref()
            .and_then(|w| w.upgrade())
        else {
            return;
        };
        let Some(setting) = plugins.read(cx).setting(key).cloned() else {
            return;
        };
        let current = setting.value(Settings::get(cx));
        let text = input.read(cx).text().to_string();
        match tabs::plugins::evaluate_plugin_field_commit(&setting, &current, &text) {
            tabs::plugins::PluginFieldCommit::Save(value) => {
                crate::settings::set(cx, key, value);
            }
            tabs::plugins::PluginFieldCommit::Unchanged => {}
            tabs::plugins::PluginFieldCommit::Revert {
                revert_to,
                bad_text,
            } => {
                input.update(cx, |field, cx| field.set_text(revert_to, cx));
                self.notice = Some((
                    t!(
                        "settings-does-not-fit",
                        text = bad_text,
                        setting = setting.title
                    ),
                    Color::Warning,
                ));
                cx.notify();
            }
        }
    }

    pub fn load_agent_defaults_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        if !force && self.agent_defaults_slot.dir == dir && self.agent_defaults_slot.value.is_some()
        {
            return;
        }
        let token = self.agent_defaults_slot.begin(dir.clone());
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            match &task_dir {
                Some(path) => crate::pi_config::defaults::load(path),
                None => Ok(crate::pi_config::defaults::AgentDefaults::default()),
            }
        });
        self._defaults_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.agent_defaults_slot.finish(token, dir, result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn set_agent_thinking_level(&mut self, level: Option<String>, cx: &mut Context<Self>) {
        let Some(dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let token = self.agent_defaults_slot.begin(Some(dir.clone()));
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            crate::pi_config::defaults::set_thinking_level(&task_dir, level.as_deref())
        });
        self._defaults_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if result.is_ok() {
                    this.needs_reload_banner = true;
                } else if let Err(err) = &result {
                    this.notice = Some((err.clone(), Color::Warning));
                }
                if this.agent_defaults_slot.finish(token, Some(dir), result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn set_agent_default_model(
        &mut self,
        target: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let token = self.agent_defaults_slot.begin(Some(dir.clone()));
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            let pair = target.as_ref().map(|(p, m)| (p.as_str(), m.as_str()));
            crate::pi_config::defaults::set_default_model(&task_dir, pair)
        });
        self._defaults_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if result.is_ok() {
                    this.needs_reload_banner = true;
                } else if let Err(err) = &result {
                    this.notice = Some((err.clone(), Color::Warning));
                }
                if this.agent_defaults_slot.finish(token, Some(dir), result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn agent_defaults_ok(&self) -> Option<&crate::pi_config::defaults::AgentDefaults> {
        self.agent_defaults_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().ok())
    }

    pub fn agent_defaults_err(&self) -> Option<&str> {
        self.agent_defaults_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().err().map(String::as_str))
    }

    pub fn load_permissions_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        if !force && self.permissions_slot.dir == dir && self.permissions_slot.value.is_some() {
            return;
        }
        let token = self.permissions_slot.begin(dir.clone());
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            match &task_dir {
                Some(path) => crate::pi_config::permissions::load(path),
                None => Ok(crate::pi_config::permissions::StoredPermissionsConfig::default()),
            }
        });
        self._permissions_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.permissions_slot.finish(token, dir, result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn set_default_permission_mode(&mut self, mode: Option<String>, cx: &mut Context<Self>) {
        let Some(dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let token = self.permissions_slot.begin(Some(dir.clone()));
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            crate::pi_config::permissions::set_default_mode(&task_dir, mode.as_deref())
        });
        self._permissions_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &result {
                    Ok(_) => this.needs_reload_banner = true,
                    Err(err) => this.notice = Some((err.clone(), Color::Warning)),
                }
                if this.permissions_slot.finish(token, Some(dir), result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn permissions_ok(
        &self,
    ) -> Option<&crate::pi_config::permissions::StoredPermissionsConfig> {
        self.permissions_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().ok())
    }

    pub fn permissions_err(&self) -> Option<&str> {
        self.permissions_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().err().map(String::as_str))
    }

    pub fn submit_permission_rule(&mut self, cx: &mut Context<Self>) {
        let raw = self.permission_rule_input.read(cx).text().to_string();
        match tabs::permissions::normalize_rule_input(&raw) {
            Ok(rule) => {
                let bucket = self.permission_rule_bucket;
                self.mutate_permission_rule(true, bucket, &rule, cx);
                self.permission_rule_input.update(cx, |i, cx| i.clear(cx));
            }
            Err(err) => {
                self.notice = Some((err, Color::Warning));
                cx.notify();
            }
        }
    }

    pub fn mutate_permission_rule(
        &mut self,
        add: bool,
        bucket: crate::pi_config::permissions::PermissionRuleBucket,
        rule: &str,
        cx: &mut Context<Self>,
    ) {
        let settings = Settings::get(cx).clone();
        let mut live_sent = false;
        if let Some(chat) = self
            .runtime
            .read(cx)
            .active_chat
            .as_ref()
            .and_then(|w| w.upgrade())
        {
            let can_rpc = {
                let view = chat.read(cx);
                view.is_ready()
                    && view.supports_permissions()
                    && tabs::permissions::live_chat_matches_selected_setup(
                        view.workspace_path(),
                        &self.selected_setup,
                        &settings,
                    )
            };
            if can_rpc {
                let res = chat.update(cx, |c, cx| c.apply_permission_rule(add, bucket, rule, cx));
                if let Err(err) = res {
                    self.notice = Some((err, Color::Warning));
                } else {
                    live_sent = true;
                    chat.update(cx, |c, cx| c.refresh_permission_rules(cx));
                }
            }
        }
        if live_sent {
            // Live RPC with `persist: true` owns the disk update; avoid a concurrent double-write race.
            self.load_permissions_async(true, cx);
            cx.notify();
            return;
        }
        if let Some(dir) = self.selected_agent_dir(cx) {
            let token = self.permissions_slot.begin(Some(dir.clone()));
            let task_dir = dir.clone();
            let rule_owned = rule.to_string();
            let bg = cx.background_spawn(async move {
                if add {
                    crate::pi_config::permissions::add_rule(&task_dir, bucket, &rule_owned)
                } else {
                    crate::pi_config::permissions::remove_rule(&task_dir, bucket, &rule_owned)
                }
            });
            self._permissions_task = cx.spawn(async move |this, cx| {
                let res = bg.await;
                let _ = this.update(cx, |this, cx| {
                    match &res {
                        Ok(_) => this.needs_reload_banner = true,
                        Err(err) => this.notice = Some((err.clone(), Color::Warning)),
                    }
                    if this.permissions_slot.finish(token, Some(dir), res) {
                        cx.notify();
                    }
                });
            });
        }
        cx.notify();
    }

    pub fn load_session_modes_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        if !force && self.session_modes_slot.dir == dir && self.session_modes_slot.value.is_some()
        {
            return;
        }
        let token = self.session_modes_slot.begin(dir.clone());
        let task_dir = dir.clone();
        let bg = cx.background_spawn(async move {
            match &task_dir {
                Some(path) => crate::pi_config::modes::load(path),
                None => Ok(crate::pi_config::modes::AgentModes::default()),
            }
        });
        self._modes_task = cx.spawn(async move |this, cx| {
            let result = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.session_modes_slot.finish(token, dir, result) {
                    cx.notify();
                }
            });
        });
    }

    pub fn session_modes_ok(&self) -> Option<&crate::pi_config::modes::AgentModes> {
        self.session_modes_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().ok())
    }

    pub fn session_modes_err(&self) -> Option<&str> {
        self.session_modes_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().err().map(String::as_str))
    }

    pub fn current_budget_config(&self) -> Option<crate::pi_config::budget::BudgetConfig> {
        self.budget_draft_config.clone().or_else(|| {
            self.budget_slot
                .value
                .as_ref()
                .and_then(|res| res.as_ref().ok())
                .and_then(|snap| snap.saved_config.clone())
        })
    }

    /// Serializes rapid consecutive policy clicks through an optimistic draft
    /// config so toggling two switches quickly never loses the first edit.
    pub fn mutate_budget_config(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut crate::pi_config::budget::BudgetConfig),
    ) {
        let mut next = self.current_budget_config().unwrap_or_default();
        mutate(&mut next);
        self.budget_draft_config = Some(next.clone());
        self.save_budget_config_async(next, cx);
    }

    pub fn load_budget_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let dir = self.selected_agent_dir(cx);
        let range = self.budget_range;
        let cache_key = dir.as_ref().map(|d| d.join(format!("__range_{range:?}")));
        if !force && self.budget_slot.dir == cache_key && self.budget_slot.value.is_some() {
            return;
        }
        let token = self.budget_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            match dir {
                Some(agent_dir) => {
                    let now_ms = chrono::Utc::now().timestamp_millis();
                    Ok(crate::pi_config::budget::load_dashboard(
                        &agent_dir, range, now_ms,
                    ))
                }
                None => Err("no local agent directory available".to_string()),
            }
        });
        self._budget_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.budget_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn save_budget_config_async(
        &mut self,
        config: crate::pi_config::budget::BudgetConfig,
        cx: &mut Context<Self>,
    ) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let range = self.budget_range;
        let cache_key = Some(agent_dir.join(format!("__range_{range:?}")));
        let token = self.budget_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            crate::pi_config::budget::save_budget_config(&agent_dir, &config)?;
            let now_ms = chrono::Utc::now().timestamp_millis();
            Ok::<_, String>(crate::pi_config::budget::load_dashboard(
                &agent_dir, range, now_ms,
            ))
        });
        self._budget_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &res {
                    Ok(_) => {
                        this.budget_rule_editor = None;
                    }
                    Err(err) => {
                        if let Some(ed) = &mut this.budget_rule_editor {
                            ed.error = Some(err.clone());
                        } else {
                            this.notice = Some((err.clone(), Color::Warning));
                        }
                    }
                }
                if res.is_ok() {
                    if this.budget_slot.finish(token, cache_key, res) {
                        this.budget_draft_config = None;
                    }
                } else if token == this.budget_slot.generation {
                    this.budget_draft_config = None;
                }
                cx.notify();
            });
        });
    }

    pub fn reset_budget_to_clean_tracking_async(&mut self, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let range = self.budget_range;
        let cache_key = Some(agent_dir.join(format!("__range_{range:?}")));
        let token = self.budget_slot.begin(cache_key.clone());
        let bg = cx.background_spawn(async move {
            crate::pi_config::budget::reset_budget_to_clean_tracking(&agent_dir)?;
            let now_ms = chrono::Utc::now().timestamp_millis();
            Ok::<_, String>(crate::pi_config::budget::load_dashboard(
                &agent_dir, range, now_ms,
            ))
        });
        self._budget_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match &res {
                    Ok(_) => {
                        this.notice = Some((t!("settings-budget-reset-notice"), Color::Success));
                    }
                    Err(err) => {
                        this.notice = Some((err.clone(), Color::Warning));
                    }
                }
                if this.budget_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn open_budget_rule_editor(
        &mut self,
        provider: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing_cfg = self.current_budget_config();
        let existing_rule = match (&provider, &existing_cfg) {
            (None, Some(cfg)) => cfg.global.as_ref(),
            (Some(p), Some(cfg)) if !p.is_empty() => cfg.providers.get(p),
            _ => None,
        };
        let tz = existing_cfg.as_ref().and_then(|c| c.timezone.as_deref());
        let editor =
            tabs::usage_budget::BudgetRuleEditorState::open(provider, existing_rule, tz, cx);
        let focus = if editor.is_provider_rule {
            editor.provider_input.read(cx).focus_handle(cx)
        } else {
            editor.limit_usd_input.read(cx).focus_handle(cx)
        };
        self.budget_rule_editor = Some(editor);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn save_budget_rule_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.budget_rule_editor else {
            return;
        };
        let original_provider = editor.original_provider.clone();
        match editor.build_rule(cx) {
            Ok((provider, rule)) => {
                let mut next = self.current_budget_config().unwrap_or_default();
                let had_rules = next.has_rules();
                match provider {
                    None => next.global = Some(rule),
                    Some(id) => {
                        if let Some(old_id) = original_provider
                            && old_id != id
                        {
                            next.providers.remove(&old_id);
                        }
                        next.providers.insert(id, rule);
                    }
                }
                if !had_rules {
                    next.enabled = true;
                    next.track_usage = true;
                }
                self.save_budget_config_async(next, cx);
            }
            Err(err) => {
                if let Some(ed) = &mut self.budget_rule_editor {
                    ed.error = Some(err);
                }
                cx.notify();
            }
        }
    }

    pub fn delete_budget_rule(&mut self, provider: Option<String>, cx: &mut Context<Self>) {
        let Some(mut next) = self.current_budget_config() else {
            return;
        };
        match provider {
            None => next.global = None,
            Some(id) => {
                next.providers.remove(&id);
            }
        }
        if !next.has_rules() {
            next.enabled = false;
        }
        self.save_budget_config_async(next, cx);
    }

    pub fn open_budget_sync_modal(
        &mut self,
        provider: Option<String>,
        current_effective_usd: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modal = tabs::usage_budget::BudgetSyncModalState::open(
            provider,
            current_effective_usd,
            cx,
        );
        let focus = modal.actual_usd_input.read(cx).focus_handle(cx);
        self.budget_sync_modal = Some(modal);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn run_budget_sync_modal(&mut self, cx: &mut Context<Self>) {
        let Some(installation) = self.selected_installation(cx) else {
            if let Some(modal) = &mut self.budget_sync_modal {
                modal.error = Some(t!("settings-pi-not-ready"));
            }
            cx.notify();
            return;
        };
        let (provider, actual_usd) = {
            let Some(modal) = &self.budget_sync_modal else {
                return;
            };
            let Some(val) = modal.parsed_actual_usd(cx) else {
                if let Some(m) = &mut self.budget_sync_modal {
                    m.error = Some(t!("settings-budget-err-limit"));
                }
                cx.notify();
                return;
            };
            (modal.scope_provider.clone(), val)
        };
        if let Some(modal) = &mut self.budget_sync_modal {
            modal.running = true;
            modal.error = None;
        }
        cx.notify();

        let bg = cx.background_spawn(async move {
            crate::pi_config::budget::sync_invoice_via_pi(
                &installation,
                provider.as_deref(),
                actual_usd,
            )
        });
        self._budget_sync_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(_) => {
                        this.budget_sync_modal = None;
                        this.notice = Some((t!("settings-budget-synced-notice"), Color::Success));
                        this.load_budget_async(true, cx);
                    }
                    Err(err) => {
                        if let Some(modal) = &mut this.budget_sync_modal {
                            modal.running = false;
                            modal.error = Some(err);
                        }
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn effective_projects_root(&self, cx: &App) -> Option<PathBuf> {
        let local_workspaces: Vec<PathBuf> = self
            .runtime
            .read(cx)
            .workspaces
            .iter()
            .filter(|path| !crate::remote_path::is_remote(path))
            .cloned()
            .collect();
        if let Some(selected) = &self.projects_selected_root
            && local_workspaces.contains(selected)
        {
            return Some(selected.clone());
        }
        self.active_local_project(cx)
            .or_else(|| local_workspaces.into_iter().next())
    }

    pub fn load_projects_insights_async(&mut self, force: bool, cx: &mut Context<Self>) {
        let agent_dir = self.selected_agent_dir(cx);
        let project_root = self.effective_projects_root(cx);
        let focused = project_root
            .as_deref()
            .and_then(|root| resolve_focused_subrepo(self.projects_focused_subrepo.as_deref(), root));
        if self.projects_focused_subrepo != focused {
            self.projects_focused_subrepo = focused.clone();
        }
        let cache_key = match (&agent_dir, &project_root) {
            (Some(a), Some(p)) => {
                let focus_tag = focused
                    .as_ref()
                    .map(|f| f.display().to_string())
                    .unwrap_or_default();
                Some(PathBuf::from(format!(
                    "{}|{}|{focus_tag}",
                    a.display(),
                    p.display()
                )))
            }
            _ => None,
        };
        if !force && self.projects_slot.dir == cache_key && self.projects_slot.value.is_some() {
            return;
        }
        let token = self.projects_slot.begin(cache_key.clone());
        let git_exec = Settings::get(cx)
            .resolved_git_executable()
            .display()
            .to_string();
        let launches = crate::sessions::launches();
        let bg = cx.background_spawn(async move {
            match (agent_dir, project_root) {
                (Some(a), Some(p)) => Ok(crate::pi_config::project_insights::analyze(
                    &a,
                    &p,
                    focused.as_deref(),
                    &git_exec,
                    &launches,
                )),
                (None, _) => Err("no local agent directory available".to_string()),
                (_, None) => Err("no local project selected".to_string()),
            }
        });
        self._projects_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.projects_slot.finish(token, cache_key, res) {
                    cx.notify();
                }
            });
        });
    }

    pub fn trust_project_path(&mut self, project: PathBuf, cx: &mut Context<Self>) {
        let Some(agent_dir) = self.selected_agent_dir(cx) else {
            return;
        };
        let bg = cx.background_spawn(async move {
            crate::trust::set_decision(&project, &agent_dir, Some(true))
                .map_err(|error| error.to_string())
        });
        self._trust_task = cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.notice = Some((t!("settings-project-trusted-notice"), Color::Success));
                        this.refresh_tab_data_forced(cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn flush_color_studio_pending(&mut self, cx: &mut Context<Self>) {
        if self.color_studio_pending.is_empty() {
            return;
        }
        self.color_studio_debounce_gen = self.color_studio_debounce_gen.wrapping_add(1);
        let mut next = Settings::get(cx).theme_overrides.clone();
        if self.color_studio_pending.drain_into(&mut next) {
            crate::settings::set(cx, "theme_overrides", next.to_json());
        }
    }

    pub fn set_color_studio_track(&mut self, dark: bool, cx: &mut Context<Self>) {
        if self.color_studio_dark_track == dark {
            return;
        }
        self.flush_color_studio_pending(cx);
        self.color_studio_dark_track = dark;
        self.sync_color_studio_inputs_from_settings(true, cx);
        cx.notify();
    }

    pub fn sync_color_studio_inputs_from_settings(&mut self, force: bool, cx: &mut Context<Self>) {
        let settings = Settings::get(cx).clone();
        let choice = crate::settings::BuiltinTheme::from_setting(&settings.theme);
        let custom = settings
            .active_custom_theme
            .as_deref()
            .and_then(|slug| {
                self.custom_themes_cache
                    .iter()
                    .find(|(s, _)| s == slug)
                    .map(|(_, t)| t.clone())
            })
            .or_else(|| {
                settings
                    .active_custom_theme
                    .as_deref()
                    .and_then(crate::ui::theme::load_custom_theme)
            });
        let palette = crate::ui::theme::resolve_studio_palette(
            choice.preset,
            custom.as_ref(),
            &settings.theme_overrides,
            self.color_studio_dark_track,
        );
        for spec in tabs::color_studio::STUDIO_TOKENS {
            let expected_rgb = palette.get(spec.key);
            let has_pending = self
                .color_studio_pending
                .has_key(self.color_studio_dark_track, spec.key);
            if let Some(input) = self.color_studio_hex_inputs.get(spec.key) {
                let current_text = input.read(cx).text().to_string();
                if should_overwrite_hex_input(&current_text, expected_rgb, has_pending, force) {
                    let formatted = crate::ui::theme::format_hex_rgb(expected_rgb);
                    input.update(cx, |editor, cx| editor.set_text(formatted, cx));
                }
            }
        }
    }

    fn on_color_studio_hex_edited(
        &mut self,
        key: &'static str,
        raw: String,
        cx: &mut Context<Self>,
    ) {
        let Some((rgb, _)) = tabs::color_studio::normalize_hex_input(&raw) else {
            cx.notify();
            return;
        };
        let settings = Settings::get(cx).clone();
        let choice = crate::settings::BuiltinTheme::from_setting(&settings.theme);
        let custom = settings
            .active_custom_theme
            .as_deref()
            .and_then(|slug| {
                self.custom_themes_cache
                    .iter()
                    .find(|(s, _)| s == slug)
                    .map(|(_, t)| t.clone())
            });
        let dark = self.color_studio_dark_track;
        let current_resolved = crate::ui::theme::resolve_studio_palette(
            choice.preset,
            custom.as_ref(),
            &settings.theme_overrides,
            dark,
        );
        if current_resolved.get(key) == rgb && !self.color_studio_pending.has_key(dark, key) {
            cx.notify();
            return;
        }
        // Accumulate multi-field edits and debounce JSONC persistence by 90ms
        self.color_studio_pending.record(dark, key, rgb);
        self.color_studio_debounce_gen = self.color_studio_debounce_gen.wrapping_add(1);
        let token = self.color_studio_debounce_gen;
        self._color_studio_debounce_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(90))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.color_studio_debounce_gen != token {
                    return;
                }
                this.flush_color_studio_pending(cx);
            });
        });
        cx.notify();
    }

    pub fn set_color_studio_token_immediate(
        &mut self,
        dark: bool,
        key: &'static str,
        rgb: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        self.flush_color_studio_pending(cx);
        let mut next = Settings::get(cx).theme_overrides.clone();
        next.track_mut(dark).set(key, rgb);
        crate::settings::set(cx, "theme_overrides", next.to_json());
        self.sync_color_studio_inputs_from_settings(true, cx);
        cx.notify();
    }

    pub fn reset_color_studio_track(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.color_studio_pending.clear();
        self.color_studio_debounce_gen = self.color_studio_debounce_gen.wrapping_add(1);
        let mut next = Settings::get(cx).theme_overrides.clone();
        *next.track_mut(dark) = crate::ui::theme::ThemeModeOverrides::default();
        crate::settings::set(cx, "theme_overrides", next.to_json());
        self.sync_color_studio_inputs_from_settings(true, cx);
        cx.notify();
    }

    pub fn reset_color_studio_all(&mut self, cx: &mut Context<Self>) {
        self.color_studio_pending.clear();
        self.color_studio_debounce_gen = self.color_studio_debounce_gen.wrapping_add(1);
        crate::settings::set_many(
            cx,
            &[
                ("active_custom_theme", serde_json::Value::Null),
                ("theme_overrides", serde_json::json!({})),
            ],
        );
        self.sync_color_studio_inputs_from_settings(true, cx);
        cx.notify();
    }

    pub fn load_custom_themes_async(&mut self, cx: &mut Context<Self>) {
        self.color_studio_list_gen = self.color_studio_list_gen.wrapping_add(1);
        let token = self.color_studio_list_gen;
        let bg = cx.background_spawn(async move { crate::ui::theme::list_custom_themes() });
        self._color_studio_list_task = cx.spawn(async move |this, cx| {
            let list = bg.await;
            let _ = this.update(cx, |this, cx| {
                if this.color_studio_list_gen != token {
                    return;
                }
                this.custom_themes_cache = list;
                this.sync_color_studio_inputs_from_settings(false, cx);
                cx.notify();
            });
        });
    }

    fn build_exported_pie_theme(&self, name: String, cx: &App) -> crate::ui::theme::ExportedPieTheme {
        let settings = Settings::get(cx);
        let choice = crate::settings::BuiltinTheme::from_setting(&settings.theme);
        let custom = settings
            .active_custom_theme
            .as_deref()
            .and_then(|slug| {
                self.custom_themes_cache
                    .iter()
                    .find(|(s, _)| s == slug)
                    .map(|(_, t)| t.clone())
            })
            .or_else(|| {
                settings
                    .active_custom_theme
                    .as_deref()
                    .and_then(crate::ui::theme::load_custom_theme)
            });
        let light_pal = crate::ui::theme::resolve_studio_palette(
            choice.preset,
            custom.as_ref(),
            &settings.theme_overrides,
            false,
        );
        let dark_pal = crate::ui::theme::resolve_studio_palette(
            choice.preset,
            custom.as_ref(),
            &settings.theme_overrides,
            true,
        );
        crate::ui::theme::ExportedPieTheme {
            name,
            light: crate::ui::theme::ThemeModeOverrides::from_palette(&light_pal),
            dark: crate::ui::theme::ThemeModeOverrides::from_palette(&dark_pal),
        }
    }

    pub fn save_current_as_custom_theme(&mut self, cx: &mut Context<Self>) {
        self.flush_color_studio_pending(cx);
        let name = self.color_studio_save_name_input.read(cx).text().trim().to_string();
        let slug = crate::ui::theme::slugify_theme_name(&name);
        if name.is_empty() || slug.is_empty() {
            self.notice = Some((t!("settings-studio-err-name"), Color::Warning));
            cx.notify();
            return;
        }
        let exported = self.build_exported_pie_theme(name.clone(), cx);
        let slug_bg = slug.clone();
        let bg = cx.background_spawn(async move {
            crate::ui::theme::save_custom_theme(&slug_bg, &exported)?;
            Ok::<_, String>(crate::ui::theme::list_custom_themes())
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(list) => {
                        this.custom_themes_cache = list;
                        this.color_studio_save_open = false;
                        this.color_studio_save_name_input
                            .update(cx, |input, cx| input.set_text("", cx));
                        crate::settings::set_many(
                            cx,
                            &[
                                ("active_custom_theme", serde_json::json!(slug)),
                                ("theme_overrides", serde_json::json!({})),
                            ],
                        );
                        this.notice =
                            Some((t!("settings-studio-saved-notice", name = name), Color::Success));
                        this.sync_color_studio_inputs_from_settings(true, cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn delete_custom_theme_by_slug(&mut self, slug: String, cx: &mut Context<Self>) {
        let slug_bg = slug.clone();
        let bg = cx.background_spawn(async move {
            crate::ui::theme::delete_custom_theme(&slug_bg)?;
            Ok::<_, String>(crate::ui::theme::list_custom_themes())
        });
        cx.spawn(async move |this, cx| {
            let res = bg.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(list) => {
                        this.custom_themes_cache = list;
                        if Settings::get(cx).active_custom_theme.as_deref() == Some(slug.as_str()) {
                            crate::settings::set(cx, "active_custom_theme", serde_json::Value::Null);
                        }
                        this.notice =
                            Some((t!("settings-studio-deleted-notice"), Color::Success));
                        this.sync_color_studio_inputs_from_settings(true, cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_pie_theme_dialog(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("settings-studio-import-prompt").into()),
        });
        self._color_studio_dialog_task = cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let Some(source) = paths.into_iter().next() else {
                return;
            };
            let res = cx
                .background_spawn(async move {
                    let theme = crate::ui::theme::load_custom_theme_from_path(&source)?;
                    let slug = crate::ui::theme::slugify_theme_name(&theme.name);
                    let slug = if slug.is_empty() {
                        "imported-theme".to_string()
                    } else {
                        slug
                    };
                    crate::ui::theme::save_custom_theme(&slug, &theme)?;
                    let list = crate::ui::theme::list_custom_themes();
                    Ok::<_, String>((slug, theme.name, list))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok((slug, name, list)) => {
                        this.custom_themes_cache = list;
                        crate::settings::set_many(
                            cx,
                            &[
                                ("active_custom_theme", serde_json::json!(slug)),
                                ("theme_overrides", serde_json::json!({})),
                            ],
                        );
                        this.notice = Some((
                            t!("settings-studio-imported-notice", name = name),
                            Color::Success,
                        ));
                        this.sync_color_studio_inputs_from_settings(true, cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn export_pie_theme_dialog(&mut self, cx: &mut Context<Self>) {
        self.flush_color_studio_pending(cx);
        let settings = Settings::get(cx);
        let choice = crate::settings::BuiltinTheme::from_setting(&settings.theme);
        let default_name = settings
            .active_custom_theme
            .as_deref()
            .and_then(|slug| {
                self.custom_themes_cache
                    .iter()
                    .find(|(s, _)| s == slug)
                    .map(|(_, t)| t.name.clone())
            })
            .unwrap_or_else(|| crate::ui::theme::preset_label(choice.preset).to_string());
        let exported = self.build_exported_pie_theme(default_name.clone(), cx);
        let suggested = format!(
            "{}.pie-theme.json",
            crate::ui::theme::slugify_theme_name(&default_name)
        );
        let dir = crate::ui::theme::themes_directory()
            .or_else(crate::sessions::home_directory)
            .unwrap_or_else(|| PathBuf::from("."));
        let prompt = cx.prompt_for_new_path(&dir, Some(&suggested));
        self._color_studio_dialog_task = cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = prompt.await else {
                return;
            };
            let dest_display = crate::sessions::display_path(&dest);
            let res = cx
                .background_spawn(async move {
                    crate::ui::theme::export_custom_theme_to_path(&dest, &exported)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.notice = Some((
                            t!("settings-studio-exported-notice", path = dest_display),
                            Color::Success,
                        ));
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn save_session_modes(
        &mut self,
        next: crate::pi_config::modes::AgentModes,
        cx: &mut Context<Self>,
    ) {
        let settings = Settings::get(cx).clone();
        let mut live_sent = false;
        if let Some(chat) = self
            .runtime
            .read(cx)
            .active_chat
            .as_ref()
            .and_then(|w| w.upgrade())
        {
            let matches_setup = {
                let view = chat.read(cx);
                view.is_ready()
                    && tabs::permissions::live_chat_matches_selected_setup(
                        view.workspace_path(),
                        &self.selected_setup,
                        &settings,
                    )
            };
            if matches_setup {
                match chat.update(cx, |c, cx| c.apply_session_mode(&next, cx)) {
                    Ok(()) => live_sent = true,
                    Err(err) => self.notice = Some((err, Color::Warning)),
                }
            }
        }
        if let Some(dir) = self.selected_agent_dir(cx) {
            let token = self.session_modes_slot.begin(Some(dir.clone()));
            let task_dir = dir.clone();
            let bg = cx.background_spawn(async move { crate::pi_config::modes::save(&task_dir, &next) });
            self._modes_task = cx.spawn(async move |this, cx| {
                let res = bg.await;
                let _ = this.update(cx, |this, cx| {
                    if res.is_ok() && !live_sent {
                        this.needs_reload_banner = true;
                    }
                    if let Err(err) = &res {
                        this.notice = Some((err.clone(), Color::Warning));
                    }
                    if this.session_modes_slot.finish(token, Some(dir), res) {
                        cx.notify();
                    }
                });
            });
        }
        cx.notify();
    }

    pub fn commit_git_executable(&mut self, cx: &mut Context<Self>) {
        let value = self.git_executable_input.read(cx).text().trim().to_string();
        if value != Settings::get(cx).git_executable {
            crate::settings::set(cx, "git_executable", serde_json::json!(value));
        }
    }

    pub fn probe_git_and_gh(&mut self, cx: &mut Context<Self>) {
        self.git_probing = true;
        let git_exec = Settings::get(cx).resolved_git_executable();
        let probe = cx.background_spawn(async move {
            let git = crate::pi_config::git_env::probe_git(&git_exec);
            let gh = crate::pi_config::git_env::probe_gh();
            (git, gh)
        });
        self._git_probe_task = cx.spawn(async move |this, cx| {
            let (git, gh) = probe.await;
            let _ = this.update(cx, |this, cx| {
                this.git_env_cache = Some(git);
                this.gh_env_cache = Some(gh);
                this.git_probing = false;
                cx.notify();
            });
        });
        cx.notify();
    }

    pub fn scan_workspace_repos(&mut self, force: bool, cx: &mut Context<Self>) {
        let ws = self
            .runtime
            .read(cx)
            .active_workspace
            .clone()
            .filter(|path| !crate::remote_path::is_remote(path));
        if !force && ws == self.discovered_repos_ws {
            return;
        }
        self.discovered_repos_ws = ws.clone();
        let Some(ws_path) = ws else {
            self.discovered_repos.clear();
            return;
        };
        let git_exec = Settings::get(cx).resolved_git_executable();
        let scan = cx.background_spawn(async move {
            tabs::git::scan_repos_blocking(&git_exec, &ws_path)
        });
        self._git_repos_task = cx.spawn(async move |this, cx| {
            let found = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.discovered_repos = found;
                cx.notify();
            });
        });
    }

    pub fn open_git_identity_editor(
        &mut self,
        repo_path: PathBuf,
        label: String,
        current: crate::pi_config::git_env::GitRepoIdentity,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name_input = cx.new(|cx| {
            let mut input = TextInput::single_line(t!("settings-git-name-placeholder"), cx);
            if let Some(local) = &current.local_name {
                input.set_text(local.clone(), cx);
            }
            input
        });
        let email_input = cx.new(|cx| {
            let mut input = TextInput::single_line(t!("settings-git-email-placeholder"), cx);
            if let Some(local) = &current.local_email {
                input.set_text(local.clone(), cx);
            }
            input
        });
        let focus = name_input.read(cx).focus_handle(cx);
        self.editing_git_identity = Some(GitIdentityEditor {
            repo_path,
            label,
            current,
            name_input,
            email_input,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn save_git_identity(&mut self, clear: bool, cx: &mut Context<Self>) {
        let Some(editor) = &self.editing_git_identity else {
            return;
        };
        let repo_path = editor.repo_path.clone();
        let (name, email) = if clear {
            (String::new(), String::new())
        } else {
            (
                editor.name_input.read(cx).text().trim().to_string(),
                editor.email_input.read(cx).text().trim().to_string(),
            )
        };
        let git_exec = Settings::get(cx).resolved_git_executable();
        let task = cx.background_spawn(async move {
            crate::pi_config::git_env::set_local_identity(&git_exec, &repo_path, &name, &email)
        });
        self._git_identity_task = cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.editing_git_identity = None;
                        this.notice = Some((t!("settings-git-identity-saved"), Color::Success));
                        this.scan_workspace_repos(true, cx);
                    }
                    Err(err) => {
                        this.notice = Some((err, Color::Warning));
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn ensure_local_setup_fields(
        &mut self,
        setups: &[crate::setups::PiSetup],
        cx: &mut Context<Self>,
    ) {
        let names: Vec<String> = setups.iter().map(|s| s.name.to_string()).collect();
        self.local_setup_fields.retain(|k, _| names.contains(k));
        for setup in setups {
            let key = setup.name.to_string();
            self.local_setup_fields.entry(key).or_insert_with(|| {
                let exec_text = setup
                    .launch
                    .executable
                    .as_ref()
                    .map(|p| crate::sessions::display_path(p))
                    .unwrap_or_default();
                let dir_text = setup
                    .launch
                    .agent_dir
                    .as_ref()
                    .map(|p| crate::sessions::display_path(p))
                    .unwrap_or_default();
                let exec_in = cx.new(|cx| {
                    let mut input =
                        TextInput::single_line(t!("settings-setup-exec-placeholder"), cx);
                    input.set_text(exec_text, cx);
                    input
                });
                let dir_in = cx.new(|cx| {
                    let mut input =
                        TextInput::single_line(t!("settings-setup-dir-placeholder"), cx);
                    input.set_text(dir_text, cx);
                    input
                });
                (exec_in, dir_in)
            });
        }
    }

    pub fn commit_local_setup_fields(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some((exec_in, dir_in)) = self.local_setup_fields.get(name) else {
            return;
        };
        let exec_raw = exec_in.read(cx).text().trim().to_string();
        let dir_raw = dir_in.read(cx).text().trim().to_string();
        let mut setups = Settings::get(cx).pi_setups.clone();
        if let Some(target) = setups.iter_mut().find(|s| s.name.as_ref() == name) {
            target.launch.executable = (!exec_raw.is_empty()).then(|| crate::setups::expand(&exec_raw));
            target.launch.agent_dir = (!dir_raw.is_empty()).then(|| crate::setups::expand(&dir_raw));
            crate::settings::set(cx, "pi_setups", crate::setups::to_json(&setups));
        }
    }

    pub fn add_local_setup(&mut self, cx: &mut Context<Self>) {
        let raw_name = self.new_setup_name.read(cx).text().to_string();
        let raw_exec = self.new_setup_exec.read(cx).text().trim().to_string();
        let raw_dir = self.new_setup_agent_dir.read(cx).text().trim().to_string();
        let mut setups = Settings::get(cx).pi_setups.clone();
        let name = match tabs::pi_setups::validate_setup_name(&raw_name, &setups, None) {
            Ok(name) => name,
            Err(err) => {
                self.notice = Some((err, Color::Warning));
                cx.notify();
                return;
            }
        };
        setups.push(crate::setups::PiSetup {
            name: name.into(),
            launch: Launch {
                executable: (!raw_exec.is_empty()).then(|| crate::setups::expand(&raw_exec)),
                agent_dir: (!raw_dir.is_empty()).then(|| crate::setups::expand(&raw_dir)),
                env: Vec::new(),
                args: Vec::new(),
                host: None,
            },
            projects: Vec::new(),
        });
        crate::settings::set(cx, "pi_setups", crate::setups::to_json(&setups));
        self.new_setup_name.update(cx, |i, cx| i.clear(cx));
        self.new_setup_exec.update(cx, |i, cx| i.clear(cx));
        self.new_setup_agent_dir.update(cx, |i, cx| i.clear(cx));
        self.notice = None;
        cx.notify();
    }

    pub fn ensure_remote_setup_fields(
        &mut self,
        setups: &[crate::setups::PiSetup],
        cx: &mut Context<Self>,
    ) {
        let len = setups.len();
        self.remote_setup_fields.retain(|&idx, _| idx < len);
        for (idx, setup) in setups.iter().enumerate() {
            self.remote_setup_fields.entry(idx).or_insert_with(|| {
                let name = cx.new(|cx| {
                    let mut i = TextInput::single_line(t!("setups-field-name"), cx);
                    i.set_text(setup.name.to_string(), cx);
                    i
                });
                let host = cx.new(|cx| {
                    let mut i = TextInput::single_line("me@example.com", cx);
                    i.set_text(setup.launch.host.clone().unwrap_or_default(), cx);
                    i
                });
                let agent_dir = cx.new(|cx| {
                    let mut i = TextInput::single_line("~/.pi/agent", cx);
                    if let Some(p) = &setup.launch.agent_dir {
                        i.set_text(p.display().to_string(), cx);
                    }
                    i
                });
                let executable = cx.new(|cx| {
                    let mut i = TextInput::single_line(t!("remote-field-pi-placeholder"), cx);
                    if let Some(p) = &setup.launch.executable {
                        i.set_text(p.display().to_string(), cx);
                    }
                    i
                });
                RemoteSetupInputs {
                    name,
                    host,
                    agent_dir,
                    executable,
                }
            });
        }
    }

    pub fn commit_remote_setup_fields(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(fields) = self.remote_setup_fields.get(&index) else {
            return;
        };
        let name = fields.name.read(cx).text().to_string();
        let host = fields.host.read(cx).text().to_string();
        let agent_dir = fields.agent_dir.read(cx).text().to_string();
        let executable = fields.executable.read(cx).text().to_string();
        let settings = Settings::get(cx).clone();
        match tabs::remote_setups_section::apply_remote_setup_edit_at(
            &settings.remote_setups,
            &settings.pi_setups,
            index,
            tabs::remote_setups_section::RemoteSetupPatch {
                name: &name,
                host: &host,
                agent_dir: &agent_dir,
                executable: &executable,
            },
        ) {
            Ok(updated) => {
                crate::settings::set(
                    cx,
                    "remote_setups",
                    crate::setups::remote_to_json(&updated),
                );
                self.notice = None;
            }
            Err(err) => {
                self.notice = Some((err, Color::Warning));
                cx.notify();
            }
        }
    }

    pub fn add_remote_setup(&mut self, cx: &mut Context<Self>) {
        let host = self.new_remote_host.read(cx).text().trim().to_string();
        if !crate::setups::is_host(&host) {
            self.notice = Some((t!("settings-remote-invalid-host"), Color::Warning));
            cx.notify();
            return;
        }
        let settings = Settings::get(cx).clone();
        let name = (1..)
            .map(|n| match n {
                1 => host.clone(),
                _ => format!("{host} {n}"),
            })
            .find(|candidate| {
                !settings
                    .all_setups()
                    .any(|s| s.name.eq_ignore_ascii_case(candidate))
            })
            .unwrap_or_else(|| host.clone());
        let mut updated = settings.remote_setups.clone();
        let mut setup = crate::setups::PiSetup {
            name: name.into(),
            ..crate::setups::PiSetup::default()
        };
        setup.launch.host = Some(host);
        updated.push(setup);
        crate::settings::set(cx, "remote_setups", crate::setups::remote_to_json(&updated));
        self.new_remote_host.update(cx, |i, cx| i.clear(cx));
        self.notice = None;
        cx.notify();
    }

    pub fn select_tab(
        &mut self,
        tab: SettingsTab,
        focus_key: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.active_tab = tab;
        self.notice = None;
        if tab == SettingsTab::Plugins {
            match focus_key.as_deref() {
                Some("plugins-native") => {
                    self.plugin_track = tabs::plugins::PluginTrack::PiNativePlugins;
                }
                Some("plugins-packages") => {
                    self.plugin_track = tabs::plugins::PluginTrack::PiJsPackages;
                }
                Some("plugins-app") => {
                    self.plugin_track = tabs::plugins::PluginTrack::AppPlugins;
                }
                _ => {}
            }
        }
        if let Some(key) = focus_key {
            self.pulse_highlight(key, cx);
        } else {
            self.highlight_section = None;
        }
        self.refresh_tab_data(cx);
        cx.notify();
    }

    pub fn pulse_highlight(&mut self, key: SharedString, cx: &mut Context<Self>) {
        self.highlight_section = Some(key.clone());
        self._highlight_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.highlight_section.as_ref() == Some(&key) {
                    this.highlight_section = None;
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    pub fn open_file_preview(
        &mut self,
        title: impl Into<SharedString>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modal = FilePreviewModal::open(title, path, cx);
        let focus = modal.view.read(cx).focus_handle(cx);
        self.preview_modal = Some(modal);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn close_file_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_modal.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub fn selected_launch(&self, cx: &App) -> Launch {
        Settings::get(cx).launch(&self.selected_setup)
    }

    pub fn selected_agent_dir(&self, cx: &App) -> Option<PathBuf> {
        crate::pi_config::resolve_agent_dir(&self.selected_launch(cx))
    }

    pub fn is_section_highlighted(&self, key: &str) -> bool {
        self.highlight_section
            .as_deref()
            .is_some_and(|active| active == key)
    }

    fn tab_uses_local_pi_config(tab: SettingsTab) -> bool {
        matches!(
            tab,
            SettingsTab::Composer
                | SettingsTab::Features
                | SettingsTab::Mcp
                | SettingsTab::Skills
                | SettingsTab::Permissions
                | SettingsTab::Sessions
                | SettingsTab::UsageBudget
                | SettingsTab::Git
                | SettingsTab::Projects
        )
    }

    fn persist_bounds(&self, window: &Window, cx: &mut App) {
        let size = window.window_bounds().get_bounds().size;
        AppBridge::save_window_state(f32::from(size.width), f32::from(size.height), self.active_tab, cx);
    }

    fn close_window(&mut self, _: &CloseSettingsWindow, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_mcp_oauth(cx);
        self.persist_bounds(window, cx);
        AppBridge::dispatch(crate::app_bridge::HubCommand::FocusMainWindow, cx);
        window.remove_window();
    }

    fn focus_search(&mut self, _: &FocusSettingsSearch, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = &self.preview_modal {
            modal.view.update(cx, |view, cx| view.trigger_find(window, cx));
            return;
        }
        let focus = self.search_input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_preview_action(
        &mut self,
        _: &ClosePreviewModal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preview_modal.is_some() {
            self.close_file_preview(window, cx);
        } else if self
            .budget_sync_modal
            .as_ref()
            .is_some_and(|modal| !modal.running)
        {
            self.budget_sync_modal = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else if self.budget_rule_editor.is_some() {
            self.budget_rule_editor = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else if self.mcp_editor.is_some() {
            self.mcp_editor = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else if self.new_skill_editor.is_some() {
            self.new_skill_editor = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else if self.custom_provider_editor.is_some() {
            self.custom_provider_editor = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        } else if self.shortcuts_editing_id.is_some() {
            self.shortcuts_editing_id = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub fn begin_shortcut_edit(
        &mut self,
        id: &'static str,
        current_binding: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shortcuts_editing_id = Some(id);
        let text = current_binding.to_string();
        self.shortcuts_edit_input.update(cx, |input, cx| {
            input.set_text(text, cx);
        });
        let fh = self.shortcuts_edit_input.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        cx.notify();
    }

    pub fn cancel_shortcut_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shortcuts_editing_id = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn save_shortcut_edit(
        &mut self,
        id: &'static str,
        default_binding: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.shortcuts_edit_input.read(cx).text().to_string();
        let normalized = match crate::keys::normalize_binding_input(&raw) {
            Ok(v) => v,
            Err(err) => {
                self.notice = Some((err.message(), Color::Error));
                cx.notify();
                return;
            }
        };
        let mut overrides = Settings::get(cx).keybindings.clone();
        let canonical_default = crate::keys::normalize_binding_input(default_binding)
            .unwrap_or_else(|_| default_binding.to_string());
        if normalized == canonical_default {
            overrides.remove(id);
        } else {
            overrides.insert(id.to_string(), normalized);
        }
        let value = serde_json::to_value(&overrides).unwrap_or_else(|_| serde_json::json!({}));
        crate::settings::set(cx, "keybindings", value);
        self.shortcuts_editing_id = None;
        self.notice = Some((t!("settings-shortcuts-saved-notice"), Color::Success));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub fn reset_shortcut_binding(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut overrides = Settings::get(cx).keybindings.clone();
        if overrides.remove(id).is_none() {
            return;
        }
        let value = serde_json::to_value(&overrides).unwrap_or_else(|_| serde_json::json!({}));
        crate::settings::set(cx, "keybindings", value);
        if self.shortcuts_editing_id == Some(id) {
            self.shortcuts_editing_id = None;
        }
        self.notice = Some((t!("settings-shortcuts-reset-notice"), Color::Success));
        cx.notify();
    }

    pub fn reset_all_shortcut_bindings(&mut self, cx: &mut Context<Self>) {
        if Settings::get(cx).keybindings.is_empty() {
            return;
        }
        crate::settings::set(cx, "keybindings", serde_json::json!({}));
        self.shortcuts_editing_id = None;
        self.notice = Some((t!("settings-shortcuts-reset-all-notice"), Color::Success));
        cx.notify();
    }

    fn render_title_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let meta = tab_meta(self.active_tab);
        let settings = Settings::get(cx);
        let local_setups = settings.pi_setups.clone();
        let show_setup_switcher = Self::tab_uses_local_pi_config(self.active_tab)
            || matches!(self.active_tab, SettingsTab::PiSetups | SettingsTab::Plugins);

        let setup_chips = show_setup_switcher.then(|| {
            let mut options: Vec<(SetupKey, String)> =
                vec![(None, t!("settings-setup-default"))];
            for setup in &local_setups {
                options.push((Some(setup.name.clone()), setup.name.to_string()));
            }
            h_flex()
                .gap(px(4.))
                .items_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(options.into_iter().map(|(key, label)| {
                    let active = self.selected_setup == key;
                    let id = match &key {
                        None => "setup-pill-default".to_string(),
                        Some(name) => format!("setup-pill-{name}"),
                    };
                    Button::new(ElementId::Name(id.into()), label)
                        .size(ButtonSize::Compact)
                        .style(if active {
                            ButtonStyle::Tinted(TintColor::Accent)
                        } else {
                            ButtonStyle::Subtle
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel_mcp_oauth(cx);
                            this.selected_setup = key.clone();
                            this.refresh_tab_data(cx);
                            cx.notify();
                        }))
                }))
        });

        let window_controls = (!cfg!(target_os = "macos")).then(|| {
            let is_maximized = window.is_maximized();
            h_flex()
                .gap(px(2.))
                .items_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    IconButton::new("settings-win-min", IconName::Dash)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    IconButton::new("settings-win-max", IconName::Maximize)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text(if is_maximized {
                            t!("settings-window-restore")
                        } else {
                            t!("settings-window-maximize")
                        }))
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    IconButton::new("settings-win-close", IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.persist_bounds(window, cx);
                            AppBridge::dispatch(
                                crate::app_bridge::HubCommand::FocusMainWindow,
                                cx,
                            );
                            window.remove_window();
                        })),
                )
        });

        h_flex()
            .id("settings-title-bar")
            .flex_none()
            .w_full()
            .h(ui_px(TITLE_BAR_HEIGHT, cx))
            .bg(colors.title_bar_background)
            .border_b_1()
            .border_color(colors.border_variant)
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.zoom_window();
                } else {
                    crate::platform::start_window_drag(window);
                }
            })
            .child(
                h_flex()
                    .w(px(SIDEBAR_WIDTH))
                    .h_full()
                    .pl(px(if cfg!(target_os = "macos") {
                        TRAFFIC_LIGHT_PADDING
                    } else {
                        12.
                    }))
                    .pr(px(10.))
                    .border_r_1()
                    .border_color(colors.border_variant)
                    .items_center()
                    .child(
                        Label::new(t!("settings-title"))
                            .size(LabelSize::Small)
                            .weight(FontWeight::SEMIBOLD),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .px(px(16.))
                    .gap(px(10.))
                    .items_center()
                    .child(
                        Icon::new(meta.icon)
                            .size(IconSize::Small)
                            .color(Color::Accent),
                    )
                    .child(
                        Label::new((meta.title)())
                            .size(LabelSize::Small)
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .child(div().flex_1())
                    .children(setup_chips)
                    .children(window_controls),
            )
            .into_any_element()
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let query = self.search_input.read(cx).text().trim().to_string();
        let searching = !query.is_empty();

        let body: AnyElement = if searching {
            let hits = search_settings(&query);
            if hits.is_empty() {
                div()
                    .px(px(12.))
                    .py(px(16.))
                    .child(
                        Label::new(t!("settings-search-no-results"))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap(px(2.))
                    .children(hits.into_iter().map(|entry| {
                        let tab = entry.tab;
                        let section_key = entry.section_key;
                        let meta = tab_meta(tab);
                        v_flex()
                            .id(ElementId::Name(
                                format!("search-hit-{}-{section_key}", tab.slug()).into(),
                            ))
                            .w_full()
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.ghost_element_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.search_input.update(cx, |input, cx| input.clear(cx));
                                this.select_tab(tab, Some(section_key.into()), cx);
                                this.persist_bounds(window, cx);
                            }))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .child(
                                        Icon::new(meta.icon)
                                            .size(IconSize::XSmall)
                                            .color(Color::Accent),
                                    )
                                    .child(
                                        Label::new((entry.title)())
                                            .size(LabelSize::Small)
                                            .weight(FontWeight::MEDIUM)
                                            .truncate(),
                                    ),
                            )
                            .child(
                                Label::new(format!("{} · {}", (meta.title)(), (entry.description)()))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .truncate(),
                            )
                    }))
                    .into_any_element()
            }
        } else {
            let mut groups = v_flex().w_full().gap(px(12.));
            for group in SettingsGroup::ALL {
                let items = all_tabs().iter().filter(|meta| meta.group == group).map(|meta| {
                    let tab = meta.tab;
                    let active = self.active_tab == tab;
                    h_flex()
                        .id(ElementId::Name(format!("settings-nav-{}", tab.slug()).into()))
                        .w_full()
                        .h(ui_px(30., cx))
                        .px(px(10.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(active, |this| this.bg(colors.element_selected))
                        .when(!active, |this| {
                            this.hover(|style| style.bg(colors.ghost_element_hover))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_tab(tab, None, cx);
                            this.persist_bounds(window, cx);
                        }))
                        .child(
                            Icon::new(meta.icon)
                                .size(IconSize::Small)
                                .color(if active { Color::Accent } else { Color::Muted }),
                        )
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new((meta.title)())
                                    .size(LabelSize::Small)
                                    .weight(if active {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .truncate(),
                            ),
                        )
                });
                groups = groups.child(
                    v_flex()
                        .w_full()
                        .gap(px(2.))
                        .child(
                            div().px(px(10.)).pb(px(2.)).child(
                                Label::new(group.label())
                                    .size(LabelSize::XSmall)
                                    .weight(FontWeight::SEMIBOLD)
                                    .color(Color::Placeholder),
                            ),
                        )
                        .children(items),
                );
            }
            groups.into_any_element()
        };

        v_flex()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .bg(colors.panel_background)
            .border_r_1()
            .border_color(colors.border_variant)
            .child(
                div().flex_none().p(px(10.)).child(
                    h_flex()
                        .w_full()
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.editor_background)
                        .child(
                            Icon::new(IconName::Search)
                                .size(IconSize::XSmall)
                                .color(Color::Muted),
                        )
                        .child(div().flex_1().min_w(px(0.)).child(self.search_input.clone()))
                        .when(searching, |this| {
                            this.child(
                                IconButton::new("settings-search-clear", IconName::Close)
                                    .size(ButtonSize::Compact)
                                    .icon_size(IconSize::XSmall)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.search_input.update(cx, |input, cx| input.clear(cx));
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("settings-sidebar-scroll")
                            .track_scroll(&self.sidebar_scroll)
                            .size_full()
                            .overflow_y_scroll()
                            .px(px(8.))
                            .pb(px(14.))
                            .child(body),
                    )
                    .child(Scrollbar::new(
                        "settings-sidebar-scrollbar",
                        self.sidebar_scroll.clone(),
                    )),
            )
            .into_any_element()
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        if let Some((_, handle)) = self.mcp_oauth_in_flight.take() {
            handle.cancel();
        }
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let viewport_w = f32::from(window.viewport_size().width);
        let content_width = (viewport_w - SIDEBAR_WIDTH).max(320.);
        let tier = SettingsLayoutTier::from_width(content_width);
        let max_w = max_content_width(self.active_tab);

        let remote_host = self
            .runtime
            .read(cx)
            .active_workspace
            .as_deref()
            .and_then(crate::remote_path::host)
            .map(str::to_string);
        let remote_banner = tab_shows_remote_fallback_banner(self.active_tab, self.plugin_track)
            .then_some(remote_host)
            .flatten()
            .map(|host| {
                let entity = cx.entity().downgrade();
                settings_remote_fallback_banner(
                    &host,
                    move |window, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            this.select_tab(SettingsTab::PiSetups, None, cx);
                            this.persist_bounds(window, cx);
                        });
                    },
                    cx,
                )
            });

        let settings_file_error = cx.global::<crate::settings::SettingsFile>().error.clone();
        let error_banner = settings_file_error.map(|error| {
            gpuicn::alert::Alert::new("settings-window-file-error")
                .variant(gpuicn::alert::AlertVariant::Destructive)
                .description(t!("settings-file-unreadable", error = error))
        });

        let notice_banner = self.notice.clone().map(|(text, color)| {
            h_flex()
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(Label::new(text).size(LabelSize::Small).color(color)),
                )
                .child(
                    IconButton::new("settings-notice-close", IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.notice = None;
                            cx.notify();
                        })),
                )
        });

        let reload_banner = self.needs_reload_banner.then(|| {
            components::settings_reload_banner(
                "settings-window-reload-banner",
                t!("settings-reload-after-change"),
                cx,
            )
        });

        let tab_body = tabs::render_tab(self, self.active_tab, tier, window, cx);
        let has_local_project = self.active_local_project(cx).is_some();
        let mcp_modal = self
            .mcp_editor
            .as_ref()
            .map(|editor| tabs::mcp::render_editor_modal(editor, has_local_project, cx));
        let skill_modal = self
            .new_skill_editor
            .as_ref()
            .map(|editor| tabs::skills::render_new_skill_modal(editor, has_local_project, cx));
        let custom_provider_modal = self
            .custom_provider_editor
            .as_ref()
            .map(|editor| tabs::providers::render_custom_provider_modal(editor, cx));
        let budget_rule_modal = self
            .budget_rule_editor
            .as_ref()
            .map(|editor| tabs::usage_budget::render_rule_editor_modal(editor, cx));
        let budget_sync_modal = self
            .budget_sync_modal
            .as_ref()
            .map(|modal| tabs::usage_budget::render_sync_modal(modal, cx));
        let preview_overlay = self.preview_modal.as_ref().map(|modal| {
            render_file_preview_modal(
                modal,
                |this, window, cx| this.close_file_preview(window, cx),
                cx,
            )
        });

        let shell = v_flex()
            .id("settings-window-root")
            .key_context(SETTINGS_WINDOW_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close_window))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::close_preview_action))
            .relative()
            .size_full()
            .bg(colors.editor_background)
            .text_color(colors.text)
            .font_family(Settings::get(cx).ui_font_family.clone())
            .child(self.render_title_bar(window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .child(
                                div()
                                    .id("settings-content-scroll")
                                    .track_scroll(&self.content_scroll)
                                    .size_full()
                                    .overflow_y_scroll()
                                    .child(
                                        div().w_full().flex().justify_center().px(px(24.)).py(px(20.)).child(
                                            v_flex()
                                                .w_full()
                                                .max_w(px(max_w))
                                                .gap(px(16.))
                                                .children(error_banner)
                                                .children(remote_banner)
                                                .children(reload_banner)
                                                .children(notice_banner)
                                                .child(tab_body),
                                        ),
                                    ),
                            )
                            .child(Scrollbar::new(
                                "settings-content-scrollbar",
                                self.content_scroll.clone(),
                            )),
                    ),
            )
            .children(mcp_modal)
            .children(skill_modal)
            .children(custom_provider_modal)
            .children(budget_rule_modal)
            .children(budget_sync_modal)
            .children(preview_overlay);

        crate::window_frame::decorate(shell, window, cx)
    }
}

/// Generation-guarded slot for asynchronous background `pi_config` loads/writes.
#[derive(Debug)]
pub struct ConfigLoadSlot<T> {
    pub generation: u64,
    pub dir: Option<PathBuf>,
    pub value: Option<Result<T, String>>,
}

impl<T> Default for ConfigLoadSlot<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            dir: None,
            value: None,
        }
    }
}

impl<T> ConfigLoadSlot<T> {
    pub fn begin(&mut self, dir: Option<PathBuf>) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.dir = dir;
        self.generation
    }

    pub fn finish(&mut self, generation: u64, dir: Option<PathBuf>, result: Result<T, String>) -> bool {
        if generation != self.generation || self.dir != dir {
            return false;
        }
        self.value = Some(result);
        true
    }
}

#[derive(Debug, Default)]
pub struct MutationTracker {
    in_flight: usize,
}

impl MutationTracker {
    pub fn begin(&mut self) {
        self.in_flight = self.in_flight.saturating_add(1);
    }

    pub fn finish(&mut self) -> bool {
        self.in_flight = self.in_flight.saturating_sub(1);
        self.in_flight == 0
    }
}

pub fn tab_shows_remote_fallback_banner(
    tab: SettingsTab,
    plugin_track: tabs::plugins::PluginTrack,
) -> bool {
    SettingsWindow::tab_uses_local_pi_config(tab)
        || (tab == SettingsTab::Plugins && plugin_track != tabs::plugins::PluginTrack::AppPlugins)
}

pub fn resolve_focused_subrepo(
    focused: Option<&std::path::Path>,
    project_root: &std::path::Path,
) -> Option<PathBuf> {
    focused
        .filter(|path| path.starts_with(project_root))
        .map(std::path::Path::to_path_buf)
}

#[derive(Debug, Default)]
pub struct PendingColorEdits {
    entries: HashMap<(bool, &'static str), u32>,
}

impl PendingColorEdits {
    pub fn record(&mut self, dark: bool, key: &'static str, rgb: u32) {
        self.entries.insert((dark, key), rgb);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn has_key(&self, dark: bool, key: &'static str) -> bool {
        self.entries.contains_key(&(dark, key))
    }

    pub fn drain_into(&mut self, overrides: &mut crate::ui::theme::ThemeOverrides) -> bool {
        if self.entries.is_empty() {
            return false;
        }
        for ((dark, key), rgb) in self.entries.drain() {
            overrides.track_mut(dark).set(key, Some(rgb));
        }
        true
    }
}

pub fn should_overwrite_hex_input(
    current_text: &str,
    expected_rgb: u32,
    has_pending: bool,
    force: bool,
) -> bool {
    if force {
        return true;
    }
    if has_pending {
        return false;
    }
    let trimmed = current_text.trim();
    if !trimmed.is_empty() && crate::ui::theme::parse_hex_rgb(trimmed).is_none() {
        // User is mid-typing a partial hex value (e.g. "#3b"): never clobber!
        return false;
    }
    crate::ui::theme::parse_hex_rgb(trimmed) != Some(expected_rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_config_generation_guard_drops_stale_results() {
        let mut slot = ConfigLoadSlot::<String>::default();
        let g1 = slot.begin(Some(PathBuf::from("/a")));
        let g2 = slot.begin(Some(PathBuf::from("/b")));
        assert!(g2 > g1);
        assert!(!slot.finish(g1, Some(PathBuf::from("/a")), Ok("stale".into())));
        assert!(slot.value.is_none());
        assert!(slot.finish(g2, Some(PathBuf::from("/b")), Ok("fresh".into())));
        assert_eq!(slot.value.as_ref().and_then(|r| r.as_ref().ok()).map(String::as_str), Some("fresh"));
    }

    #[test]
    fn mutation_tracker_waits_for_all_overlapping_writes_before_reloading() {
        let mut tracker = MutationTracker::default();
        tracker.begin();
        tracker.begin();
        assert!(!tracker.finish(), "must not reload while second mutation is still in flight");
        assert!(tracker.finish(), "must reload once final overlapping mutation finishes");
    }

    #[test]
    fn plugins_pi_tracks_show_remote_fallback_banner_while_app_plugins_does_not() {
        assert!(!tab_shows_remote_fallback_banner(
            SettingsTab::Plugins,
            tabs::plugins::PluginTrack::AppPlugins
        ));
        assert!(tab_shows_remote_fallback_banner(
            SettingsTab::Plugins,
            tabs::plugins::PluginTrack::PiNativePlugins
        ));
        assert!(tab_shows_remote_fallback_banner(
            SettingsTab::Plugins,
            tabs::plugins::PluginTrack::PiJsPackages
        ));
        assert!(tab_shows_remote_fallback_banner(
            SettingsTab::Features,
            tabs::plugins::PluginTrack::AppPlugins
        ));
        assert!(!tab_shows_remote_fallback_banner(
            SettingsTab::General,
            tabs::plugins::PluginTrack::AppPlugins
        ));
    }

    #[test]
    fn resolve_focused_subrepo_clears_stale_path_outside_project_root() {
        let proj_a = PathBuf::from("/tmp/proj-a");
        let sub_a = PathBuf::from("/tmp/proj-a/packages/web");
        let proj_b = PathBuf::from("/tmp/proj-b");
        assert_eq!(
            resolve_focused_subrepo(Some(&sub_a), &proj_a),
            Some(sub_a.clone())
        );
        assert_eq!(resolve_focused_subrepo(Some(&sub_a), &proj_b), None);
    }

    #[test]
    fn pending_color_edits_accumulate_multi_field_updates_and_preserve_partial_typing() {
        let mut pending = PendingColorEdits::default();
        pending.record(true, "accent", 0x3B9EFF);
        pending.record(true, "background", 0x111213);
        let mut ov = crate::ui::theme::ThemeOverrides::default();
        assert!(pending.drain_into(&mut ov));
        assert_eq!(ov.dark.accent, Some(0x3B9EFF));
        assert_eq!(ov.dark.background, Some(0x111213));

        // Partial typing "#3b" must NOT be clobbered on non-forced sync
        assert!(!should_overwrite_hex_input("#3b", 0x007AFF, false, false));
        // Unflushed pending key must NOT be clobbered on non-forced sync
        assert!(!should_overwrite_hex_input("#111213", 0x171717, true, false));
        // Forced sync (Reset / Track switch) MUST overwrite
        assert!(should_overwrite_hex_input("#3b", 0x007AFF, false, true));
    }
}
