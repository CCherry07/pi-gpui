//! Pi & Setups tab: Default + local `pi_setups` CRUD, `PiFlavor` badges,
//! flavor-aware updates + output log viewer, SSH `remote_setups` slot (Task 12),
//! Trusted Projects manager, 6 Config Files (`auth.json` Reveal-only), and
//! unified RPC Diagnostics.

use std::path::PathBuf;

use gpui::{AnyElement, Context, ElementId, FontWeight, Window, div, prelude::*, px};
use serde_json::json;

use super::super::SettingsWindow;
use super::super::components::{settings_row, settings_section};
use crate::app_bridge::{AppBridge, HubCommand, SetupInstallSnapshot, SetupRuntimeSnapshot};
use crate::chat::{RpcDirection, RpcPayloadLog};
use crate::pi::{self, PiFlavor};
use crate::pi_updates;
use crate::settings::{self, Settings};
use crate::setups::{self, PiSetup, SetupKey};
use crate::trust;
use crate::ui::prelude::*;

pub fn validate_setup_name(
    candidate: &str,
    existing: &[PiSetup],
    ignore_original: Option<&str>,
) -> Result<String, String> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return Err(t!("settings-setup-name-empty"));
    }
    let duplicate = existing.iter().any(|setup| {
        let is_self = ignore_original
            .is_some_and(|orig| orig.eq_ignore_ascii_case(setup.name.as_ref()));
        !is_self && setup.name.eq_ignore_ascii_case(trimmed)
    });
    if duplicate {
        return Err(t!("setups-duplicate", name = trimmed));
    }
    Ok(trimmed.to_string())
}

fn flavor_badge(flavor: PiFlavor) -> (&'static str, gpuicn::badge::BadgeVariant) {
    match flavor {
        PiFlavor::PiRs => ("pi-rs", gpuicn::badge::BadgeVariant::Default),
        PiFlavor::UpstreamJs => ("JS pi", gpuicn::badge::BadgeVariant::Secondary),
        PiFlavor::Unknown => ("pi", gpuicn::badge::BadgeVariant::Outline),
    }
}

struct RuntimeStatusMeta {
    title: String,
    project_count: usize,
    agent_dir_display: String,
    env_count: usize,
    args_count: usize,
}

fn render_runtime_status_row(
    key: SetupKey,
    meta: RuntimeStatusMeta,
    snapshot: Option<&SetupRuntimeSnapshot>,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let RuntimeStatusMeta {
        title,
        project_count,
        agent_dir_display,
        env_count,
        args_count,
    } = meta;
    let colors = cx.theme().colors.clone();
    let key_id = key
        .as_deref()
        .unwrap_or("default")
        .to_string();

    let mut badges: Vec<AnyElement> = Vec::new();
    let mut actions: Vec<AnyElement> = Vec::new();
    let mut detail_line = agent_dir_display;

    if project_count > 0 {
        detail_line.push_str(&format!(
            " · {}",
            t!("settings-setup-projects-count", count = project_count)
        ));
    }
    if env_count > 0 {
        detail_line.push_str(&format!(" · {env_count} env"));
    }
    if args_count > 0 {
        detail_line.push_str(&format!(" · {args_count} args"));
    }

    match snapshot.map(|s| &s.installation) {
        Some(SetupInstallSnapshot::Ready(inst)) => {
            let (fl_label, fl_var) = flavor_badge(inst.flavor);
            badges.push(
                gpuicn::badge::Badge::new(fl_label)
                    .variant(fl_var)
                    .into_any_element(),
            );
            let compat = pi_updates::compatibility(inst.version);
            let ver_text = format!("v{}", inst.version);
            let ver_variant = match compat {
                pi_updates::PiCompatibility::Supported => gpuicn::badge::BadgeVariant::Secondary,
                pi_updates::PiCompatibility::Untested => gpuicn::badge::BadgeVariant::Outline,
                pi_updates::PiCompatibility::NeedsAppUpdate => {
                    gpuicn::badge::BadgeVariant::Destructive
                }
            };
            badges.push(
                gpuicn::badge::Badge::new(ver_text)
                    .variant(ver_variant)
                    .into_any_element(),
            );
            detail_line = format!(
                "{} · {}",
                crate::sessions::display_path(&inst.executable),
                detail_line
            );

            let updating = snapshot.is_some_and(|s| s.updating);
            let checking = snapshot.is_some_and(|s| s.checking_updates);
            let updates = snapshot.map(|s| s.updates.clone()).unwrap_or_default();

            let key_recheck = key.clone();
            actions.push(
                IconButton::new(
                    ElementId::Name(format!("recheck-pi-{key_id}").into()),
                    IconName::Refresh,
                )
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("setup-check-pi-again")))
                .on_click(move |_, _, cx| {
                    AppBridge::dispatch(HubCommand::RecheckPi(key_recheck.clone()), cx);
                })
                .into_any_element(),
            );

            let key_check = key.clone();
            actions.push(
                Button::new(
                    ElementId::Name(format!("check-updates-{key_id}").into()),
                    if checking {
                        t!("settings-checking")
                    } else {
                        t!("piup-check")
                    },
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .disabled(checking || updating)
                .on_click(move |_, _, cx| {
                    AppBridge::dispatch(HubCommand::CheckPiUpdates(key_check.clone()), cx);
                })
                .into_any_element(),
            );

            // Flavor-aware update actions:
            // - Upstream JS pi: self-update when available + extension updates.
            // - pi-rs: NEVER bare `pi update`; always `pi update --extensions`.
            if pi_updates::supports_self_update(inst.flavor)
                && let Some(latest_pi) = updates.pi
                && pi::supports(latest_pi)
            {
                let key_upd = key.clone();
                let lbl = format!("pi {latest_pi}");
                actions.push(
                    Button::new(
                        ElementId::Name(format!("update-pi-{key_id}").into()),
                        t!("settings-update-pi-to", version = latest_pi),
                    )
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Tinted(TintColor::Accent))
                    .disabled(updating)
                    .on_click(move |_, _, cx| {
                        AppBridge::dispatch(
                            HubCommand::RunPiUpdate {
                                key: key_upd.clone(),
                                label: lbl.clone(),
                                args: Vec::new(),
                            },
                            cx,
                        );
                    })
                    .into_any_element(),
                );
            }

            if !updates.packages.is_empty() || inst.flavor == PiFlavor::PiRs {
                let key_ext = key.clone();
                let ext_args: Vec<String> = pi_updates::update_extensions_args(inst.flavor)
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                let label = if updates.packages.is_empty() {
                    t!("settings-update-extensions")
                } else {
                    t!(
                        "settings-update-extensions-count",
                        count = updates.packages.len()
                    )
                };
                let run_label = label.clone();
                actions.push(
                    Button::new(
                        ElementId::Name(format!("update-ext-{key_id}").into()),
                        label,
                    )
                    .size(ButtonSize::Compact)
                    .style(if updates.packages.is_empty() {
                        ButtonStyle::Outlined
                    } else {
                        ButtonStyle::Tinted(TintColor::Accent)
                    })
                    .disabled(updating)
                    .on_click(move |_, _, cx| {
                        AppBridge::dispatch(
                            HubCommand::RunPiUpdate {
                                key: key_ext.clone(),
                                label: run_label.clone(),
                                args: ext_args.clone(),
                            },
                            cx,
                        );
                    })
                    .into_any_element(),
                );
            }
        }
        Some(SetupInstallSnapshot::Failed(err)) => {
            badges.push(
                gpuicn::badge::Badge::new(t!("setup-error"))
                    .variant(gpuicn::badge::BadgeVariant::Destructive)
                    .into_any_element(),
            );
            detail_line = err.clone();
            let key_recheck = key.clone();
            actions.push(
                Button::new(
                    ElementId::Name(format!("retry-pi-{key_id}").into()),
                    t!("setup-check-again"),
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(move |_, _, cx| {
                    AppBridge::dispatch(HubCommand::RecheckPi(key_recheck.clone()), cx);
                })
                .into_any_element(),
            );
        }
        _ => {
            badges.push(
                gpuicn::badge::Badge::new(t!("setup-checking-pi"))
                    .variant(gpuicn::badge::BadgeVariant::Outline)
                    .into_any_element(),
            );
        }
    }

    v_flex()
        .w_full()
        .gap(px(6.))
        .child(
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .child(
                    Label::new(title)
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD),
                )
                .children(badges)
                .child(div().flex_1())
                .children(actions),
        )
        .child(
            Label::new(detail_line)
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .border_color(colors.border_variant)
        .into_any_element()
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let settings = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();
    let (setups_snapshots, last_update_log, open_workspaces) = {
        let runtime = this.runtime.read(cx);
        (
            runtime.setups.clone(),
            runtime.last_update_log.clone(),
            runtime.workspaces.clone(),
        )
    };

    this.ensure_local_setup_fields(&settings.pi_setups, cx);

    // 1. Default Pi & Local Setups
    let mut local_rows: Vec<AnyElement> = Vec::new();
    let default_launch = settings.launch(&None);
    let default_dir = crate::pi_config::resolve_agent_dir(&default_launch)
        .map(|p| crate::sessions::display_path(&p))
        .unwrap_or_else(|| "~/.pi/agent".to_string());
    let default_projects = open_workspaces
        .iter()
        .filter(|ws| !crate::remote_path::is_remote(ws) && settings.setup_key(ws).is_none())
        .count();
    let default_snap = setups_snapshots.iter().find(|s| s.key.is_none());
    local_rows.push(render_runtime_status_row(
        None,
        RuntimeStatusMeta {
            title: t!("settings-setup-default"),
            project_count: default_projects,
            agent_dir_display: default_dir,
            env_count: 0,
            args_count: 0,
        },
        default_snap,
        cx,
    ));

    for setup in &settings.pi_setups {
        let name = setup.name.clone();
        let snap = setups_snapshots
            .iter()
            .find(|s| s.key.as_ref() == Some(&name));
        let agent_display = crate::pi_config::resolve_agent_dir(&setup.launch)
            .map(|p| crate::sessions::display_path(&p))
            .unwrap_or_else(|| "~/.pi/agent".to_string());
        let header = render_runtime_status_row(
            Some(name.clone()),
            RuntimeStatusMeta {
                title: name.to_string(),
                project_count: setup.projects.len(),
                agent_dir_display: agent_display,
                env_count: setup.launch.env.len(),
                args_count: setup.launch.args.len(),
            },
            snap,
            cx,
        );

        let name_for_remove = name.clone();
        let edit_row = if let Some((exec_in, dir_in)) = this.local_setup_fields.get(name.as_ref()) {
            let n1 = name.clone();
            let n2 = name.clone();
            let n3 = name.clone();
            let n4 = name.clone();
            h_flex()
                .w_full()
                .gap(px(8.))
                .flex_wrap()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.editor_background)
                        .on_action(cx.listener(move |this, _: &crate::chat::Submit, _, cx| {
                            this.commit_local_setup_fields(&n1, cx);
                        }))
                        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                            this.commit_local_setup_fields(&n2, cx);
                        }))
                        .child(exec_in.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.editor_background)
                        .on_action(cx.listener(move |this, _: &crate::chat::Submit, _, cx| {
                            this.commit_local_setup_fields(&n3, cx);
                        }))
                        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                            this.commit_local_setup_fields(&n4, cx);
                        }))
                        .child(dir_in.clone()),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("remove-local-setup-{name}").into()),
                        t!("settings-remove"),
                    )
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut updated = Settings::get(cx).pi_setups.clone();
                        updated.retain(|s| s.name != name_for_remove);
                        settings::set(cx, "pi_setups", setups::to_json(&updated));
                        if this.selected_setup.as_ref() == Some(&name_for_remove) {
                            this.selected_setup = None;
                        }
                        cx.notify();
                    })),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        local_rows.push(v_flex().w_full().gap(px(8.)).child(header).child(edit_row).into_any_element());
    }

    if let Some((_, ref log_text, ok)) = last_update_log {
        let log_copy = log_text.clone();
        let show = this.show_update_log;
        local_rows.push(
            v_flex()
                .w_full()
                .gap(px(6.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            gpuicn::badge::Badge::new(if ok {
                                t!("settings-update-log-ok")
                            } else {
                                t!("settings-update-log-failed")
                            })
                            .variant(if ok {
                                gpuicn::badge::BadgeVariant::Secondary
                            } else {
                                gpuicn::badge::BadgeVariant::Destructive
                            }),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new(
                                "toggle-update-log",
                                if show {
                                    t!("settings-hide-log")
                                } else {
                                    t!("settings-view-update-log")
                                },
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_update_log = !this.show_update_log;
                                cx.notify();
                            })),
                        ),
                )
                .when(show, |container| {
                    container.child(
                        div()
                            .id("update-log-box")
                            .w_full()
                            .max_h(ui_px(180., cx))
                            .overflow_y_scroll()
                            .p(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(colors.border_variant)
                            .bg(colors.code_block_background)
                            .font_family(settings.buffer_font_family.clone())
                            .text_size(ui_px(11., cx))
                            .text_color(colors.text_muted)
                            .child(log_copy),
                    )
                })
                .into_any_element(),
        );
    }

    // Add new local setup form
    let add_form = h_flex()
        .w_full()
        .gap(px(8.))
        .flex_wrap()
        .items_center()
        .child(
            div()
                .w(px(140.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .child(this.new_setup_name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(160.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .child(this.new_setup_exec.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(160.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .child(this.new_setup_agent_dir.clone()),
        )
        .child(
            Button::new("add-local-setup-btn", t!("settings-add-setup"))
                .icon(IconName::Plus)
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(|this, _, _, cx| this.add_local_setup(cx))),
        );
    local_rows.push(add_form.into_any_element());

    let local_section = settings_section(
        "pi-local-setups",
        t!("settings-search-setups"),
        Some(t!("settings-local-setups-about")),
        this.is_section_highlighted("pi-local-setups"),
        local_rows,
        cx,
    );

    // 2. Remote SSH Setups (migrated from hub/remote_setups.rs)
    let remote_section = super::remote_setups_section::render(this, cx);

    // 3. Trusted Projects (`<agent_dir>/trust.json`)
    let agent_dir = this.selected_agent_dir(cx);
    let mut trust_rows: Vec<AnyElement> = Vec::new();
    if let Some(ref dir) = agent_dir {
        let store = trust::read_store(dir);
        if store.is_empty() {
            trust_rows.push(
                Label::new(t!("settings-trust-empty"))
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .into_any_element(),
            );
        } else {
            for (path_str, trusted) in store {
                let path_buf = PathBuf::from(&path_str);
                let dir_trust = dir.clone();
                let dir_untrust = dir.clone();
                let dir_forget = dir.clone();
                let p_trust = path_buf.clone();
                let p_untrust = path_buf.clone();
                let p_forget = path_buf.clone();
                trust_rows.push(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(crate::sessions::display_path(&path_buf))
                                    .size(LabelSize::Small)
                                    .truncate(),
                            ),
                        )
                        .child(
                            gpuicn::badge::Badge::new(if trusted {
                                t!("settings-trusted")
                            } else {
                                t!("settings-untrusted")
                            })
                            .variant(if trusted {
                                gpuicn::badge::BadgeVariant::Secondary
                            } else {
                                gpuicn::badge::BadgeVariant::Destructive
                            }),
                        )
                        .child(
                            Button::new(
                                ElementId::Name(format!("trust-toggle-{path_str}").into()),
                                if trusted {
                                    t!("settings-untrust-action")
                                } else {
                                    t!("settings-trust-action")
                                },
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let target_dir = if trusted { &dir_untrust } else { &dir_trust };
                                let target_path = if trusted { &p_untrust } else { &p_trust };
                                if let Err(err) =
                                    trust::set_decision(target_path, target_dir, Some(!trusted))
                                {
                                    this.notice = Some((err.to_string(), Color::Error));
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            IconButton::new(
                                ElementId::Name(format!("trust-forget-{path_str}").into()),
                                IconName::Trash,
                            )
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text(t!("settings-forget-trust")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Err(err) = trust::set_decision(&p_forget, &dir_forget, None)
                                {
                                    this.notice = Some((err.to_string(), Color::Error));
                                }
                                cx.notify();
                            })),
                        )
                        .into_any_element(),
                );
            }
        }
    }
    let trust_section = settings_section(
        "pi-trust",
        t!("settings-search-trust"),
        Some(t!("settings-trust-about")),
        this.is_section_highlighted("pi-trust"),
        trust_rows,
        cx,
    );

    // 4. Configuration Files (6 files; auth.json strictly Reveal-only!) + Unified RPC Diagnostics
    let mut diag_rows: Vec<AnyElement> = Vec::new();
    if let Some(ref dir) = agent_dir {
        for (file_label, path, previewable) in crate::pi_config::config_files(dir) {
            let exists = path.exists();
            let path_reveal = path.clone();
            let path_preview = path.clone();
            let mut controls = h_flex().gap(px(6.)).items_center();
            if previewable {
                controls = controls.child(
                    Button::new(
                        ElementId::Name(format!("cfg-preview-{file_label}").into()),
                        t!("settings-preview-json"),
                    )
                    .icon(IconName::File)
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .disabled(!exists)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file_preview(file_label, path_preview.clone(), window, cx);
                    })),
                );
            } else {
                controls = controls.child(
                    gpuicn::badge::Badge::new(t!("settings-reveal-only"))
                        .variant(gpuicn::badge::BadgeVariant::Outline),
                );
            }
            controls = controls.child(
                IconButton::new(
                    ElementId::Name(format!("cfg-reveal-{file_label}").into()),
                    IconName::FolderOpen,
                )
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("inspector-open-in-finder")))
                .on_click(move |_, _, _| {
                    if path_reveal.exists() {
                        crate::platform::reveal_in_file_manager(&path_reveal);
                    } else if let Some(parent) = path_reveal.parent() {
                        let _ = std::fs::create_dir_all(parent);
                        crate::platform::reveal_in_file_manager(parent);
                    }
                }),
            );
            diag_rows.push(settings_row(
                file_label,
                crate::sessions::display_path(&path),
                controls.into_any_element(),
            ));
        }
    }

    let recording = settings.record_rpc_payloads;
    let rpc_entries = RpcPayloadLog::snapshot();
    let rpc_count = rpc_entries.len();
    let show_rpc = this.show_rpc_log;
    diag_rows.push(settings_row(
        t!("settings-rpc-recording"),
        t!("settings-rpc-recording-about"),
        h_flex()
            .gap(px(6.))
            .items_center()
            .child(
                gpuicn::badge::Badge::new(format!("{rpc_count} / 200"))
                    .variant(gpuicn::badge::BadgeVariant::Secondary),
            )
            .child(
                Button::new(
                    "toggle-rpc-recording",
                    if recording {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .style(if recording {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    let next = !recording;
                    RpcPayloadLog::set_recording(next);
                    settings::set(cx, "record_rpc_payloads", json!(next));
                }),
            )
            .child(
                Button::new(
                    "toggle-rpc-log-viewer",
                    if show_rpc {
                        t!("settings-hide-log")
                    } else {
                        t!("settings-view-payload-log")
                    },
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_rpc_log = !this.show_rpc_log;
                    cx.notify();
                })),
            )
            .child(
                Button::new("clear-rpc-log", t!("settings-clear"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .disabled(rpc_count == 0)
                    .on_click(cx.listener(|_, _, _, cx| {
                        RpcPayloadLog::clear_global();
                        cx.notify();
                    })),
            )
            .into_any_element(),
    ));

    if show_rpc {
        let log_body = if rpc_entries.is_empty() {
            t!("settings-rpc-log-empty")
        } else {
            rpc_entries
                .iter()
                .rev()
                .map(|entry| {
                    let dir = match entry.direction {
                        RpcDirection::In => "IN ",
                        RpcDirection::Out => "OUT",
                    };
                    format!("[{dir}] [{}] {}", entry.session, entry.payload)
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let copy_body = log_body.clone();
        diag_rows.push(
            v_flex()
                .w_full()
                .gap(px(6.))
                .child(
                    h_flex()
                        .justify_end()
                        .child(
                            Button::new("copy-rpc-log", t!("setup-copy"))
                                .icon(IconName::Copy)
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(move |_, _, cx| {
                                    crate::platform::write_clipboard(cx, copy_body.clone());
                                }),
                        ),
                )
                .child(
                    div()
                        .id("rpc-payload-log-box")
                        .w_full()
                        .max_h(ui_px(240., cx))
                        .overflow_y_scroll()
                        .p(px(8.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.code_block_background)
                        .font_family(settings.buffer_font_family.clone())
                        .text_size(ui_px(11., cx))
                        .text_color(colors.text_muted)
                        .child(log_body),
                )
                .into_any_element(),
        );
    }

    let diag_section = settings_section(
        "pi-diagnostics",
        t!("settings-search-rpc"),
        Some(t!("settings-diagnostics-about")),
        this.is_section_highlighted("pi-diagnostics"),
        diag_rows,
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(local_section)
        .child(remote_section)
        .child(trust_section)
        .child(diag_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn auth_json_is_never_previewable() {
        let files = crate::pi_config::config_files(Path::new("/tmp/fake-agent"));
        assert_eq!(files.len(), 7);
        assert!(files.iter().any(|(name, _, previewable)| *name == "budget.json" && *previewable));
        let auth = files.iter().find(|(name, _, _)| *name == "auth.json").unwrap();
        assert!(!auth.2, "auth.json must NEVER be previewable");
        for (name, _, previewable) in &files {
            if *name != "auth.json" {
                assert!(*previewable, "{name} should be previewable");
            }
        }
    }

    #[test]
    fn setup_name_validation_rejects_empty_and_case_insensitive_duplicates() {
        let existing = vec![
            PiSetup {
                name: "Work".into(),
                ..PiSetup::default()
            },
            PiSetup {
                name: "Staging".into(),
                ..PiSetup::default()
            },
        ];
        assert!(validate_setup_name("   ", &existing, None).is_err());
        assert!(validate_setup_name("work", &existing, None).is_err());
        assert!(validate_setup_name("WORK", &existing, Some("Staging")).is_err());
        assert_eq!(
            validate_setup_name("Work", &existing, Some("Work")).as_deref(),
            Ok("Work")
        );
        assert_eq!(
            validate_setup_name("  Personal  ", &existing, None).as_deref(),
            Ok("Personal")
        );
    }
}
