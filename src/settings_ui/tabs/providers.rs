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

    fn render_custom_providers_callout(&self, cx: &mut Context<Self>) -> AnyElement {
        let local_models_path = self.local_models_json_path(cx);
        let action_btn = local_models_path.map(|path| {
            let reveal_path = if path.exists() {
                path
            } else {
                path.parent().map(std::path::Path::to_path_buf).unwrap_or(path)
            };
            Button::new("providers-reveal-models", t!("settings-providers-reveal-models"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .icon(IconName::FolderOpen)
                .on_click(move |_, _, _| crate::platform::reveal_in_file_manager(&reveal_path))
        });

        settings_section(
            "providers-custom-p1",
            t!("settings-providers-custom-title"),
            None,
            false,
            vec![
                h_flex()
                    .w_full()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        gpuicn::badge::Badge::new("P1")
                            .variant(gpuicn::badge::BadgeVariant::Secondary),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(t!("settings-providers-custom-about"))
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        ),
                    )
                    .children(action_btn)
                    .into_any_element(),
            ],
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
            .child(self.render_custom_providers_callout(cx))
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    _cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    this.providers_controller.clone().into_any_element()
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
}
