//! Git tab: Worktrees & Checkpoints, Diff Viewer, Git CLI & GitHub CLI (`gh`)
//! verification, workspace / child repository discovery, and local commit
//! identity editor modal.

use std::path::PathBuf;

use gpui::{AnyElement, Context, ElementId, FontWeight, MouseButton, Window, div, prelude::*, px};
use serde_json::json;

use crate::settings::{self, Settings, WorkspaceMode};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{settings_row, settings_section};
use crate::ui::prelude::*;

pub const MIN_CHECKPOINT_MB: u32 = 1;
pub const MAX_CHECKPOINT_MB: u32 = 50;
pub const MIN_DIFF_MAX_KB: u32 = 256;
pub const MAX_DIFF_MAX_KB: u32 = 16384;

pub fn clamp_checkpoint_mb(mb: u32) -> u32 {
    mb.clamp(MIN_CHECKPOINT_MB, MAX_CHECKPOINT_MB)
}

pub fn clamp_diff_max_kb(kb: u32) -> u32 {
    kb.clamp(MIN_DIFF_MAX_KB, MAX_DIFF_MAX_KB)
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    if this.git_env_cache.is_none() && !this.git_probing {
        this.probe_git_and_gh(cx);
    }
    this.scan_workspace_repos(false, cx);

    let current = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();

    // 1. Worktrees & Turn Checkpoints
    let workspace_mode_control = {
        use gpuicn::toggle_group::{ToggleGroup, ToggleGroupItem};
        let active = match current.default_workspace_mode {
            WorkspaceMode::Local => "local",
            WorkspaceMode::Worktree => "worktree",
        };
        ToggleGroup::new("settings-workspace-mode")
            .segmented(true)
            .value([active.to_string()])
            .item(
                ToggleGroupItem::new("ws-mode-local", "local")
                    .aria_label(t!("settings-git-mode-local"))
                    .child(t!("settings-git-mode-local")),
            )
            .item(
                ToggleGroupItem::new("ws-mode-worktree", "worktree")
                    .aria_label(t!("settings-git-mode-worktree"))
                    .child(t!("settings-git-mode-worktree")),
            )
            .on_change(|picked, _, cx| {
                if let Some(first) = picked.first() {
                    settings::set(cx, "default_workspace_mode", json!(first.as_ref()));
                }
            })
            .into_any_element()
    };

    let submodules_switch = gpuicn::switch::Switch::new("settings-worktree-submodules")
        .checked(current.worktree_checkout_submodules)
        .aria_label(t!("settings-git-submodules"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "worktree_checkout_submodules", json!(*checked));
        })
        .into_any_element();

    let worktree_section = settings_section(
        "git-worktree",
        t!("settings-git-worktree-section"),
        Some(t!("settings-git-worktree-section-about")),
        this.is_section_highlighted("git-worktree"),
        vec![
            settings_row(
                t!("settings-git-default-mode"),
                t!("settings-git-default-mode-about"),
                workspace_mode_control,
            ),
            settings_row(
                t!("settings-git-submodules"),
                t!("settings-git-submodules-about"),
                submodules_switch,
            ),
        ],
        cx,
    );

    let checkpoint_switch = gpuicn::switch::Switch::new("settings-checkpoint-enabled")
        .checked(current.checkpoint_enabled)
        .aria_label(t!("settings-git-checkpoint-enabled"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "checkpoint_enabled", json!(*checked));
        })
        .into_any_element();

    let cp_mb = clamp_checkpoint_mb(current.checkpoint_max_untracked_mb);
    let checkpoint_mb_stepper = h_flex()
        .gap(px(4.))
        .items_center()
        .child(
            IconButton::new("checkpoint-mb-down", IconName::Dash)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .disabled(cp_mb <= MIN_CHECKPOINT_MB)
                .on_click(move |_, _, cx| {
                    settings::set(
                        cx,
                        "checkpoint_max_untracked_mb",
                        json!(clamp_checkpoint_mb(cp_mb.saturating_sub(1))),
                    );
                }),
        )
        .child(
            div().w(ui_px(56., cx)).flex().justify_center().child(
                Label::new(format!("{cp_mb} MB")).size(LabelSize::Small),
            ),
        )
        .child(
            IconButton::new("checkpoint-mb-up", IconName::Plus)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .disabled(cp_mb >= MAX_CHECKPOINT_MB)
                .on_click(move |_, _, cx| {
                    settings::set(
                        cx,
                        "checkpoint_max_untracked_mb",
                        json!(clamp_checkpoint_mb(cp_mb.saturating_add(1))),
                    );
                }),
        )
        .into_any_element();

    let checkpoint_section = settings_section(
        "git-checkpoint",
        t!("settings-git-checkpoint-section"),
        Some(t!("settings-git-checkpoint-section-about")),
        this.is_section_highlighted("git-checkpoint"),
        vec![
            settings_row(
                t!("settings-git-checkpoint-enabled"),
                t!("settings-git-checkpoint-enabled-about"),
                checkpoint_switch,
            ),
            settings_row(
                t!("settings-git-checkpoint-max-mb"),
                t!("settings-git-checkpoint-max-mb-about"),
                checkpoint_mb_stepper,
            ),
        ],
        cx,
    );

    // 2. Diff Viewer
    let diff_ws_switch = gpuicn::switch::Switch::new("settings-diff-ignore-ws")
        .checked(current.diff_ignore_whitespace)
        .aria_label(t!("settings-git-diff-ignore-ws"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "diff_ignore_whitespace", json!(*checked));
        })
        .into_any_element();

    let diff_headers_switch = gpuicn::switch::Switch::new("settings-diff-raw-headers")
        .checked(current.diff_show_raw_headers)
        .aria_label(t!("settings-git-diff-raw-headers"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "diff_show_raw_headers", json!(*checked));
        })
        .into_any_element();

    let diff_wrap_switch = gpuicn::switch::Switch::new("settings-diff-wrap-lines")
        .checked(current.diff_wrap_lines)
        .aria_label(t!("settings-git-diff-wrap"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "diff_wrap_lines", json!(*checked));
        })
        .into_any_element();

    let diff_kb = clamp_diff_max_kb(current.diff_max_kb);
    let diff_kb_stepper = h_flex()
        .gap(px(4.))
        .items_center()
        .child(
            IconButton::new("diff-kb-down", IconName::Dash)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .disabled(diff_kb <= MIN_DIFF_MAX_KB)
                .on_click(move |_, _, cx| {
                    let step = if diff_kb <= 1024 { 256 } else { 1024 };
                    settings::set(
                        cx,
                        "diff_max_kb",
                        json!(clamp_diff_max_kb(diff_kb.saturating_sub(step))),
                    );
                }),
        )
        .child(
            div().w(ui_px(76., cx)).flex().justify_center().child(
                Label::new(format!("{diff_kb} KB")).size(LabelSize::Small),
            ),
        )
        .child(
            IconButton::new("diff-kb-up", IconName::Plus)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .disabled(diff_kb >= MAX_DIFF_MAX_KB)
                .on_click(move |_, _, cx| {
                    let step = if diff_kb < 1024 { 256 } else { 1024 };
                    settings::set(
                        cx,
                        "diff_max_kb",
                        json!(clamp_diff_max_kb(diff_kb.saturating_add(step))),
                    );
                }),
        )
        .into_any_element();

    let diff_section = settings_section(
        "git-diff",
        t!("settings-git-diff-section"),
        Some(t!("settings-git-diff-section-about")),
        this.is_section_highlighted("git-diff"),
        vec![
            settings_row(
                t!("settings-git-diff-ignore-ws"),
                t!("settings-git-diff-ignore-ws-about"),
                diff_ws_switch,
            ),
            settings_row(
                t!("settings-git-diff-raw-headers"),
                t!("settings-git-diff-raw-headers-about"),
                diff_headers_switch,
            ),
            settings_row(
                t!("settings-git-diff-wrap"),
                t!("settings-git-diff-wrap-about"),
                diff_wrap_switch,
            ),
            settings_row(
                t!("settings-git-diff-max-kb"),
                t!("settings-git-diff-max-kb-about"),
                diff_kb_stepper,
            ),
        ],
        cx,
    );

    // 3. Git Executable & GitHub CLI (`gh`)
    let git_status_desc = match &this.git_env_cache {
        None => t!("settings-checking"),
        Some(info) if info.available => {
            let ver = info.version.as_deref().unwrap_or("git");
            match (&info.global_name, &info.global_email) {
                (Some(name), Some(email)) => format!("{ver} · {name} <{email}>"),
                (Some(name), None) => format!("{ver} · {name}"),
                _ => ver.to_string(),
            }
        }
        Some(info) => t!(
            "settings-git-cli-missing",
            path = info.executable.display().to_string()
        ),
    };

    let git_exec_control = h_flex()
        .gap(px(6.))
        .items_center()
        .child(
            div()
                .w(px(210.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                    this.commit_git_executable(cx);
                }))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.commit_git_executable(cx);
                }))
                .child(this.git_executable_input.clone()),
        )
        .child(
            Button::new("git-verify-cli", t!("settings-git-verify"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .disabled(this.git_probing)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.commit_git_executable(cx);
                    this.probe_git_and_gh(cx);
                })),
        )
        .into_any_element();

    let gh_status_desc = match &this.gh_env_cache {
        None => t!("settings-checking"),
        Some(info) if !info.available => t!("settings-git-gh-missing"),
        Some(info) => {
            let ver = info.version.as_deref().unwrap_or("gh");
            let auth = info.account_summary.as_deref().unwrap_or(if info.authenticated {
                "authenticated"
            } else {
                "not authenticated"
            });
            format!("{ver} · {auth}")
        }
    };
    let gh_badge = match &this.gh_env_cache {
        Some(info) if info.available && info.authenticated => {
            Some(gpuicn::badge::Badge::new(t!("settings-git-gh-ready")))
        }
        Some(info) if info.available => Some(
            gpuicn::badge::Badge::new(t!("settings-git-gh-not-auth"))
                .variant(gpuicn::badge::BadgeVariant::Secondary),
        ),
        Some(_) => Some(
            gpuicn::badge::Badge::new(t!("settings-git-not-found"))
                .variant(gpuicn::badge::BadgeVariant::Outline),
        ),
        None => None,
    };

    let gh_control = h_flex()
        .gap(px(8.))
        .items_center()
        .children(gh_badge)
        .child(
            Button::new("gh-verify-cli", t!("settings-git-verify"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .disabled(this.git_probing)
                .on_click(cx.listener(|this, _, _, cx| this.probe_git_and_gh(cx))),
        )
        .into_any_element();

    let cli_section = settings_section(
        "git-cli",
        t!("settings-git-cli-section"),
        Some(t!("settings-git-cli-section-about")),
        false,
        vec![
            settings_row(
                t!("settings-git-executable"),
                git_status_desc,
                git_exec_control,
            ),
            settings_row(t!("settings-git-gh-cli"), gh_status_desc, gh_control),
        ],
        cx,
    );

    // 4. Current & Discovered Workspace Repositories + Local Commit Identity
    let active_local_ws = this
        .runtime
        .read(cx)
        .active_workspace
        .clone()
        .filter(|path| !crate::remote_path::is_remote(path));

    let mut repo_rows: Vec<AnyElement> = Vec::new();
    match &active_local_ws {
        None => {
            repo_rows.push(
                Label::new(t!("settings-git-no-local-workspace"))
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .into_any_element(),
            );
        }
        Some(ws) => {
            let ws_label = crate::sessions::display_path(ws);
            repo_rows.push(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(ws_label)
                                .size(LabelSize::XSmall)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                    )
                    .child(
                        Button::new("git-scan-repos", t!("settings-git-rescan-repos"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.scan_workspace_repos(true, cx);
                            })),
                    )
                    .into_any_element(),
            );

            if this.discovered_repos.is_empty() {
                repo_rows.push(
                    Label::new(t!("settings-git-no-repos-found"))
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .into_any_element(),
                );
            } else {
                for (idx, (repo, identity)) in this.discovered_repos.iter().enumerate() {
                    let id_summary = match identity {
                        Some(id) => match (&id.name, &id.email) {
                            (Some(n), Some(e)) => {
                                let scope = if id.local_name.is_some() || id.local_email.is_some() {
                                    t!("settings-git-identity-local-tag")
                                } else {
                                    t!("settings-git-identity-global-tag")
                                };
                                format!("{n} <{e}> ({scope})")
                            }
                            (Some(n), None) => n.clone(),
                            (None, Some(e)) => e.clone(),
                            (None, None) => t!("settings-git-identity-unset"),
                        },
                        None => t!("settings-git-identity-unset"),
                    };
                    let repo_path = repo.path.clone();
                    let label = repo.relative_label.clone();
                    let current_id = identity.clone().unwrap_or_default();
                    let branch = repo.branch.clone();
                    let is_worktree = repo.is_worktree;
                    repo_rows.push(
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .child(
                                                Label::new(label.clone())
                                                    .size(LabelSize::Small)
                                                    .weight(FontWeight::MEDIUM)
                                                    .truncate(),
                                            )
                                            .when_some(branch, |bar, br| {
                                                bar.child(
                                                    gpuicn::badge::Badge::new(br).variant(
                                                        gpuicn::badge::BadgeVariant::Secondary,
                                                    ),
                                                )
                                            })
                                            .when(is_worktree, |bar| {
                                                bar.child(
                                                    gpuicn::badge::Badge::new(t!(
                                                        "settings-git-mode-worktree"
                                                    ))
                                                    .variant(gpuicn::badge::BadgeVariant::Outline),
                                                )
                                            }),
                                    )
                                    .child(
                                        Label::new(id_summary)
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted)
                                            .truncate(),
                                    ),
                            )
                            .child(
                                Button::new(
                                    ElementId::Name(format!("git-edit-id-{idx}").into()),
                                    t!("settings-git-edit-local"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_git_identity_editor(
                                        repo_path.clone(),
                                        label.clone(),
                                        current_id.clone(),
                                        window,
                                        cx,
                                    );
                                })),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
    }

    let repos_section = settings_section(
        "git-repos",
        t!("settings-git-repos-section"),
        Some(t!("settings-git-repos-section-about")),
        false,
        repo_rows,
        cx,
    );

    let identity_modal = this
        .editing_git_identity
        .as_ref()
        .map(|editor| render_identity_editor_card(editor, cx));

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(worktree_section)
        .child(checkpoint_section)
        .child(diff_section)
        .child(cli_section)
        .child(repos_section)
        .children(identity_modal)
        .into_any_element()
}

fn render_identity_editor_card(
    editor: &crate::settings_ui::GitIdentityEditor,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let repo_display = crate::sessions::display_path(&editor.repo_path);
    let effective_hint = match (&editor.current.name, &editor.current.email) {
        (Some(n), Some(e)) => format!("{n} <{e}>"),
        _ => t!("settings-git-identity-unset"),
    };

    v_flex()
        .id("git-identity-editor-card")
        .w_full()
        .p(px(14.))
        .gap(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(colors.text_accent)
        .bg(colors.elevated_surface_background)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            Label::new(t!(
                                "settings-git-identity-modal-title",
                                repo = editor.label.clone()
                            ))
                            .size(LabelSize::Small)
                            .weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            Label::new(format!("{repo_display} · {effective_hint}"))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                )
                .child(
                    IconButton::new("git-identity-close", IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing_git_identity = None;
                            cx.notify();
                        })),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    div().w(px(90.)).child(
                        Label::new("user.name")
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.editor_background)
                        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                            this.save_git_identity(false, cx);
                        }))
                        .child(editor.name_input.clone()),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    div().w(px(90.)).child(
                        Label::new("user.email")
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.editor_background)
                        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                            this.save_git_identity(false, cx);
                        }))
                        .child(editor.email_input.clone()),
                ),
        )
        .child(
            h_flex()
                .gap(px(8.))
                .justify_end()
                .child(
                    Button::new("git-identity-clear", t!("settings-git-identity-clear"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_git_identity(true, cx);
                        })),
                )
                .child(
                    Button::new("git-identity-cancel", t!("login-cancel"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing_git_identity = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("git-identity-save", t!("settings-git-identity-save"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Filled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_git_identity(false, cx);
                        })),
                ),
        )
        .into_any_element()
}

/// Discovers the workspace root repo (if any) plus shallow child repos (`max_depth = 2`)
/// and reads each repository's effective + local commit identity.
pub fn scan_repos_blocking(
    git_executable: &std::path::Path,
    workspace: &std::path::Path,
) -> Vec<(
    crate::pi_config::git_env::DiscoveredRepo,
    Option<crate::pi_config::git_env::GitRepoIdentity>,
)> {
    let mut repos = Vec::new();
    let root_git = workspace.join(".git");
    if root_git.exists() {
        let branch = std::process::Command::new(git_executable)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .current_dir(workspace)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        repos.push(crate::pi_config::git_env::DiscoveredRepo {
            path: PathBuf::from(workspace),
            relative_label: ".".to_string(),
            branch,
            is_worktree: root_git.is_file(),
        });
    }
    repos.extend(crate::pi_config::git_env::discover_child_repos(workspace, 2));
    repos
        .into_iter()
        .map(|repo| {
            let id = crate::pi_config::git_env::read_repo_identity(git_executable, &repo.path);
            (repo, id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_git_numeric_bounds() {
        assert_eq!(clamp_checkpoint_mb(0), MIN_CHECKPOINT_MB);
        assert_eq!(clamp_checkpoint_mb(999), MAX_CHECKPOINT_MB);
        assert_eq!(clamp_checkpoint_mb(8), 8);

        assert_eq!(clamp_diff_max_kb(10), MIN_DIFF_MAX_KB);
        assert_eq!(clamp_diff_max_kb(999_999), MAX_DIFF_MAX_KB);
        assert_eq!(clamp_diff_max_kb(2048), 2048);
    }
}
