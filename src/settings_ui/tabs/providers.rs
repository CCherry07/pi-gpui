//! Providers tab: standalone `ProviderAuthController` GPUI entity usable in
//! `SettingsWindow` for both local and SSH remote setups.
//!
//! All credential operations go strictly through `pi auth` CLI / PTY flows:
//! we NEVER read, parse, preview, or write `auth.json` directly.

use futures::StreamExt as _;
use gpui::{
    AnyElement, Context, ElementId, Entity, Focusable as _, FontWeight, Render, SharedString,
    Subscription, Task, Window, div, prelude::*, px,
};

use crate::app_bridge::{AppBridge, HubCommand, RuntimeRegistry, SetupInstallSnapshot};
use crate::pi::Installation;
use crate::pi_auth::{self, AuthState, LoginEvent, LoginProcess, ProviderStatus, Transcript};
use crate::settings::Settings;
use crate::setups::SetupKey;
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::settings_section;
use crate::text_input::TextInput;
use crate::ui::prelude::*;

pub const LOGIN_CONTEXT: &str = "ProviderLogin";
/// Providers shown before the filter narrows them down.
const SHOWN_PROVIDERS: usize = 24;

/// Allowed repair operations for an invalid or broken provider credential.
/// Strictly CLI-driven or Reveal-only: never direct JSON editing of `auth.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderRepairAction {
    /// Runs `pi auth logout <provider>` followed by `pi auth login <provider>`.
    CliLogoutThenLogin { provider: String },
    /// Reveals `<agent_dir>/auth.json` in the system file manager for manual inspection.
    RevealAuthJson,
}

/// Returns the repair actions offered for a provider status.
pub fn repair_actions_for(status: &ProviderStatus) -> Vec<ProviderRepairAction> {
    match status.state {
        AuthState::Invalid => vec![
            ProviderRepairAction::CliLogoutThenLogin {
                provider: status.id.clone(),
            },
            ProviderRepairAction::RevealAuthJson,
        ],
        AuthState::Ready(_) | AuthState::NotReady => Vec::new(),
    }
}

/// Whether an error returned by `pi auth` likely points to a malformed `auth.json`.
pub fn error_suggests_auth_json_issue(error: &str) -> bool {
    let lower = error.to_lowercase();
    lower.contains("auth.json")
        || lower.contains("json")
        || lower.contains("parse")
        || lower.contains("corrupt")
        || lower.contains("invalid")
}

struct ActiveLogin {
    provider: String,
    api_key: bool,
    process: Option<LoginProcess>,
    transcript: Transcript,
    input: Entity<TextInput>,
    question: Option<String>,
    secret: bool,
    exit: Option<Option<i32>>,
    cancelled: bool,
    _task: Task<()>,
}

/// Standalone provider authentication controller backing the `Providers` tab.
pub struct ProviderAuthController {
    setup: SetupKey,
    runtime: Entity<RuntimeRegistry>,
    list: Option<Result<Vec<ProviderStatus>, String>>,
    filter: Entity<TextInput>,
    login: Option<ActiveLogin>,
    logging_out: Option<String>,
    repairing: Option<String>,
    message: Option<(String, Color)>,
    last_ready_fingerprint: Option<String>,
    _list_task: Task<()>,
    _logout_task: Task<()>,
    _repair_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl ProviderAuthController {
    pub fn setup(&self) -> &SetupKey {
        &self.setup
    }

    pub fn new(
        initial_setup: SetupKey,
        runtime: Entity<RuntimeRegistry>,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| TextInput::single_line(t!("login-filter-placeholder"), cx));
        let subscriptions = vec![
            cx.observe(&filter, |_, _, cx| cx.notify()),
            cx.observe(&runtime, |this, _, cx| {
                this.sync_runtime_readiness(cx);
                cx.notify();
            }),
            cx.observe_global::<Settings>(|this, cx| {
                this.validate_setup_exists(cx);
                this.sync_runtime_readiness(cx);
                cx.notify();
            }),
            cx.observe_global::<crate::i18n::UserLanguages>(|this, cx| {
                this.filter.update(cx, |input, cx| {
                    input.set_placeholder(t!("login-filter-placeholder"), cx);
                });
                cx.notify();
            }),
        ];
        let mut controller = Self {
            setup: initial_setup,
            runtime,
            list: None,
            filter,
            login: None,
            logging_out: None,
            repairing: None,
            message: None,
            last_ready_fingerprint: None,
            _list_task: Task::ready(()),
            _logout_task: Task::ready(()),
            _repair_task: Task::ready(()),
            _subscriptions: subscriptions,
        };
        controller.sync_runtime_readiness(cx);
        controller
    }

    fn installation_fingerprint(inst: &Installation) -> String {
        format!(
            "{}|{}|{}|{}",
            inst.executable.display(),
            inst.version,
            inst.launch
                .agent_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            inst.launch.host.as_deref().unwrap_or("")
        )
    }

    fn ready_installation(&self, cx: &gpui::App) -> Option<Installation> {
        let reg = self.runtime.read(cx);
        match reg.setup_snapshot(&self.setup).map(|s| &s.installation) {
            Some(SetupInstallSnapshot::Ready(inst)) => Some(inst.clone()),
            _ => None,
        }
    }

    fn validate_setup_exists(&mut self, cx: &mut Context<Self>) {
        let Some(name) = &self.setup else {
            return;
        };
        let exists = Settings::get(cx)
            .all_setups()
            .any(|s| s.name.as_ref() == name.as_ref());
        if !exists {
            self.setup = None;
            self.login = None;
            self.list = None;
            self.last_ready_fingerprint = None;
        }
    }

    fn sync_runtime_readiness(&mut self, cx: &mut Context<Self>) {
        if let Some(inst) = self.ready_installation(cx) {
            let fp = Self::installation_fingerprint(&inst);
            if self.last_ready_fingerprint.as_deref() != Some(&fp) {
                self.last_ready_fingerprint = Some(fp);
                self.refresh(cx);
            }
        } else if self.list.is_none() {
            self.last_ready_fingerprint = None;
        }
    }

    pub fn select_setup(&mut self, key: SetupKey, cx: &mut Context<Self>) {
        if self.setup == key {
            return;
        }
        self.setup = key;
        self.login = None;
        self.logging_out = None;
        self.repairing = None;
        self.message = None;
        self.list = None;
        self.last_ready_fingerprint = None;
        self.refresh(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(installation) = self.ready_installation(cx) else {
            self.list = Some(Err(t!("login-pi-is-not-ready-yet")));
            cx.notify();
            return;
        };
        self.last_ready_fingerprint = Some(Self::installation_fingerprint(&installation));
        self.list = None;
        let task = cx.background_spawn(async move { pi_auth::providers(&installation) });
        self._list_task = cx.spawn(async move |this, cx| {
            let list = task.await;
            let _ = this.update(cx, |this, cx| {
                this.list = Some(list);
                cx.notify();
            });
        });
        cx.notify();
    }

    pub fn consume_pending_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_pending = {
            let reg = self.runtime.read(cx);
            reg.pending_login_setup.is_some() || reg.pending_login_provider.is_some()
        };
        if !has_pending {
            return;
        }
        let (pending_setup, pending_provider) = self.runtime.update(cx, |reg, _| {
            (
                reg.pending_login_setup.take(),
                reg.pending_login_provider.take(),
            )
        });
        if let Some(key) = pending_setup {
            self.select_setup(key, cx);
        }
        if let Some(provider) = pending_provider {
            self.start_login(provider, false, window, cx);
        } else {
            window.focus(&self.filter.read(cx).focus_handle(cx), cx);
        }
    }

    pub fn start_login(
        &mut self,
        provider: String,
        api_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(installation) = self.ready_installation(cx) else {
            self.message = Some((t!("login-pi-is-not-ready-yet"), Color::Warning));
            cx.notify();
            return;
        };
        self.message = None;
        let input = cx.new(|cx| TextInput::single_line(t!("login-your-answer"), cx));
        let mut login = ActiveLogin {
            provider: provider.clone(),
            api_key,
            process: None,
            transcript: Transcript::default(),
            input,
            question: None,
            secret: false,
            exit: None,
            cancelled: false,
            _task: Task::ready(()),
        };
        match LoginProcess::start(&installation, &provider, api_key) {
            Ok((process, mut events)) => {
                login.process = Some(process);
                login._task = cx.spawn_in(window, async move |this, cx| {
                    while let Some(event) = events.next().await {
                        let alive = this
                            .update_in(cx, |this, window, cx| {
                                this.on_login_event(event, window, cx)
                            })
                            .is_ok();
                        if !alive {
                            return;
                        }
                    }
                });
            }
            Err(error) => {
                login
                    .transcript
                    .lines
                    .push(t!("login-could-not-start-pi", error = error));
                login.exit = Some(None);
            }
        }
        self.login = Some(login);
        cx.notify();
    }

    fn on_login_event(&mut self, event: LoginEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(login) = self.login.as_mut() else {
            return;
        };
        match event {
            LoginEvent::Output(bytes) => {
                login.transcript.feed(&bytes);
                let question = login.transcript.question().map(str::to_string);
                if question != login.question {
                    login.secret = question.as_deref().is_some_and(pi_auth::is_secret_question);
                    let secret = login.secret;
                    login.input.update(cx, |input, cx| {
                        input.clear(cx);
                        input.set_masked(secret, cx);
                    });
                    if question.is_some() {
                        window.focus(&login.input.read(cx).focus_handle(cx), cx);
                    }
                    login.question = question;
                }
            }
            LoginEvent::Exited(code) => {
                login.exit = Some(code);
                login.process = None;
                login.question = None;
                if !login.transcript.current.trim().is_empty() {
                    let line = std::mem::take(&mut login.transcript.current);
                    login.transcript.lines.push(line);
                }
                let provider = login.provider.clone();
                if code == Some(0) {
                    self.message = Some((t!("login-done-reloaded", provider = provider), Color::Success));
                    AppBridge::dispatch(HubCommand::ReloadSetupSessions(self.setup.clone()), cx);
                    self.refresh(cx);
                }
            }
        }
        cx.notify();
    }

    fn submit_login_answer(&mut self, cx: &mut Context<Self>) {
        let Some(login) = self.login.as_mut() else {
            return;
        };
        let Some(process) = &mut login.process else {
            return;
        };
        if login.question.is_none() {
            return;
        }
        let answer = login.input.read(cx).text().to_string();
        if let Err(error) = process.answer(&answer) {
            login
                .transcript
                .lines
                .push(t!("login-could-not-answer-pi", error = error));
        } else {
            login.transcript.answered(&answer, login.secret);
        }
        login.question = None;
        login.input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn cancel_login(&mut self, cx: &mut Context<Self>) {
        match self.login.as_mut() {
            Some(ActiveLogin {
                process: Some(process),
                cancelled,
                ..
            }) => {
                process.cancel();
                *cancelled = true;
            }
            _ => self.login = None,
        }
        cx.notify();
    }

    fn logout(&mut self, provider: String, cx: &mut Context<Self>) {
        let Some(installation) = self.ready_installation(cx) else {
            return;
        };
        self.logging_out = Some(provider.clone());
        self.message = None;
        if self.login.as_ref().is_some_and(|login| login.process.is_none()) {
            self.login = None;
        }
        let task = cx.background_spawn({
            let provider = provider.clone();
            async move { pi_auth::logout(&installation, &provider) }
        });
        self._logout_task = cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.logging_out = None;
                this.message = Some(match result {
                    Ok(()) => (t!("login-logged-out", provider = provider), Color::Muted),
                    Err(error) => (error, Color::Error),
                });
                this.refresh(cx);
            });
        });
        cx.notify();
    }

    /// CLI-only repair: runs `pi auth logout <provider>` then starts `pi auth login <provider>`.
    /// Never reads or writes `auth.json` directly.
    fn repair_provider(&mut self, provider: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(installation) = self.ready_installation(cx) else {
            return;
        };
        self.repairing = Some(provider.clone());
        self.message = None;
        let logout_task = cx.background_spawn({
            let provider = provider.clone();
            async move { pi_auth::logout(&installation, &provider) }
        });
        self._repair_task = cx.spawn_in(window, async move |this, cx| {
            let _ = logout_task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.repairing = None;
                this.start_login(provider, false, window, cx);
            });
        });
        cx.notify();
    }

    fn local_auth_json_path(&self, cx: &gpui::App) -> Option<std::path::PathBuf> {
        let launch = Settings::get(cx).launch(&self.setup);
        if launch.host.is_some() {
            return None;
        }
        launch.agent_directory().map(|dir| dir.join("auth.json"))
    }

    fn local_models_json_path(&self, cx: &gpui::App) -> Option<std::path::PathBuf> {
        let launch = Settings::get(cx).launch(&self.setup);
        if launch.host.is_some() {
            return None;
        }
        launch.agent_directory().map(|dir| dir.join("models.json"))
    }

    fn render_setup_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let settings = Settings::get(cx);
        let mut entries: Vec<(SetupKey, String, bool)> =
            vec![(None, t!("setups-default"), false)];
        for setup in &settings.pi_setups {
            entries.push((Some(setup.name.clone()), setup.name.to_string(), false));
        }
        for setup in &settings.remote_setups {
            let label = match &setup.launch.host {
                Some(host) => format!("{} ({host})", setup.name),
                None => setup.name.to_string(),
            };
            entries.push((Some(setup.name.clone()), label, true));
        }

        let auth_file = settings
            .launch(&self.setup)
            .agent_directory()
            .map(|dir| crate::sessions::display_path(&dir.join("auth.json")))
            .unwrap_or_else(|| "auth.json".to_string());
        let local_auth_path = self.local_auth_json_path(cx);

        let pills = h_flex().flex_wrap().gap(px(6.)).children(
            entries.into_iter().enumerate().map(|(idx, (key, label, is_remote))| {
                let selected = self.setup == key;
                Button::new(ElementId::Name(format!("providers-setup-{idx}").into()), label)
                    .size(ButtonSize::Compact)
                    .when(is_remote, |btn| btn.icon(IconName::Server))
                    .style(if selected {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_setup(key.clone(), cx);
                    }))
            }),
        );

        let actions_bar = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(t!("login-about", file = auth_file))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                ),
            )
            .when_some(local_auth_path, |this, auth_path| {
                this.child(
                    Button::new("providers-reveal-auth", t!("settings-providers-reveal-auth"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .icon(IconName::FolderOpen)
                        .on_click(move |_, _, _| {
                            crate::platform::reveal_in_file_manager(&auth_path);
                        }),
                )
            })
            .child(
                Button::new("providers-refresh", t!("settings-providers-refresh"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );

        settings_section(
            "providers-setup-section",
            t!("setups-providers-of"),
            Some(t!("settings-providers-setup-about")),
            false,
            vec![
                v_flex()
                    .w_full()
                    .gap(px(10.))
                    .child(pills)
                    .child(
                        div()
                            .w_full()
                            .pt(px(8.))
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .child(actions_bar),
                    )
                    .into_any_element(),
            ],
            cx,
        )
    }

    fn render_login(&self, login: &ActiveLogin, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let running = login.process.is_some();
        let (status, color): (SharedString, Color) = match login.exit {
            None => (
                t!("login-logging-in-to", provider = login.provider).into(),
                Color::Default,
            ),
            Some(Some(0)) => (
                t!("login-logged-in-to", provider = login.provider).into(),
                Color::Success,
            ),
            Some(_) if login.cancelled => (
                t!("login-cancelled", provider = login.provider).into(),
                Color::Muted,
            ),
            Some(_) => (
                t!("login-did-not-finish", provider = login.provider).into(),
                Color::Error,
            ),
        };
        let lines: Vec<AnyElement> = login
            .transcript
            .lines
            .iter()
            .chain(
                (login.question.is_none() && !login.transcript.current.trim().is_empty())
                    .then_some(&login.transcript.current),
            )
            .filter(|line| !line.trim().is_empty())
            .enumerate()
            .map(|(index, line)| {
                let text = line.trim();
                if text.starts_with("https://") || text.starts_with("http://") {
                    let url = text.to_string();
                    div()
                        .id(ElementId::Name(format!("login-url:{index}").into()))
                        .cursor_pointer()
                        .text_color(colors.text_accent)
                        .tooltip(Tooltip::text(t!("login-open-in-the-browser")))
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .child(
                            Label::new(text.to_string())
                                .size(LabelSize::Small)
                                .truncate(),
                        )
                        .into_any_element()
                } else {
                    Label::new(text.to_string())
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .into_any_element()
                }
            })
            .collect();
        let provider = login.provider.clone();
        let api_key = login.api_key;
        let field = login.question.as_ref().map(|question| {
            v_flex()
                .gap(px(6.))
                .pt(px(6.))
                .child(Label::new(question.clone()).size(LabelSize::Small))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .key_context(LOGIN_CONTEXT)
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_focused)
                                .bg(colors.editor_background)
                                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                                    this.submit_login_answer(cx)
                                }))
                                .child(login.input.clone()),
                        )
                        .child(
                            Button::new("login-answer", t!("login-send"))
                                .style(ButtonStyle::Filled)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.submit_login_answer(cx)),
                                ),
                        ),
                )
        });
        v_flex()
            .gap(px(4.))
            .p(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.elevated_surface_background)
            .child(
                h_flex()
                    .gap(px(8.))
                    .pb(px(4.))
                    .when(running, |this| {
                        this.child(Spinner::new().size(IconSize::XSmall))
                    })
                    .child(
                        div().flex_1().child(
                            Label::new(status)
                                .size(LabelSize::Small)
                                .weight(FontWeight::MEDIUM)
                                .color(color),
                        ),
                    )
                    .when(running && !api_key && !login.secret, |this| {
                        this.child(
                            Button::new("login-api-key", t!("login-use-an-api-key-instead"))
                                .size(ButtonSize::Compact)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(process) =
                                        this.login.as_mut().and_then(|l| l.process.as_mut())
                                    {
                                        process.cancel();
                                    }
                                    this.start_login(provider.clone(), true, window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new(
                            "login-close",
                            if running {
                                t!("login-cancel")
                            } else {
                                t!("login-close")
                            },
                        )
                        .size(ButtonSize::Compact)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_login(cx))),
                    ),
            )
            .children(lines)
            .children(field)
            .into_any_element()
    }

    fn render_provider_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let local_auth_path = self.local_auth_json_path(cx);
        let busy = self
            .login
            .as_ref()
            .is_some_and(|login| login.process.is_some())
            || self.repairing.is_some();

        let body_rows: Vec<AnyElement> = match &self.list {
            None => vec![
                h_flex()
                    .gap(px(8.))
                    .py(px(6.))
                    .child(Spinner::new().size(IconSize::XSmall))
                    .child(
                        LoadingLabel::new(t!("login-asking-pi-about-providers"))
                            .size(LabelSize::Small),
                    )
                    .into_any_element(),
            ],
            Some(Err(error)) => {
                let reveal_btn = (error_suggests_auth_json_issue(error) || local_auth_path.is_some())
                    .then(|| local_auth_path.clone())
                    .flatten()
                    .map(|path| {
                        Button::new(
                            "providers-err-reveal-auth",
                            t!("settings-providers-reveal-auth"),
                        )
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .icon(IconName::FolderOpen)
                        .on_click(move |_, _, _| crate::platform::reveal_in_file_manager(&path))
                    });
                vec![
                    v_flex()
                        .gap(px(8.))
                        .child(
                            Label::new(t!("login-could-not-list-providers", error = error))
                                .size(LabelSize::Small)
                                .color(Color::Error),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    Button::new("providers-err-retry", t!("settings-providers-refresh"))
                                        .size(ButtonSize::Compact)
                                        .style(ButtonStyle::Outlined)
                                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                                )
                                .children(reveal_btn),
                        )
                        .into_any_element(),
                ]
            }
            Some(Ok(list)) => {
                let ready: Vec<&ProviderStatus> = list
                    .iter()
                    .filter(|p| matches!(p.state, AuthState::Ready(_)))
                    .collect();
                let invalid: Vec<&ProviderStatus> = list
                    .iter()
                    .filter(|p| matches!(p.state, AuthState::Invalid))
                    .collect();
                let filter = self.filter.read(cx).text().trim().to_lowercase();
                let available: Vec<&ProviderStatus> = list
                    .iter()
                    .filter(|p| matches!(p.state, AuthState::NotReady))
                    .filter(|p| filter.is_empty() || p.id.to_lowercase().contains(&filter))
                    .collect();
                let shown = if filter.is_empty() {
                    &available[..available.len().min(SHOWN_PROVIDERS)]
                } else {
                    &available[..]
                };

                let mut rows: Vec<AnyElement> = Vec::new();

                // 1. Ready providers
                let mut ready_block = v_flex().w_full().gap(px(4.)).child(
                    Label::new(if ready.is_empty() {
                        t!("login-no-provider-yet")
                    } else {
                        t!("login-ready")
                    })
                    .size(LabelSize::Small)
                    .weight(FontWeight::MEDIUM)
                    .color(Color::Muted),
                );
                for provider in &ready {
                    let how = match &provider.state {
                        AuthState::Ready(kind) if kind == "oauth" => t!("login-how-account"),
                        AuthState::Ready(kind) if kind == "api_key" && provider.stored => {
                            t!("login-how-api-key")
                        }
                        _ if provider.stored => t!("login-how-stored"),
                        _ => t!("login-how-environment"),
                    };
                    let id = provider.id.clone();
                    let logging_out = self.logging_out.as_deref() == Some(provider.id.as_str());
                    ready_block = ready_block.child(
                        h_flex()
                            .gap(px(10.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .child(Indicator::dot(Color::Success))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(Label::new(provider.id.clone()).size(LabelSize::Small)),
                            )
                            .child(
                                Label::new(how)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            )
                            .when(provider.stored, |this| {
                                this.child(if logging_out {
                                    Spinner::new().size(IconSize::XSmall).into_any_element()
                                } else {
                                    Button::new(
                                        ElementId::Name(format!("logout:{id}").into()),
                                        t!("login-log-out"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .disabled(busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.logout(id.clone(), cx)
                                    }))
                                    .into_any_element()
                                })
                            }),
                    );
                }
                rows.push(ready_block.into_any_element());

                // 2. Invalid / Broken credentials (CLI-only repair + Reveal auth.json)
                if !invalid.is_empty() {
                    let mut invalid_block = v_flex().w_full().gap(px(6.)).child(
                        h_flex()
                            .gap(px(6.))
                            .child(
                                Label::new(t!("settings-providers-invalid-title"))
                                    .size(LabelSize::Small)
                                    .weight(FontWeight::MEDIUM)
                                    .color(Color::Warning),
                            )
                            .child(
                                gpuicn::badge::Badge::new(invalid.len().to_string())
                                    .variant(gpuicn::badge::BadgeVariant::Destructive),
                            ),
                    );
                    for provider in &invalid {
                        let actions = repair_actions_for(provider);
                        let is_repairing = self.repairing.as_deref() == Some(provider.id.as_str());
                        let mut controls = h_flex().gap(px(6.)).items_center();
                        for action in actions {
                            match action {
                                ProviderRepairAction::CliLogoutThenLogin { provider: pid } => {
                                    if is_repairing {
                                        controls = controls.child(
                                            Spinner::new().size(IconSize::XSmall),
                                        );
                                    } else {
                                        controls = controls.child(
                                            Button::new(
                                                ElementId::Name(format!("repair:{pid}").into()),
                                                t!("settings-providers-repair"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Tinted(TintColor::Error))
                                            .disabled(busy)
                                            .on_click(cx.listener(
                                                move |this, _, window, cx| {
                                                    this.repair_provider(pid.clone(), window, cx);
                                                },
                                            )),
                                        );
                                    }
                                }
                                ProviderRepairAction::RevealAuthJson => {
                                    if let Some(auth_path) = local_auth_path.clone() {
                                        controls = controls.child(
                                            Button::new(
                                                ElementId::Name(
                                                    format!("reveal-auth:{}", provider.id).into(),
                                                ),
                                                t!("settings-providers-reveal-auth"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(move |_, _, _| {
                                                crate::platform::reveal_in_file_manager(&auth_path);
                                            }),
                                        );
                                    }
                                }
                            }
                        }
                        invalid_block = invalid_block.child(
                            h_flex()
                                .gap(px(10.))
                                .py(px(6.))
                                .border_t_1()
                                .border_color(colors.border_variant)
                                .child(Indicator::dot(Color::Warning))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .child(
                                            Label::new(provider.id.clone()).size(LabelSize::Small),
                                        )
                                        .child(
                                            Label::new(t!("settings-providers-invalid-hint"))
                                                .size(LabelSize::XSmall)
                                                .color(Color::Muted),
                                        ),
                                )
                                .child(controls),
                        );
                    }
                    rows.push(invalid_block.into_any_element());
                }

                // 3. Available providers to connect
                let chips = shown.iter().map(|provider| {
                    let id = provider.id.clone();
                    div()
                        .id(ElementId::Name(format!("login:{id}").into()))
                        .h(ui_px(24., cx))
                        .px(px(9.))
                        .flex()
                        .items_center()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.element_background)
                        .text_size(ui_px(12., cx))
                        .text_color(colors.text)
                        .when(!busy, |this| {
                            this.cursor_pointer()
                                .hover(|style| style.bg(colors.element_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_login(id.clone(), false, window, cx)
                                }))
                        })
                        .when(busy, |this| this.opacity(0.5))
                        .child(provider.id.clone())
                });
                rows.push(
                    v_flex()
                        .w_full()
                        .gap(px(10.))
                        .child(
                            h_flex()
                                .gap(px(12.))
                                .items_center()
                                .child(
                                    div().flex_1().child(
                                        Label::new(t!("login-log-in-to"))
                                            .size(LabelSize::Small)
                                            .color(Color::Muted)
                                            .weight(FontWeight::MEDIUM),
                                    ),
                                )
                                .child(
                                    div()
                                        .w(px(220.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(colors.border)
                                        .bg(colors.editor_background)
                                        .child(self.filter.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .children(chips)
                                .when(shown.len() < available.len(), |this| {
                                    this.child(
                                        Label::new(t!(
                                            "login-more-providers",
                                            count = available.len() - shown.len()
                                        ))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Placeholder),
                                    )
                                })
                                .when(available.is_empty() && !filter.is_empty(), |this| {
                                    this.child(
                                        Label::new(t!("login-no-provider-matches"))
                                            .size(LabelSize::XSmall)
                                            .color(Color::Placeholder),
                                    )
                                }),
                        )
                        .into_any_element(),
                );

                if let Some((message, color)) = &self.message {
                    rows.push(
                        Label::new(message.clone())
                            .size(LabelSize::Small)
                            .color(*color)
                            .into_any_element(),
                    );
                }

                rows
            }
        };

        settings_section(
            "providers-auth",
            t!("settings-model-providers"),
            Some(t!("settings-providers-cli-note")),
            false,
            body_rows,
            cx,
        )
    }
}

impl Render for ProviderAuthController {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.consume_pending_login(window, cx);
        v_flex()
            .w_full()
            .gap(px(16.))
            .child(self.render_setup_switcher(cx))
            .children(self.login.as_ref().map(|login| self.render_login(login, cx)))
            .child(self.render_provider_list(cx))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomProvidersTarget {
    Local {
        setup_key: SetupKey,
        agent_dir: std::path::PathBuf,
    },
    RemoteUnsupported {
        host: String,
    },
    Unavailable,
}

pub fn resolve_custom_providers_target(
    setup_key: &SetupKey,
    settings: &Settings,
) -> CustomProvidersTarget {
    let launch = settings.launch(setup_key);
    if let Some(host) = launch.host {
        return CustomProvidersTarget::RemoteUnsupported { host };
    }
    match crate::pi_config::resolve_agent_dir(&launch) {
        Some(agent_dir) => CustomProvidersTarget::Local {
            setup_key: setup_key.clone(),
            agent_dir,
        },
        None => CustomProvidersTarget::Unavailable,
    }
}

pub fn validate_custom_provider_draft(
    draft: &crate::pi_config::providers::CustomProviderDraft,
) -> Result<(), String> {
    crate::pi_config::providers::validate_provider_draft(draft)
}

pub struct CustomModelRowEditor {
    pub id_input: Entity<TextInput>,
    pub name_input: Entity<TextInput>,
    pub ctx_input: Entity<TextInput>,
    pub max_tokens_input: Entity<TextInput>,
    pub reasoning: bool,
    pub accepts_images: bool,
}

impl CustomModelRowEditor {
    pub fn new(
        model: Option<&crate::pi_config::providers::CustomModelSummary>,
        cx: &mut Context<SettingsWindow>,
    ) -> Self {
        let id_input = cx.new(|cx| {
            let mut input = TextInput::single_line("model-id", cx);
            if let Some(m) = model {
                input.set_text(m.id.clone(), cx);
            }
            input
        });
        let name_input = cx.new(|cx| {
            let mut input = TextInput::single_line(t!("settings-providers-model-name-ph"), cx);
            if let Some(name) = model.and_then(|m| m.name.clone()) {
                input.set_text(name, cx);
            }
            input
        });
        let ctx_input = cx.new(|cx| {
            let mut input = TextInput::single_line("128000", cx);
            if let Some(ctx) = model.and_then(|m| m.context_window) {
                input.set_text(ctx.to_string(), cx);
            }
            input
        });
        let max_tokens_input = cx.new(|cx| {
            let mut input = TextInput::single_line("8192", cx);
            if let Some(max) = model.and_then(|m| m.max_tokens) {
                input.set_text(max.to_string(), cx);
            }
            input
        });
        Self {
            id_input,
            name_input,
            ctx_input,
            max_tokens_input,
            reasoning: model.is_some_and(|m| m.reasoning),
            accepts_images: model.is_some_and(|m| m.accepts_images),
        }
    }

    pub fn to_summary(
        &self,
        cx: &gpui::App,
    ) -> Result<crate::pi_config::providers::CustomModelSummary, String> {
        let id = self.id_input.read(cx).text().trim().to_string();
        let name_raw = self.name_input.read(cx).text().trim().to_string();
        let ctx_raw = self.ctx_input.read(cx).text().trim().to_string();
        let context_window = if ctx_raw.is_empty() {
            None
        } else {
            Some(
                ctx_raw
                    .parse::<u64>()
                    .map_err(|_| format!("Invalid context window: \"{ctx_raw}\""))?,
            )
        };
        let max_raw = self.max_tokens_input.read(cx).text().trim().to_string();
        let max_tokens = if max_raw.is_empty() {
            None
        } else {
            Some(
                max_raw
                    .parse::<u64>()
                    .map_err(|_| format!("Invalid max tokens: \"{max_raw}\""))?,
            )
        };
        Ok(crate::pi_config::providers::CustomModelSummary {
            id,
            name: (!name_raw.is_empty()).then_some(name_raw),
            context_window,
            max_tokens,
            reasoning: self.reasoning,
            accepts_images: self.accepts_images,
        })
    }
}

pub struct CustomProviderEditorState {
    pub target_setup: SetupKey,
    pub target_agent_dir: std::path::PathBuf,
    pub original_id: Option<String>,
    pub selected_preset_id: &'static str,
    pub api: String,
    pub id_input: Entity<TextInput>,
    pub name_input: Entity<TextInput>,
    pub base_url_input: Entity<TextInput>,
    pub api_key_input: Entity<TextInput>,
    pub existing_api_key_view: crate::pi_config::providers::StoredApiKeyView,
    pub clear_api_key: bool,
    pub models: Vec<CustomModelRowEditor>,
    pub loading_models: bool,
    pub error: Option<String>,
}

impl CustomProviderEditorState {
    pub fn new_blank(
        target_setup: SetupKey,
        target_agent_dir: std::path::PathBuf,
        cx: &mut Context<SettingsWindow>,
    ) -> Self {
        let preset = &crate::pi_config::providers::PROVIDER_PRESETS[0];
        let id_input = cx.new(|cx| TextInput::single_line("my-provider", cx));
        let name_input = cx.new(|cx| TextInput::single_line("My Provider", cx));
        let base_url_input = cx.new(|cx| {
            let mut i = TextInput::single_line(preset.default_base_url, cx);
            i.set_text(preset.default_base_url, cx);
            i
        });
        let api_key_input = cx.new(|cx| TextInput::single_line(preset.api_key_placeholder, cx));
        Self {
            target_setup,
            target_agent_dir,
            original_id: None,
            selected_preset_id: preset.id,
            api: preset.api.to_string(),
            id_input,
            name_input,
            base_url_input,
            api_key_input,
            existing_api_key_view: crate::pi_config::providers::StoredApiKeyView::Empty,
            clear_api_key: false,
            models: vec![CustomModelRowEditor::new(None, cx)],
            loading_models: false,
            error: None,
        }
    }

    pub fn from_summary(
        target_setup: SetupKey,
        target_agent_dir: std::path::PathBuf,
        summary: &crate::pi_config::providers::CustomProviderSummary,
        cx: &mut Context<SettingsWindow>,
    ) -> Self {
        let id_input = cx.new(|cx| {
            let mut i = TextInput::single_line("provider-id", cx);
            i.set_text(summary.id.clone(), cx);
            i
        });
        let name_input = cx.new(|cx| {
            let mut i = TextInput::single_line("Display Name", cx);
            if let Some(name) = &summary.name {
                i.set_text(name.clone(), cx);
            }
            i
        });
        let base_url_input = cx.new(|cx| {
            let mut i = TextInput::single_line("https://api.example.com/v1", cx);
            if let Some(url) = &summary.base_url {
                i.set_text(url.clone(), cx);
            }
            i
        });
        let api_key_placeholder = match &summary.api_key_view {
            crate::pi_config::providers::StoredApiKeyView::MaskedPlaintext { fingerprint } => {
                t!(
                    "settings-providers-key-stored-ph",
                    fingerprint = fingerprint.clone()
                )
            }
            _ => "$MY_API_KEY".to_string(),
        };
        let api_key_input = cx.new(|cx| {
            let mut i = TextInput::single_line(api_key_placeholder, cx);
            if let crate::pi_config::providers::StoredApiKeyView::Reference(ref_str) =
                &summary.api_key_view
            {
                i.set_text(ref_str.clone(), cx);
            }
            i
        });
        let models = if summary.models.is_empty() {
            vec![CustomModelRowEditor::new(None, cx)]
        } else {
            summary
                .models
                .iter()
                .map(|m| CustomModelRowEditor::new(Some(m), cx))
                .collect()
        };
        Self {
            target_setup,
            target_agent_dir,
            original_id: Some(summary.id.clone()),
            selected_preset_id: "custom",
            api: summary
                .api
                .clone()
                .unwrap_or_else(|| "openai-completions".to_string()),
            id_input,
            name_input,
            base_url_input,
            api_key_input,
            existing_api_key_view: summary.api_key_view.clone(),
            clear_api_key: false,
            models,
            loading_models: false,
            error: None,
        }
    }

    pub fn apply_preset(
        &mut self,
        preset: &crate::pi_config::providers::ProviderPreset,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.selected_preset_id = preset.id;
        self.api = preset.api.to_string();
        if self.original_id.is_none() {
            self.id_input
                .update(cx, |i, cx| i.set_text(preset.id.to_string(), cx));
            self.name_input
                .update(cx, |i, cx| i.set_text(preset.label.to_string(), cx));
        }
        self.base_url_input
            .update(cx, |i, cx| i.set_text(preset.default_base_url.to_string(), cx));
        if !preset.api_key_placeholder.is_empty()
            && self.api_key_input.read(cx).text().trim().is_empty()
            && matches!(
                self.existing_api_key_view,
                crate::pi_config::providers::StoredApiKeyView::Empty
            )
        {
            self.api_key_input.update(cx, |i, cx| {
                i.set_text(preset.api_key_placeholder.to_string(), cx);
            });
        }
    }

    pub fn build_draft(
        &self,
        cx: &gpui::App,
    ) -> Result<crate::pi_config::providers::CustomProviderDraft, String> {
        let mut models = Vec::with_capacity(self.models.len());
        for row in &self.models {
            let summary = row.to_summary(cx)?;
            if !summary.id.is_empty() {
                models.push(summary);
            }
        }
        let name_raw = self.name_input.read(cx).text().trim().to_string();
        let key_raw = self.api_key_input.read(cx).text().trim().to_string();
        let draft = crate::pi_config::providers::CustomProviderDraft {
            id: self.id_input.read(cx).text().trim().to_string(),
            original_id: self.original_id.clone(),
            name: (!name_raw.is_empty()).then_some(name_raw),
            api: self.api.clone(),
            base_url: self.base_url_input.read(cx).text().trim().to_string(),
            api_key_input: (!key_raw.is_empty()).then_some(key_raw),
            clear_api_key: self.clear_api_key,
            models,
        };
        validate_custom_provider_draft(&draft)?;
        Ok(draft)
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let custom_section = render_custom_providers_section(this, cx);
    v_flex()
        .w_full()
        .gap(px(16.))
        .child(this.providers_controller.clone())
        .child(custom_section)
        .into_any_element()
}

fn render_custom_providers_section(
    this: &SettingsWindow,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let provider_setup = this.providers_controller.read(cx).setup().clone();
    let target = resolve_custom_providers_target(&provider_setup, Settings::get(cx));

    let highlighted = this.is_section_highlighted("providers-custom");

    let (setup_key, agent_dir) = match target {
        CustomProvidersTarget::RemoteUnsupported { host } => {
            return settings_section(
                "providers-custom",
                t!("settings-providers-custom-title"),
                Some(t!("settings-providers-custom-about")),
                highlighted,
                vec![
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .items_center()
                        .child(
                            Icon::new(IconName::Server)
                                .size(IconSize::Small)
                                .color(Color::Warning),
                        )
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(t!("settings-providers-custom-remote-only", host = host))
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            ),
                        )
                        .into_any_element(),
                ],
                cx,
            );
        }
        CustomProvidersTarget::Unavailable => {
            return settings_section(
                "providers-custom",
                t!("settings-providers-custom-title"),
                None,
                highlighted,
                vec![
                    Label::new(t!("settings-providers-custom-unavailable"))
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .into_any_element(),
                ],
                cx,
            );
        }
        CustomProvidersTarget::Local {
            setup_key,
            agent_dir,
        } => (setup_key, agent_dir),
    };

    let models_path = crate::pi_config::providers::models_file(&agent_dir);
    let setup_for_add = setup_key.clone();
    let dir_for_add = agent_dir.clone();

    let toolbar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            Label::new(crate::sessions::display_path(&models_path))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .child(div().flex_1())
        .child(
            Button::new("custom-providers-refresh", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_custom_providers_async(true, cx);
                })),
        )
        .child(
            Button::new("custom-providers-preview", "models.json")
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_preview("models.json", models_path.clone(), window, cx);
                })),
        )
        .child(
            Button::new("custom-providers-add", t!("settings-providers-custom-add"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_custom_provider_editor(
                        setup_for_add.clone(),
                        dir_for_add.clone(),
                        None,
                        window,
                        cx,
                    );
                })),
        );

    let mut rows: Vec<AnyElement> = vec![toolbar.into_any_element()];

    match this.custom_providers_slot.value.as_ref() {
        None => rows.push(
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Err(err)) => rows.push(
            gpuicn::alert::Alert::new("custom-providers-error")
                .variant(gpuicn::alert::AlertVariant::Destructive)
                .description(err.clone())
                .into_any_element(),
        ),
        Some(Ok(list)) if list.is_empty() => rows.push(
            Label::new(t!("settings-providers-custom-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Ok(list)) => {
            for (idx, provider) in list.iter().enumerate() {
                let id = provider.id.clone();
                let key_badge = match &provider.api_key_view {
                    crate::pi_config::providers::StoredApiKeyView::Empty => {
                        t!("settings-providers-key-none")
                    }
                    crate::pi_config::providers::StoredApiKeyView::Reference(r) => r.clone(),
                    crate::pi_config::providers::StoredApiKeyView::MaskedPlaintext {
                        fingerprint,
                    } => t!(
                        "settings-providers-key-masked",
                        fingerprint = fingerprint.clone()
                    ),
                };
                let is_confirm_del = this
                    .custom_provider_confirm_delete
                    .as_deref()
                    .is_some_and(|cur| cur == id);
                let setup_edit = setup_key.clone();
                let dir_edit = agent_dir.clone();
                let summary_edit = provider.clone();
                let setup_del = setup_key.clone();
                let dir_del = agent_dir.clone();
                let id_del = id.clone();

                let card = v_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .gap(px(3.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .flex_wrap()
                                            .child(
                                                Label::new(
                                                    provider
                                                        .name
                                                        .clone()
                                                        .unwrap_or_else(|| provider.id.clone()),
                                                )
                                                .size(LabelSize::Small)
                                                .weight(FontWeight::SEMIBOLD),
                                            )
                                            .child(
                                                gpuicn::badge::Badge::new(provider.id.clone())
                                                    .variant(gpuicn::badge::BadgeVariant::Secondary),
                                            )
                                            .when_some(provider.api.clone(), |el, api| {
                                                el.child(
                                                    gpuicn::badge::Badge::new(api).variant(
                                                        gpuicn::badge::BadgeVariant::Outline,
                                                    ),
                                                )
                                            })
                                            .when(provider.is_local, |el| {
                                                el.child(
                                                    gpuicn::badge::Badge::new(t!(
                                                        "settings-providers-local-badge"
                                                    ))
                                                    .variant(gpuicn::badge::BadgeVariant::Default),
                                                )
                                            }),
                                    )
                                    .child(
                                        Label::new(format!(
                                            "{} · {} · {}",
                                            provider.base_url.as_deref().unwrap_or("—"),
                                            key_badge,
                                            t!(
                                                "settings-providers-models-count",
                                                count = provider.models.len()
                                            )
                                        ))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_none()
                                    .gap(px(6.))
                                    .child(
                                        Button::new(
                                            ElementId::Name(
                                                format!("custom-prov-edit-{idx}").into(),
                                            ),
                                            t!("settings-edit"),
                                        )
                                        .size(ButtonSize::Compact)
                                        .style(ButtonStyle::Outlined)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_custom_provider_editor(
                                                setup_edit.clone(),
                                                dir_edit.clone(),
                                                Some(&summary_edit),
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(if is_confirm_del {
                                        h_flex()
                                            .gap(px(4.))
                                            .child(
                                                Button::new(
                                                    ElementId::Name(
                                                        format!("custom-prov-del-ok-{idx}").into(),
                                                    ),
                                                    t!("settings-confirm-delete"),
                                                )
                                                .size(ButtonSize::Compact)
                                                .style(ButtonStyle::Tinted(TintColor::Error))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.remove_custom_provider_entry(
                                                        setup_del.clone(),
                                                        dir_del.clone(),
                                                        id_del.clone(),
                                                        cx,
                                                    );
                                                })),
                                            )
                                            .child(
                                                Button::new(
                                                    ElementId::Name(
                                                        format!("custom-prov-del-cancel-{idx}")
                                                            .into(),
                                                    ),
                                                    t!("settings-cancel"),
                                                )
                                                .size(ButtonSize::Compact)
                                                .style(ButtonStyle::Subtle)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.custom_provider_confirm_delete = None;
                                                    cx.notify();
                                                })),
                                            )
                                            .into_any_element()
                                    } else {
                                        Button::new(
                                            ElementId::Name(
                                                format!("custom-prov-del-{idx}").into(),
                                            ),
                                            t!("settings-delete"),
                                        )
                                        .size(ButtonSize::Compact)
                                        .style(ButtonStyle::Subtle)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.custom_provider_confirm_delete =
                                                Some(id_del.clone());
                                            cx.notify();
                                        }))
                                        .into_any_element()
                                    }),
                            ),
                    )
                    .when(!provider.models.is_empty(), |el| {
                        el.child(
                            h_flex().gap(px(4.)).flex_wrap().children(
                                provider.models.iter().take(12).map(|m| {
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .bg(colors.element_background)
                                        .child(Label::new(m.id.clone()).size(LabelSize::XSmall))
                                }),
                            ),
                        )
                    })
                    .when(!provider.warnings.is_empty(), |el| {
                        el.child(
                            Label::new(provider.warnings.join(" · "))
                                .size(LabelSize::XSmall)
                                .color(Color::Warning),
                        )
                    });
                rows.push(card.into_any_element());
            }
        }
    }

    settings_section(
        "providers-custom",
        t!("settings-providers-custom-title"),
        Some(t!("settings-providers-custom-about")),
        highlighted,
        rows,
        cx,
    )
}

pub fn render_custom_provider_modal(
    editor: &CustomProviderEditorState,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let is_edit = editor.original_id.is_some();
    let title = if is_edit {
        t!("settings-providers-custom-edit-title")
    } else {
        t!("settings-providers-custom-add-title")
    };

    let field_box = |label: String, input: Entity<TextInput>, cx: &gpui::App| {
        v_flex()
            .w_full()
            .gap(px(4.))
            .child(
                Label::new(label)
                    .size(LabelSize::XSmall)
                    .weight(FontWeight::MEDIUM),
            )
            .child(
                div()
                    .w_full()
                    .min_h(ui_px(28., cx))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .bg(colors.editor_background)
                    .child(input),
            )
    };

    let preset_chips = h_flex().w_full().gap(px(4.)).flex_wrap().children(
        crate::pi_config::providers::PROVIDER_PRESETS
            .iter()
            .map(|preset| {
                let active = editor.selected_preset_id == preset.id;
                Button::new(
                    ElementId::Name(format!("prov-preset-{}", preset.id).into()),
                    preset.label,
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ed) = &mut this.custom_provider_editor {
                        ed.apply_preset(preset, cx);
                        cx.notify();
                    }
                }))
            }),
    );

    let api_chips = h_flex().w_full().gap(px(4.)).flex_wrap().children(
        crate::pi_config::providers::SUPPORTED_PI_APIS
            .iter()
            .map(|api| {
                let active = editor.api == *api;
                let api_str = (*api).to_string();
                Button::new(
                    ElementId::Name(format!("prov-api-{api}").into()),
                    *api,
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ed) = &mut this.custom_provider_editor {
                        ed.api = api_str.clone();
                        cx.notify();
                    }
                }))
            }),
    );

    let has_stored_key = !matches!(
        editor.existing_api_key_view,
        crate::pi_config::providers::StoredApiKeyView::Empty
    );

    let model_rows: Vec<AnyElement> = editor
        .models
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            h_flex()
                .w_full()
                .gap(px(6.))
                .items_center()
                .flex_wrap()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(150.))
                        .min_h(ui_px(26., cx))
                        .px(px(6.))
                        .py(px(3.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.editor_background)
                        .child(row.id_input.clone()),
                )
                .child(
                    div()
                        .w(px(90.))
                        .min_h(ui_px(26., cx))
                        .px(px(6.))
                        .py(px(3.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.editor_background)
                        .child(row.ctx_input.clone()),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("prov-model-reason-{idx}").into()),
                        t!("settings-providers-model-reasoning"),
                    )
                    .size(ButtonSize::Compact)
                    .style(if row.reasoning {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Subtle
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ed) = &mut this.custom_provider_editor
                            && let Some(m) = ed.models.get_mut(idx)
                        {
                            m.reasoning = !m.reasoning;
                            cx.notify();
                        }
                    })),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("prov-model-img-{idx}").into()),
                        t!("settings-providers-model-vision"),
                    )
                    .size(ButtonSize::Compact)
                    .style(if row.accepts_images {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Subtle
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ed) = &mut this.custom_provider_editor
                            && let Some(m) = ed.models.get_mut(idx)
                        {
                            m.accepts_images = !m.accepts_images;
                            cx.notify();
                        }
                    })),
                )
                .child(
                    IconButton::new(
                        ElementId::Name(format!("prov-model-rm-{idx}").into()),
                        IconName::Close,
                    )
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ed) = &mut this.custom_provider_editor
                            && idx < ed.models.len()
                        {
                            ed.models.remove(idx);
                            cx.notify();
                        }
                    })),
                )
                .into_any_element()
        })
        .collect();

    div()
        .id("custom-provider-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(colors.editor_background.opacity(0.76))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .id("custom-provider-modal-card")
                .w(px(620.))
                .max_h(ui_px(580., cx))
                .rounded(px(10.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .p(px(18.))
                .gap(px(12.))
                .overflow_y_scroll()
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
                            IconButton::new("custom-prov-modal-close", IconName::Close)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.custom_provider_editor = None;
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(editor.error.clone(), |el, err| {
                    el.child(
                        gpuicn::alert::Alert::new("custom-prov-modal-error")
                            .variant(gpuicn::alert::AlertVariant::Destructive)
                            .description(err),
                    )
                })
                .when(!is_edit, |el| {
                    el.child(
                        v_flex()
                            .gap(px(4.))
                            .child(
                                Label::new(t!("settings-providers-presets"))
                                    .size(LabelSize::XSmall)
                                    .weight(FontWeight::MEDIUM),
                            )
                            .child(preset_chips),
                    )
                })
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .child(div().flex_1().child(field_box(
                            t!("settings-providers-field-id"),
                            editor.id_input.clone(),
                            cx,
                        )))
                        .child(div().flex_1().child(field_box(
                            t!("settings-providers-field-name"),
                            editor.name_input.clone(),
                            cx,
                        ))),
                )
                .child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            Label::new(t!("settings-providers-field-api"))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM),
                        )
                        .child(api_chips),
                )
                .child(field_box(
                    t!("settings-providers-field-base-url"),
                    editor.base_url_input.clone(),
                    cx,
                ))
                .child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .items_center()
                                .child(
                                    Label::new(t!("settings-providers-field-api-key"))
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(div().flex_1())
                                .when(has_stored_key, |el| {
                                    el.child(
                                        Button::new(
                                            "custom-prov-clear-key",
                                            if editor.clear_api_key {
                                                t!("settings-providers-key-will-clear")
                                            } else {
                                                t!("settings-providers-clear-key")
                                            },
                                        )
                                        .size(ButtonSize::Compact)
                                        .style(if editor.clear_api_key {
                                            ButtonStyle::Tinted(TintColor::Error)
                                        } else {
                                            ButtonStyle::Subtle
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ed) = &mut this.custom_provider_editor {
                                                ed.clear_api_key = !ed.clear_api_key;
                                                cx.notify();
                                            }
                                        })),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_h(ui_px(28., cx))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_variant)
                                .bg(colors.editor_background)
                                .child(editor.api_key_input.clone()),
                        )
                        .child(
                            Label::new(t!("settings-providers-key-write-only-hint"))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                        ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap(px(6.))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Label::new(t!("settings-providers-field-models"))
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(div().flex_1())
                                .child(
                                    Button::new(
                                        "custom-prov-load-models",
                                        if editor.loading_models {
                                            t!("settings-loading")
                                        } else {
                                            t!("settings-providers-load-models")
                                        },
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Outlined)
                                    .disabled(editor.loading_models)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.load_custom_provider_models(cx);
                                    })),
                                )
                                .child(
                                    Button::new(
                                        "custom-prov-add-model",
                                        t!("settings-providers-add-model"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Subtle)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let row = CustomModelRowEditor::new(None, cx);
                                        if let Some(ed) = &mut this.custom_provider_editor {
                                            ed.models.push(row);
                                            cx.notify();
                                        }
                                    })),
                                ),
                        )
                        .children(model_rows),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(
                            Button::new("custom-prov-cancel", t!("settings-cancel"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.custom_provider_editor = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("custom-prov-save", t!("settings-save"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_custom_provider_editor(cx);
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
    fn invalid_provider_exposes_cli_repair_without_direct_file_write() {
        let invalid = ProviderStatus {
            id: "anthropic".into(),
            state: AuthState::Invalid,
            stored: true,
        };
        let actions = repair_actions_for(&invalid);
        assert!(actions.contains(&ProviderRepairAction::CliLogoutThenLogin {
            provider: "anthropic".into(),
        }));
        assert!(actions.contains(&ProviderRepairAction::RevealAuthJson));

        let ready = ProviderStatus {
            id: "openai".into(),
            state: AuthState::Ready("oauth".into()),
            stored: true,
        };
        assert!(repair_actions_for(&ready).is_empty());

        let not_ready = ProviderStatus {
            id: "xai".into(),
            state: AuthState::NotReady,
            stored: false,
        };
        assert!(repair_actions_for(&not_ready).is_empty());

        assert!(error_suggests_auth_json_issue("Failed to parse auth.json: unexpected token"));
        assert!(!error_suggests_auth_json_issue("network timeout"));
    }

    #[test]
    fn custom_providers_target_follows_provider_controller_setup_and_blocks_remote() {
        use crate::pi_config::providers::{CustomModelSummary, CustomProviderDraft};

        let mut settings = Settings::default();
        settings.pi_setups.push(crate::setups::PiSetup {
            name: "work".into(),
            launch: crate::pi::Launch {
                agent_dir: Some(std::path::PathBuf::from("/tmp/pi-work-agent")),
                ..Default::default()
            },
            projects: Vec::new(),
        });
        settings.remote_setups.push(crate::setups::PiSetup {
            name: "devbox".into(),
            launch: crate::pi::Launch {
                host: Some("me@devbox.internal".into()),
                ..Default::default()
            },
            projects: Vec::new(),
        });

        // Local custom setup resolves directly to its own agent_dir
        let local_key: SetupKey = Some("work".into());
        assert_eq!(
            resolve_custom_providers_target(&local_key, &settings),
            CustomProvidersTarget::Local {
                setup_key: local_key,
                agent_dir: std::path::PathBuf::from("/tmp/pi-work-agent"),
            }
        );

        // Remote SSH setup must NEVER fall back to editing a local setup's models.json
        let remote_key: SetupKey = Some("devbox".into());
        assert_eq!(
            resolve_custom_providers_target(&remote_key, &settings),
            CustomProvidersTarget::RemoteUnsupported {
                host: "me@devbox.internal".into(),
            }
        );

        // Draft validation rejects empty ID, bad URL, context_window == 0, and empty models
        let mut draft = CustomProviderDraft {
            id: "".into(),
            original_id: None,
            name: None,
            api: "openai-completions".into(),
            base_url: "https://api.example.com/v1".into(),
            api_key_input: None,
            clear_api_key: false,
            models: vec![CustomModelSummary {
                id: "m1".into(),
                name: None,
                context_window: Some(32768),
                max_tokens: None,
                reasoning: false,
                accepts_images: false,
            }],
        };
        assert!(validate_custom_provider_draft(&draft).is_err());

        draft.id = "custom".into();
        draft.base_url = "ftp://bad".into();
        assert!(validate_custom_provider_draft(&draft).is_err());

        draft.base_url = "https://api.example.com/v1".into();
        draft.models[0].context_window = Some(0);
        assert!(validate_custom_provider_draft(&draft).is_err());

        draft.models.clear();
        assert!(validate_custom_provider_draft(&draft).is_err());
    }
}
