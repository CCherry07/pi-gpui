//! Remote SSH `remote_setups` CRUD section mounted inside `Pi & Setups`.

use std::path::PathBuf;

use gpui::{AnyElement, Context, ElementId, FontWeight, div, prelude::*, px};

use super::super::SettingsWindow;
use super::super::components::settings_section;
use crate::app_bridge::{AppBridge, HubCommand, SetupInstallSnapshot};
use crate::machine::{self, Link};
use crate::remote_path;
use crate::settings::{self, Settings};
use crate::setups::{self, PiSetup};
use crate::ui::prelude::*;

pub struct RemoteSetupPatch<'a> {
    pub name: &'a str,
    pub host: &'a str,
    pub agent_dir: &'a str,
    pub executable: &'a str,
}

pub fn apply_remote_setup_edit_at(
    remote_setups: &[PiSetup],
    local_setups: &[PiSetup],
    index: usize,
    patch: RemoteSetupPatch<'_>,
) -> Result<Vec<PiSetup>, String> {
    let original_name = remote_setups
        .get(index)
        .ok_or_else(|| format!("unknown remote setup index: {index}"))?
        .name
        .to_string();
    apply_remote_setup_edit(remote_setups, local_setups, &original_name, patch)
}

/// Validates and applies an in-place edit to a remote SSH setup, preserving
/// `projects` (rewriting their host prefix if `host` changed), `env`, and `args`.
pub fn apply_remote_setup_edit(
    remote_setups: &[PiSetup],
    local_setups: &[PiSetup],
    original_name: &str,
    patch: RemoteSetupPatch<'_>,
) -> Result<Vec<PiSetup>, String> {
    let next_name = patch.name.trim();
    if next_name.is_empty() {
        return Err(t!("settings-setup-name-empty"));
    }
    let duplicate = local_setups
        .iter()
        .chain(remote_setups.iter())
        .any(|setup| {
            !setup.name.eq_ignore_ascii_case(original_name)
                && setup.name.eq_ignore_ascii_case(next_name)
        });
    if duplicate {
        return Err(t!("setups-duplicate", name = next_name));
    }
    let next_host = patch.host.trim();
    if !setups::is_host(next_host) {
        return Err(t!("settings-remote-invalid-host"));
    }

    let mut updated = remote_setups.to_vec();
    let Some(target) = updated
        .iter_mut()
        .find(|setup| setup.name.as_ref() == original_name)
    else {
        return Err(format!("unknown remote setup: {original_name}"));
    };

    target.name = next_name.to_string().into();
    if target.launch.host.as_deref() != Some(next_host) {
        for project in &mut target.projects {
            *project = remote_path::join(next_host, remote_path::there(project));
        }
        target.launch.host = Some(next_host.to_string());
    }
    let dir_trimmed = patch.agent_dir.trim();
    target.launch.agent_dir = (!dir_trimmed.is_empty()).then(|| PathBuf::from(dir_trimmed));
    let exec_trimmed = patch.executable.trim();
    target.launch.executable = (!exec_trimmed.is_empty()).then(|| PathBuf::from(exec_trimmed));
    Ok(updated)
}

pub fn render(this: &mut SettingsWindow, cx: &mut Context<SettingsWindow>) -> AnyElement {
    let settings = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();
    let setups_snapshots = this.runtime.read(cx).setups.clone();
    this.ensure_remote_setup_fields(&settings.remote_setups, cx);

    let mut rows: Vec<AnyElement> = Vec::new();
    for (idx, setup) in settings.remote_setups.iter().enumerate() {
        let name = setup.name.clone();
        let host = setup.launch.host.clone().unwrap_or_default();
        let snap = setups_snapshots
            .iter()
            .find(|s| s.is_remote && s.key.as_ref() == Some(&name));
        let count = t!("setups-projects", count = setup.projects.len());
        let (status_text, status_color) = match (
            machine::get(&host).link(),
            snap.map(|s| &s.installation),
        ) {
            (Link::Connecting, _) => (t!("remote-connecting", host = host), Color::Muted),
            (Link::Installing, _) => (t!("remote-installing", host = host), Color::Muted),
            (Link::Lost(reason), _) => (
                t!("machine-not-connected", host = host, reason = reason),
                Color::Warning,
            ),
            (_, Some(SetupInstallSnapshot::Ready(inst))) => (
                format!("pi {} · {count}", inst.version),
                Color::Success,
            ),
            (_, Some(SetupInstallSnapshot::Failed(err))) => (err.clone(), Color::Warning),
            _ => (t!("setup-checking-pi"), Color::Muted),
        };

        let host_reconnect = host.clone();
        let key_recheck = Some(name.clone());
        let name_remove = name.clone();
        let header = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(
                Icon::new(IconName::Server)
                    .size(IconSize::Small)
                    .color(Color::Accent),
            )
            .child(
                Label::new(name.to_string())
                    .size(LabelSize::Small)
                    .weight(FontWeight::SEMIBOLD),
            )
            .child(
                gpuicn::badge::Badge::new(host.clone())
                    .variant(gpuicn::badge::BadgeVariant::Secondary),
            )
            .child(div().flex_1())
            .child(
                Button::new(
                    ElementId::Name(format!("remote-reconnect-{name}").into()),
                    t!("settings-reconnect"),
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(move |_, _, cx| {
                    AppBridge::dispatch(HubCommand::ReconnectMachine(host_reconnect.clone()), cx);
                    AppBridge::dispatch(HubCommand::RecheckPi(key_recheck.clone()), cx);
                }),
            )
            .child(
                IconButton::new(
                    ElementId::Name(format!("remote-remove-{name}").into()),
                    IconName::Trash,
                )
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("setups-remove")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut updated = Settings::get(cx).remote_setups.clone();
                    updated.retain(|s| s.name != name_remove);
                    this.remote_setup_fields.clear();
                    settings::set(cx, "remote_setups", setups::remote_to_json(&updated));
                })),
            );

        let inputs_block = if let Some(fields) = this.remote_setup_fields.get(&idx) {
            let make_box = |label: String,
                            input: gpui::Entity<crate::text_input::TextInput>,
                            row_idx: usize,
                            cx: &mut Context<SettingsWindow>| {
                v_flex()
                    .flex_1()
                    .min_w(px(150.))
                    .gap(px(3.))
                    .child(
                        Label::new(label)
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder),
                    )
                    .child(
                        div()
                            .w_full()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.editor_background)
                            .on_action(cx.listener(move |this, _: &crate::chat::Submit, _, cx| {
                                this.commit_remote_setup_fields(row_idx, cx);
                            }))
                            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                                this.commit_remote_setup_fields(row_idx, cx);
                            }))
                            .child(input),
                    )
            };
            v_flex()
                .w_full()
                .gap(px(6.))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .flex_wrap()
                        .child(make_box(
                            t!("setups-field-name"),
                            fields.name.clone(),
                            idx,
                            cx,
                        ))
                        .child(make_box(
                            t!("remote-field-host"),
                            fields.host.clone(),
                            idx,
                            cx,
                        )),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .flex_wrap()
                        .child(make_box(
                            t!("setups-field-agent-dir"),
                            fields.agent_dir.clone(),
                            idx,
                            cx,
                        ))
                        .child(make_box(
                            t!("setups-field-pi"),
                            fields.executable.clone(),
                            idx,
                            cx,
                        )),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        rows.push(
            v_flex()
                .w_full()
                .gap(px(8.))
                .child(header)
                .child(inputs_block)
                .child(
                    Label::new(status_text)
                        .size(LabelSize::XSmall)
                        .color(status_color),
                )
                .into_any_element(),
        );
    }

    let add_remote_row = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(
            div()
                .w(px(240.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                    this.add_remote_setup(cx);
                }))
                .child(this.new_remote_host.clone()),
        )
        .child(
            Button::new("settings-add-remote-setup", t!("remote-new"))
                .icon(IconName::Plus)
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(|this, _, _, cx| this.add_remote_setup(cx))),
        );
    rows.push(add_remote_row.into_any_element());

    settings_section(
        "pi-remote-setups",
        t!("settings-search-ssh"),
        Some(t!("remote-about")),
        this.is_section_highlighted("pi-remote-setups"),
        rows,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pi::Launch;
    use std::path::PathBuf;

    #[test]
    fn remote_setup_edits_preserve_projects_env_and_args_and_reject_duplicate_names() {
        let local = vec![PiSetup {
            name: "Work".into(),
            ..PiSetup::default()
        }];
        let remotes = vec![PiSetup {
            name: "Mini".into(),
            launch: Launch {
                host: Some("mini".into()),
                executable: Some(PathBuf::from("/usr/local/bin/pi")),
                agent_dir: Some(PathBuf::from("~/.pi/agent")),
                env: vec![("FOO".into(), "bar".into())],
                args: vec!["--flag".into()],
            },
            projects: vec![PathBuf::from("/ssh:mini:/srv/app")],
        }];

        // Reject collision with local setup name (case-insensitive).
        assert!(
            apply_remote_setup_edit(
                &remotes,
                &local,
                "Mini",
                RemoteSetupPatch {
                    name: "work",
                    host: "mini",
                    agent_dir: "~/.pi/agent",
                    executable: "/usr/local/bin/pi",
                },
            )
            .is_err()
        );

        // Reject invalid SSH host.
        assert!(
            apply_remote_setup_edit(
                &remotes,
                &local,
                "Mini",
                RemoteSetupPatch {
                    name: "Mini",
                    host: "-oProxyCommand=bad",
                    agent_dir: "~/.pi/agent",
                    executable: "/usr/local/bin/pi",
                },
            )
            .is_err()
        );

        // Valid edit updates fields, migrates remote project host prefix, and preserves env/args.
        let updated = apply_remote_setup_edit(
            &remotes,
            &local,
            "Mini",
            RemoteSetupPatch {
                name: "BuildBox",
                host: "me@build.example.com",
                agent_dir: "~/.pi-build/agent",
                executable: "",
            },
        )
        .expect("valid remote setup edit");

        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].name.as_ref(), "BuildBox");
        assert_eq!(updated[0].launch.host.as_deref(), Some("me@build.example.com"));
        assert_eq!(
            updated[0].launch.agent_dir.as_deref(),
            Some(std::path::Path::new("~/.pi-build/agent"))
        );
        assert_eq!(updated[0].launch.executable, None);
        assert_eq!(updated[0].launch.env, vec![("FOO".into(), "bar".into())]);
        assert_eq!(updated[0].launch.args, vec!["--flag".to_string()]);
        assert_eq!(
            updated[0].projects,
            vec![PathBuf::from("/ssh:me@build.example.com:/srv/app")]
        );
    }

    #[test]
    fn index_targeted_rename_preserves_subsequent_sibling_edits() {
        let remotes = vec![PiSetup {
            name: "Mini".into(),
            launch: Launch {
                host: Some("mini".into()),
                ..Launch::default()
            },
            projects: vec![PathBuf::from("/ssh:mini:/srv/app")],
        }];
        let after_name = apply_remote_setup_edit_at(
            &remotes,
            &[],
            0,
            RemoteSetupPatch {
                name: "BuildBox",
                host: "mini",
                agent_dir: "",
                executable: "",
            },
        )
        .expect("rename by index");
        assert_eq!(after_name[0].name.as_ref(), "BuildBox");

        let after_host = apply_remote_setup_edit_at(
            &after_name,
            &[],
            0,
            RemoteSetupPatch {
                name: "BuildBox",
                host: "me@build.example.com",
                agent_dir: "",
                executable: "",
            },
        )
        .expect("subsequent sibling host edit by same index");
        assert_eq!(
            after_host[0].launch.host.as_deref(),
            Some("me@build.example.com")
        );
        assert_eq!(
            after_host[0].projects,
            vec![PathBuf::from("/ssh:me@build.example.com:/srv/app")]
        );
    }
}
