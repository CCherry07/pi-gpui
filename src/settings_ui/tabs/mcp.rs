//! MCP tab: two-phase `mcp.json` + live `pi mcp list --json` console,
//! policy-only project overrides, expandable tools grid, cancellable OAuth,
//! and stdio / Streamable HTTP Add/Edit modal.

use std::collections::BTreeMap;

use gpui::{
    AnyElement, Context, ElementId, Entity, FontWeight, MouseButton, Window, div, prelude::*, px,
};
use gpuicn::badge::{Badge, BadgeVariant};
use gpuicn::switch::Switch;

use crate::pi_config::mcp::{
    self, McpExposure, McpLiveState, McpScope, McpServerDraft, McpServerEntry, McpTransportKind,
};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{
    settings_pi_rs_only_banner, settings_section, settings_untrusted_project_banner,
};
use crate::settings_ui::tabs::features::is_pi_rs_only_blocked;
use crate::text_input::TextInput;
use crate::trust::TrustState;
use crate::ui::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum McpScopeFilter {
    #[default]
    All,
    Global,
    Project,
}

pub struct McpEditorState {
    pub original_name: Option<String>,
    pub scope: McpScope,
    pub is_http: bool,
    pub enabled: bool,
    pub exposure: McpExposure,
    pub name_input: Entity<TextInput>,
    pub description_input: Entity<TextInput>,
    pub command_input: Entity<TextInput>,
    pub args_input: Entity<TextInput>,
    pub cwd_input: Entity<TextInput>,
    pub env_input: Entity<TextInput>,
    pub url_input: Entity<TextInput>,
    pub bearer_env_input: Entity<TextInput>,
    pub headers_input: Entity<TextInput>,
    pub error: Option<String>,
}

impl McpEditorState {
    pub fn new_blank(scope: McpScope, cx: &mut Context<SettingsWindow>) -> Self {
        Self {
            original_name: None,
            scope,
            is_http: false,
            enabled: true,
            exposure: McpExposure::Codemode,
            name_input: cx.new(|cx| TextInput::single_line("my-mcp-server", cx)),
            description_input: cx
                .new(|cx| TextInput::single_line(t!("settings-mcp-desc-placeholder"), cx)),
            command_input: cx.new(|cx| TextInput::single_line("npx", cx)),
            args_input: cx.new(|cx| TextInput::single_line("-y @modelcontextprotocol/server", cx)),
            cwd_input: cx.new(|cx| TextInput::single_line(t!("settings-mcp-cwd-placeholder"), cx)),
            env_input: cx.new(|cx| TextInput::new("KEY=VALUE", cx)),
            url_input: cx.new(|cx| TextInput::single_line("https://mcp.example.com/mcp", cx)),
            bearer_env_input: cx.new(|cx| TextInput::single_line("MY_MCP_TOKEN", cx)),
            headers_input: cx.new(|cx| TextInput::new("X-Header: value", cx)),
            error: None,
        }
    }

    pub fn from_entry(entry: &McpServerEntry, cx: &mut Context<SettingsWindow>) -> Self {
        let mut state = Self::new_blank(entry.defining_scope, cx);
        state.original_name = Some(entry.name.clone());
        state.enabled = entry.enabled;
        state.exposure = entry.exposure;
        state
            .name_input
            .update(cx, |i, cx| i.set_text(entry.name.clone(), cx));
        if let Some(desc) = &entry.description {
            state
                .description_input
                .update(cx, |i, cx| i.set_text(desc.clone(), cx));
        }
        match &entry.transport {
            McpTransportKind::Stdio {
                command,
                args,
                cwd,
                env,
            } => {
                state.is_http = false;
                state
                    .command_input
                    .update(cx, |i, cx| i.set_text(command.clone(), cx));
                state
                    .args_input
                    .update(cx, |i, cx| i.set_text(args.join(" "), cx));
                if let Some(dir) = cwd {
                    state
                        .cwd_input
                        .update(cx, |i, cx| i.set_text(dir.clone(), cx));
                }
                let env_text = env
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                state.env_input.update(cx, |i, cx| i.set_text(env_text, cx));
            }
            McpTransportKind::Http {
                url,
                bearer_token_env_var,
                headers,
            } => {
                state.is_http = true;
                state
                    .url_input
                    .update(cx, |i, cx| i.set_text(url.clone(), cx));
                if let Some(var) = bearer_token_env_var {
                    state
                        .bearer_env_input
                        .update(cx, |i, cx| i.set_text(var.clone(), cx));
                }
                let headers_text = headers
                    .iter()
                    .filter(|(k, _)| {
                        bearer_token_env_var.is_none() || !k.eq_ignore_ascii_case("authorization")
                    })
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                state
                    .headers_input
                    .update(cx, |i, cx| i.set_text(headers_text, cx));
            }
        }
        state
    }

    pub fn build_draft(&self, cx: &gpui::App) -> Result<McpServerDraft, String> {
        let name = self.name_input.read(cx).text().trim().to_string();
        mcp::validate_server_name(&name)?;
        let desc = self.description_input.read(cx).text().trim().to_string();
        let description = (!desc.is_empty()).then_some(desc);

        let transport = if self.is_http {
            let url = self.url_input.read(cx).text().trim().to_string();
            let bearer_raw = self.bearer_env_input.read(cx).text().trim().to_string();
            let bearer_token_env_var = (!bearer_raw.is_empty()).then_some(bearer_raw);
            let headers = parse_header_lines(&self.headers_input.read(cx).text())?;
            McpTransportKind::Http {
                url,
                bearer_token_env_var,
                headers,
            }
        } else {
            let command = self.command_input.read(cx).text().trim().to_string();
            let args_raw = self.args_input.read(cx).text().trim().to_string();
            let args = args_raw
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>();
            let cwd_raw = self.cwd_input.read(cx).text().trim().to_string();
            let cwd = (!cwd_raw.is_empty()).then_some(cwd_raw);
            let env = parse_env_lines(&self.env_input.read(cx).text())?;
            McpTransportKind::Stdio {
                command,
                args,
                cwd,
                env,
            }
        };

        Ok(McpServerDraft {
            name,
            original_name: self.original_name.clone(),
            enabled: self.enabled,
            exposure: self.exposure,
            description,
            transport,
        })
    }
}

/// OAuth sign-in / sign-out always targets the server's defining transport scope
/// (`pi-plugin-mcp` rejects `--local` for global servers with project policy overrides).
pub fn oauth_action_scope(entry: &McpServerEntry) -> McpScope {
    entry.defining_scope
}

pub fn parse_env_lines(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((key_raw, val_raw)) = trimmed.split_once('=') else {
            return Err(format!("Env line {}: expected KEY=VALUE", idx + 1));
        };
        let key = key_raw.trim();
        if !mcp::validate_env_var_name(key) {
            return Err(format!(
                "Env line {}: invalid environment variable name \"{key}\"",
                idx + 1
            ));
        }
        map.insert(key.to_string(), val_raw.trim().to_string());
    }
    Ok(map)
}

pub fn parse_header_lines(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((key_raw, val_raw)) = trimmed.split_once(':') else {
            return Err(format!("Header line {}: expected Header: Value", idx + 1));
        };
        let key = key_raw.trim();
        if key.is_empty() || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(format!("Header line {}: invalid header name \"{key}\"", idx + 1));
        }
        map.insert(key.to_string(), val_raw.trim().to_string());
    }
    Ok(map)
}

fn live_state_badge(state: McpLiveState) -> (String, BadgeVariant) {
    match state {
        McpLiveState::Connected => (t!("settings-mcp-state-connected"), BadgeVariant::Default),
        McpLiveState::NeedsAuth => (t!("settings-mcp-state-needs-auth"), BadgeVariant::Outline),
        McpLiveState::Failed => (t!("settings-mcp-state-failed"), BadgeVariant::Destructive),
        McpLiveState::Disabled => (t!("settings-mcp-state-disabled"), BadgeVariant::Secondary),
        McpLiveState::Pending => (t!("settings-mcp-state-pending"), BadgeVariant::Secondary),
        McpLiveState::Disconnected => (t!("settings-mcp-state-disconnected"), BadgeVariant::Secondary),
        McpLiveState::Configured => (t!("settings-mcp-state-configured"), BadgeVariant::Secondary),
    }
}

fn exposure_label(exposure: McpExposure) -> String {
    match exposure {
        McpExposure::Codemode => t!("settings-mcp-exp-codemode"),
        McpExposure::Direct => t!("settings-mcp-exp-direct"),
        McpExposure::Deferred => t!("settings-mcp-exp-deferred"),
        McpExposure::Hidden => t!("settings-mcp-exp-hidden"),
    }
}

fn transport_summary(transport: &McpTransportKind) -> String {
    match transport {
        McpTransportKind::Stdio { command, args, .. } => {
            if args.is_empty() {
                format!("stdio · {command}")
            } else {
                format!("stdio · {command} {}", args.join(" "))
            }
        }
        McpTransportKind::Http { url, .. } => format!("http · {url}"),
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    if is_pi_rs_only_blocked(this.selected_flavor(cx)) {
        return settings_pi_rs_only_banner("mcp-pi-rs-only", t!("settings-tab-mcp"), cx);
    }

    let snapshot = match this.mcp_slot.value.as_ref() {
        Some(Ok(snap)) => snap.clone(),
        Some(Err(err)) => {
            return gpuicn::alert::Alert::new("mcp-load-error")
                .variant(gpuicn::alert::AlertVariant::Destructive)
                .description(err.clone())
                .into_any_element();
        }
        None => {
            return div()
                .py(px(24.))
                .child(
                    Label::new(t!("settings-loading"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element();
        }
    };

    let untrusted_banner = matches!(
        snapshot.project_trust,
        TrustState::Asked | TrustState::Untrusted
    )
    .then(|| {
        let project_display = this
            .active_local_project(cx)
            .map(|p| crate::sessions::display_path(&p))
            .unwrap_or_default();
        let entity = cx.entity().downgrade();
        settings_untrusted_project_banner(
            "mcp-untrusted-project",
            project_display,
            move |_, cx| {
                let _ = entity.update(cx, |this, cx| this.trust_active_project(cx));
            },
            cx,
        )
    });

    let oauth_banner = this.mcp_oauth_in_flight.as_ref().map(|(server, _)| {
        h_flex()
            .id("mcp-oauth-inflight-banner")
            .w_full()
            .px(px(12.))
            .py(px(8.))
            .gap(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(colors.info.opacity(0.45))
            .bg(colors.info_background)
            .child(
                Icon::new(IconName::Info)
                    .size(IconSize::Small)
                    .color(Color::Accent),
            )
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(t!("settings-mcp-oauth-waiting", name = server.clone()))
                        .size(LabelSize::Small),
                ),
            )
            .child(
                Button::new("mcp-oauth-cancel", t!("settings-mcp-oauth-cancel"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Tinted(TintColor::Error))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_mcp_oauth(cx);
                    })),
            )
    });

    let errors_alert = (!snapshot.errors.is_empty()).then(|| {
        gpuicn::alert::Alert::new("mcp-inspection-errors")
            .variant(gpuicn::alert::AlertVariant::Destructive)
            .description(snapshot.errors.join("\n"))
    });

    let global_preview = snapshot.global_path.clone();
    let project_preview = (snapshot.project_trust == TrustState::Trusted)
        .then(|| snapshot.project_path.clone())
        .flatten();

    let toolbar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            Button::new("mcp-filter-all", t!("settings-filter-all"))
                .size(ButtonSize::Compact)
                .style(if this.mcp_scope_filter == McpScopeFilter::All {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mcp_scope_filter = McpScopeFilter::All;
                    cx.notify();
                })),
        )
        .child(
            Button::new("mcp-filter-global", t!("settings-scope-global"))
                .size(ButtonSize::Compact)
                .style(if this.mcp_scope_filter == McpScopeFilter::Global {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mcp_scope_filter = McpScopeFilter::Global;
                    cx.notify();
                })),
        )
        .when(snapshot.project_path.is_some(), |this_el| {
            this_el.child(
                Button::new("mcp-filter-project", t!("settings-scope-project"))
                    .size(ButtonSize::Compact)
                    .style(if this.mcp_scope_filter == McpScopeFilter::Project {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mcp_scope_filter = McpScopeFilter::Project;
                        cx.notify();
                    })),
            )
        })
        .child(div().flex_1())
        .when(this.mcp_live_probing, |this_el| {
            this_el.child(
                Label::new(t!("settings-mcp-probing"))
                    .size(LabelSize::XSmall)
                    .color(Color::Muted),
            )
        })
        .child(
            Button::new("mcp-refresh", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_mcp_async(true, cx);
                })),
        )
        .child(
            Button::new("mcp-preview-global", "mcp.json")
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_preview("mcp.json", global_preview.clone(), window, cx);
                })),
        )
        .when_some(project_preview, |this_el, proj_path| {
            this_el.child(
                Button::new("mcp-preview-project", ".pi/mcp.json")
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file_preview(".pi/mcp.json", proj_path.clone(), window, cx);
                    })),
            )
        })
        .child(
            Button::new("mcp-add-server", t!("settings-mcp-add"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_mcp_editor(None, window, cx);
                })),
        );

    let filtered: Vec<&McpServerEntry> = snapshot
        .servers
        .iter()
        .filter(|server| match this.mcp_scope_filter {
            McpScopeFilter::All => true,
            McpScopeFilter::Global => server.defining_scope == McpScope::Global,
            McpScopeFilter::Project => {
                server.defining_scope == McpScope::Project || server.has_project_override
            }
        })
        .collect();

    let mut rows: Vec<AnyElement> = vec![toolbar.into_any_element()];

    if filtered.is_empty() {
        rows.push(
            div()
                .py(px(12.))
                .child(
                    Label::new(t!("settings-mcp-empty"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element(),
        );
    } else {
        for server in filtered {
            let name = server.name.clone();
            let (state_text, state_variant) = live_state_badge(server.live_state);
            let scope_badge = if server.has_project_override {
                t!("settings-mcp-scope-override")
            } else if server.defining_scope == McpScope::Project {
                t!("settings-scope-project")
            } else {
                t!("settings-scope-global")
            };
            let target_policy_scope = if server.has_project_override {
                McpScope::Project
            } else {
                server.defining_scope
            };
            let oauth_scope = oauth_action_scope(server);
            let is_expanded = this.mcp_expanded_tools.contains(&name);
            let is_confirm_del = this
                .mcp_confirm_delete
                .as_ref()
                .is_some_and(|(s, n)| *s == server.defining_scope && n == &name);
            let oauth_busy = this
                .mcp_oauth_in_flight
                .as_ref()
                .is_some_and(|(n, _)| n == &name);

            let entity_toggle = cx.entity().downgrade();
            let name_toggle = name.clone();
            let name_expand = name.clone();
            let name_oauth_in = name.clone();
            let name_oauth_out = name.clone();
            let name_del = name.clone();
            let entry_for_edit = server.clone();
            let del_scope = server.defining_scope;

            let exposure_pills = h_flex().gap(px(4.)).items_center().children(
                McpExposure::ALL.into_iter().map(|exp| {
                    let active = server.exposure == exp;
                    let name_exp = name.clone();
                    Button::new(
                        ElementId::Name(format!("mcp-exp-{name}-{}", exp.as_wire()).into()),
                        exposure_label(exp),
                    )
                    .size(ButtonSize::Compact)
                    .style(if active {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Subtle
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_mcp_exposure(target_policy_scope, name_exp.clone(), exp, cx);
                    }))
                }),
            );

            let mut card = v_flex()
                .w_full()
                .gap(px(8.))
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
                                            Label::new(name.clone())
                                                .size(LabelSize::Small)
                                                .weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(
                                            Badge::new(scope_badge)
                                                .variant(BadgeVariant::Secondary),
                                        )
                                        .child(Badge::new(state_text).variant(state_variant))
                                        .when(server.resources, |el| {
                                            el.child(
                                                Badge::new(t!("settings-mcp-resources"))
                                                    .variant(BadgeVariant::Outline),
                                            )
                                        }),
                                )
                                .child(
                                    Label::new(transport_summary(&server.transport))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                )
                                .when_some(server.description.clone(), |el, desc| {
                                    el.child(
                                        Label::new(desc)
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted),
                                    )
                                }),
                        )
                        .child(
                            Switch::new(ElementId::Name(format!("mcp-enabled-{name}").into()))
                                .checked(server.enabled)
                                .on_change(move |next, _, cx| {
                                    let _ = entity_toggle.update(cx, |this, cx| {
                                        this.set_mcp_enabled(
                                            target_policy_scope,
                                            name_toggle.clone(),
                                            *next,
                                            cx,
                                        );
                                    });
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .flex_wrap()
                        .child(exposure_pills)
                        .child(div().flex_1())
                        .when(!server.tools.is_empty(), |el| {
                            let count = server.tools.len();
                            el.child(
                                Button::new(
                                    ElementId::Name(format!("mcp-tools-toggle-{name}").into()),
                                    t!("settings-mcp-tools-count", count = count),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.mcp_expanded_tools.remove(&name_expand) {
                                        this.mcp_expanded_tools.insert(name_expand.clone());
                                    }
                                    cx.notify();
                                })),
                            )
                        })
                        .when(server.supports_oauth, |el| {
                            el.child(if oauth_busy {
                                Button::new(
                                    ElementId::Name(format!("mcp-oauth-cancel-{name}").into()),
                                    t!("settings-mcp-oauth-cancel"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Error))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_mcp_oauth(cx);
                                }))
                            } else {
                                Button::new(
                                    ElementId::Name(format!("mcp-oauth-in-{name}").into()),
                                    t!("settings-mcp-sign-in"),
                                )
                                .size(ButtonSize::Compact)
                                .style(if server.live_state == McpLiveState::NeedsAuth {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_mcp_oauth_login(
                                        oauth_scope,
                                        name_oauth_in.clone(),
                                        cx,
                                    );
                                }))
                            })
                            .child(
                                Button::new(
                                    ElementId::Name(format!("mcp-oauth-out-{name}").into()),
                                    t!("settings-mcp-sign-out"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_mcp_oauth_logout(
                                        oauth_scope,
                                        name_oauth_out.clone(),
                                        cx,
                                    );
                                })),
                            )
                        })
                        .child(
                            Button::new(
                                ElementId::Name(format!("mcp-edit-{name}").into()),
                                t!("settings-edit"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_mcp_editor(Some(&entry_for_edit), window, cx);
                            })),
                        )
                        .child(if is_confirm_del {
                            h_flex()
                                .gap(px(4.))
                                .child(
                                    Button::new(
                                        ElementId::Name(
                                            format!("mcp-del-confirm-{name}").into(),
                                        ),
                                        t!("settings-confirm-delete"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Tinted(TintColor::Error))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_mcp_server(del_scope, name_del.clone(), cx);
                                    })),
                                )
                                .child(
                                    Button::new(
                                        ElementId::Name(format!("mcp-del-cancel-{name}").into()),
                                        t!("settings-cancel"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Subtle)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.mcp_confirm_delete = None;
                                        cx.notify();
                                    })),
                                )
                                .into_any_element()
                        } else {
                            Button::new(
                                ElementId::Name(format!("mcp-del-{name}").into()),
                                t!("settings-delete"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mcp_confirm_delete = Some((del_scope, name_del.clone()));
                                cx.notify();
                            }))
                            .into_any_element()
                        }),
                );

            if let Some(err) = &server.error {
                card = card.child(
                    div()
                        .w_full()
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .bg(colors.error_background)
                        .child(
                            Label::new(err.clone())
                                .size(LabelSize::XSmall)
                                .color(Color::Error),
                        ),
                );
            }

            if is_expanded && !server.tools.is_empty() {
                card = card.child(
                    h_flex()
                        .w_full()
                        .gap(px(6.))
                        .flex_wrap()
                        .pt(px(4.))
                        .children(server.tools.iter().map(|tool| {
                            div()
                                .px(px(7.))
                                .py(px(2.))
                                .rounded(px(4.))
                                .bg(colors.element_background)
                                .child(Label::new(tool.clone()).size(LabelSize::XSmall))
                        })),
                );
            }

            rows.push(card.into_any_element());
        }
    }

    v_flex()
        .w_full()
        .gap(px(12.))
        .children(untrusted_banner)
        .children(oauth_banner)
        .children(errors_alert)
        .child(settings_section(
            "mcp-servers",
            t!("settings-mcp-section"),
            Some(t!("settings-mcp-section-about")),
            this.is_section_highlighted("mcp-servers"),
            rows,
            cx,
        ))
        .into_any_element()
}

pub fn render_editor_modal(
    editor: &McpEditorState,
    has_project: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let is_edit = editor.original_name.is_some();
    let title = if is_edit {
        t!("settings-mcp-edit-title")
    } else {
        t!("settings-mcp-add-title")
    };

    let field_box = |label: String, input: Entity<TextInput>, min_h_val: f32, cx: &gpui::App| {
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
                    .min_h(ui_px(min_h_val, cx))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .bg(colors.editor_background)
                    .child(input),
            )
    };

    div()
        .id("mcp-editor-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(colors.editor_background.opacity(0.76))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .id("mcp-editor-modal-card")
                .w(px(540.))
                .max_h(ui_px(560., cx))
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
                            IconButton::new("mcp-modal-close", IconName::Close)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.mcp_editor = None;
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(editor.error.clone(), |el, err| {
                    el.child(
                        gpuicn::alert::Alert::new("mcp-modal-error")
                            .variant(gpuicn::alert::AlertVariant::Destructive)
                            .description(err),
                    )
                })
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            Button::new("mcp-modal-stdio", "stdio")
                                .size(ButtonSize::Compact)
                                .style(if !editor.is_http {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ed) = &mut this.mcp_editor {
                                        ed.is_http = false;
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Button::new("mcp-modal-http", "Streamable HTTP")
                                .size(ButtonSize::Compact)
                                .style(if editor.is_http {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ed) = &mut this.mcp_editor {
                                        ed.is_http = true;
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(div().flex_1())
                        .when(!is_edit && has_project, |el| {
                            el.child(
                                Button::new("mcp-modal-scope-global", t!("settings-scope-global"))
                                    .size(ButtonSize::Compact)
                                    .style(if editor.scope == McpScope::Global {
                                        ButtonStyle::Tinted(TintColor::Accent)
                                    } else {
                                        ButtonStyle::Outlined
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(ed) = &mut this.mcp_editor {
                                            ed.scope = McpScope::Global;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new(
                                    "mcp-modal-scope-project",
                                    t!("settings-scope-project"),
                                )
                                .size(ButtonSize::Compact)
                                .style(if editor.scope == McpScope::Project {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ed) = &mut this.mcp_editor {
                                        ed.scope = McpScope::Project;
                                        cx.notify();
                                    }
                                })),
                            )
                        }),
                )
                .child(field_box(
                    t!("settings-mcp-field-name"),
                    editor.name_input.clone(),
                    28.,
                    cx,
                ))
                .child(field_box(
                    t!("settings-mcp-field-desc"),
                    editor.description_input.clone(),
                    28.,
                    cx,
                ))
                .when(!editor.is_http, |el| {
                    el.child(field_box(
                        t!("settings-mcp-field-command"),
                        editor.command_input.clone(),
                        28.,
                        cx,
                    ))
                    .child(field_box(
                        t!("settings-mcp-field-args"),
                        editor.args_input.clone(),
                        28.,
                        cx,
                    ))
                    .child(field_box(
                        t!("settings-mcp-field-cwd"),
                        editor.cwd_input.clone(),
                        28.,
                        cx,
                    ))
                    .child(field_box(
                        t!("settings-mcp-field-env"),
                        editor.env_input.clone(),
                        60.,
                        cx,
                    ))
                })
                .when(editor.is_http, |el| {
                    el.child(field_box(
                        t!("settings-mcp-field-url"),
                        editor.url_input.clone(),
                        28.,
                        cx,
                    ))
                    .child(field_box(
                        t!("settings-mcp-field-bearer-env"),
                        editor.bearer_env_input.clone(),
                        28.,
                        cx,
                    ))
                    .child(field_box(
                        t!("settings-mcp-field-headers"),
                        editor.headers_input.clone(),
                        60.,
                        cx,
                    ))
                })
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(
                            Button::new("mcp-modal-cancel", t!("settings-cancel"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.mcp_editor = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("mcp-modal-save", t!("settings-save"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.save_mcp_editor(cx);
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
    fn parses_key_value_lines_for_env_and_headers() {
        let env = parse_env_lines("API_KEY=abc=def==\n\nTOKEN = $MY_TOKEN \n").unwrap();
        assert_eq!(env.get("API_KEY").map(String::as_str), Some("abc=def=="));
        assert_eq!(env.get("TOKEN").map(String::as_str), Some("$MY_TOKEN"));
        assert!(parse_env_lines("=missing_key").is_err());
        assert!(parse_env_lines("123BAD=val").is_err());

        let headers = parse_header_lines("X-Org: pi-rs\nX-Extra: a:b:c\n").unwrap();
        assert_eq!(headers.get("X-Org").map(String::as_str), Some("pi-rs"));
        assert_eq!(headers.get("X-Extra").map(String::as_str), Some("a:b:c"));
        assert!(parse_header_lines(": no-key").is_err());
    }

    #[test]
    fn oauth_action_scope_uses_defining_scope_even_with_project_override() {
        let global_with_override = McpServerEntry {
            name: "linear".into(),
            scope: McpScope::Project,
            defining_scope: McpScope::Global,
            has_project_override: true,
            source_path: std::path::PathBuf::from("/proj/.pi/mcp.json"),
            enabled: true,
            exposure: McpExposure::Direct,
            description: None,
            transport: McpTransportKind::Http {
                url: "https://mcp.linear.app".into(),
                bearer_token_env_var: None,
                headers: BTreeMap::new(),
            },
            supports_oauth: true,
            live_state: McpLiveState::NeedsAuth,
            tools: Vec::new(),
            resources: false,
            auth_provider: None,
            error: None,
        };
        assert_eq!(oauth_action_scope(&global_with_override), McpScope::Global);

        let project_defined = McpServerEntry {
            defining_scope: McpScope::Project,
            has_project_override: false,
            ..global_with_override
        };
        assert_eq!(oauth_action_scope(&project_defined), McpScope::Project);
    }
}
