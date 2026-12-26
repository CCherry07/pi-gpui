//! Empty-chat Context Strip: project switcher, Git branch selector, and
//! one-click `Local ⇄ Worktree` lazy isolation toggle.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Anchor, MouseButton, anchored, deferred, div, prelude::*, px};

use super::*;
use crate::worktree;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GitContextInfo {
    pub is_repo: bool,
    pub is_worktree: bool,
    pub branch: Option<String>,
    pub branches: Vec<String>,
    pub dirty_count: usize,
}

fn run_git_capture(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("git exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn load_git_context(workspace: &Path) -> GitContextInfo {
    if remote_path::is_remote(workspace) || !workspace.exists() {
        return GitContextInfo::default();
    }
    let Ok(in_tree) = run_git_capture(workspace, &["rev-parse", "--is-inside-work-tree"]) else {
        return GitContextInfo::default();
    };
    if in_tree.trim() != "true" {
        return GitContextInfo::default();
    }

    let branch = run_git_capture(workspace, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let branches = run_git_capture(
        workspace,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)",
            "refs/heads",
        ],
    )
    .ok()
    .map(|out| {
        out.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();

    let dirty_count = run_git_capture(workspace, &["status", "--porcelain"])
        .ok()
        .map(|out| parse_git_status_dirty_count(&out))
        .unwrap_or(0);

    let canonical_ws = std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let is_worktree = worktree::list(workspace)
        .ok()
        .and_then(|entries| {
            entries.into_iter().find(|entry| {
                let ep = std::fs::canonicalize(&entry.path).unwrap_or_else(|_| entry.path.clone());
                ep == canonical_ws
            })
        })
        .is_some_and(|entry| !entry.is_main);

    GitContextInfo {
        is_repo: true,
        is_worktree,
        branch,
        branches,
        dirty_count,
    }
}

pub(super) fn parse_git_status_dirty_count(porcelain: &str) -> usize {
    porcelain
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
}

pub(super) fn switch_git_branch(workspace: &Path, branch: &str) -> Result<(), String> {
    run_git_capture(workspace, &["checkout", branch]).map(drop)
}

/// Derives a short, filesystem-safe worktree branch name from the user's first
/// prompt (e.g. `wt/fix-login-timeout-a3f1`).
pub(super) fn derive_worktree_branch_name(prompt: &str) -> String {
    let words: Vec<String> = prompt
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(4)
        .map(|w| w.to_ascii_lowercase())
        .collect();
    let base = if words.is_empty() {
        "session".to_string()
    } else {
        worktree::sanitize_branch_slug(&words.join("-"))
    };
    let short_base: String = base.chars().take(28).collect();
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() & 0xffff)
        .unwrap_or(0);
    format!("wt/{short_base}-{suffix:04x}")
}

impl ChatView {
    pub(super) fn refresh_git_context(&mut self, cx: &mut Context<Self>) {
        if remote_path::is_remote(&self.workspace) {
            self.git_context = GitContextInfo::default();
            return;
        }
        let workspace = self.workspace.clone();
        let workspace_for_task = workspace.clone();
        let task = cx.background_spawn(async move { load_git_context(&workspace_for_task) });
        self._git_context_task = cx.spawn(async move |this, cx| {
            let info = task.await;
            this.update(cx, |this, cx| {
                if this.workspace == workspace {
                    this.git_context = info;
                    if this.git_context.is_worktree {
                        this.prefers_worktree_on_first_send = false;
                    }
                    cx.notify();
                }
            })
            .ok();
        });
    }

    pub(super) fn close_context_strip_popovers(&mut self, cx: &mut Context<Self>) {
        if self.project_picker_open || self.branch_picker_open {
            self.project_picker_open = false;
            self.branch_picker_open = false;
            cx.notify();
        }
    }

    pub(super) fn project_display_name(&self) -> String {
        self.workspace
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| sessions::display_path(&self.workspace))
    }

    pub(super) fn switch_branch(&mut self, branch: String, cx: &mut Context<Self>) {
        self.branch_picker_open = false;
        let workspace = self.workspace.clone();
        let target = branch.clone();
        let task = cx.background_spawn(async move { switch_git_branch(&workspace, &target) });
        self._git_context_task = cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.refresh_git_context(cx);
                        cx.emit(ChatEvent::Settled);
                    }
                    Err(error) => {
                        let previous_len = this.rows.len();
                        this.push_notice(
                            Tone::Error,
                            t!("context-branch-switch-failed", branch = branch, error = error),
                        );
                        this.sync_list(previous_len, Vec::new());
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Lazily isolates an armed empty session into a brand-new Git worktree on
    /// first prompt submission, then restarts `pi` there and delivers the prompt.
    pub(super) fn promote_to_worktree_and_send(
        &mut self,
        sent: String,
        kept: String,
        images: Vec<Picture>,
        cx: &mut Context<Self>,
    ) {
        if self.promoting_worktree {
            return;
        }
        let parent_workspace = self.workspace.clone();
        let branch = derive_worktree_branch_name(&kept);
        let branch_for_task = branch.clone();
        self.promoting_worktree = true;
        self.pending_prompt = true;
        self.composer.update(cx, |composer, cx| composer.clear(cx));
        cx.notify();

        let settings = crate::settings::Settings::get(cx);
        let git = settings.resolved_git_executable();
        let checkout_submodules = settings.worktree_checkout_submodules;
        let create = cx.background_spawn(async move {
            worktree::create_with_options(&parent_workspace, &branch_for_task, &git, checkout_submodules)
        });
        self._git_context_task = cx.spawn(async move |this, cx| {
            let result = create.await;
            this.update(cx, |this, cx| {
                this.promoting_worktree = false;
                match result {
                    Ok(worktree_path) => {
                        this.prefers_worktree_on_first_send = false;
                        this.workspace = worktree_path.clone();
                        this.session_file = None;
                        this.pending_first_send = Some((sent, kept, images));
                        this.refresh_trust_state();
                        this.refresh_git_context(cx);
                        let installation = this.installation.clone();
                        this.restart(installation, cx);
                        cx.emit(ChatEvent::WorktreePromoted {
                            worktree_path,
                            branch,
                        });
                    }
                    Err(error) => {
                        this.pending_prompt = false;
                        // Put text back if user hasn't started typing something else.
                        if this.composer.read(cx).text().trim().is_empty() {
                            this.composer
                                .update(cx, |composer, cx| composer.set_text(kept, cx));
                        }
                        let previous_len = this.rows.len();
                        this.push_notice(
                            Tone::Error,
                            t!("context-worktree-promote-failed", error = error),
                        );
                        this.sync_list(previous_len, Vec::new());
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Delivers a queued first prompt after lazy worktree promotion finishes
    /// booting the fresh `pi --mode rpc` process.
    pub(super) fn flush_pending_first_send(&mut self, cx: &mut Context<Self>) {
        if matches!(self.connection, Connection::Ready(_))
            && let Some((sent, kept, images)) = self.pending_first_send.take()
        {
            self.send_message(sent, kept, images, Origin::Composer, cx);
        }
    }

    pub(super) fn render_context_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.role != ChatRole::Main || !self.is_empty_landing() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let project_name = self.project_display_name();
        let is_remote = remote_path::is_remote(&self.workspace);

        let project_chip = self.render_strip_chip(
            "ctx-strip-project",
            if is_remote {
                IconName::Server
            } else {
                IconName::Folder
            },
            project_name,
            self.project_picker_open,
            true,
            Tooltip::text(sessions::display_path(&self.workspace)),
            cx.listener(|this, _, _, cx| {
                this.project_picker_open = !this.project_picker_open;
                this.branch_picker_open = false;
                cx.notify();
            }),
            cx,
        );

        let project_slot = div()
            .relative()
            .child(project_chip)
            .when(self.project_picker_open, |this| {
                let popover = self.render_project_picker_popover(cx);
                this.child(
                    div().absolute().top_0().left_0().child(
                        deferred(
                            anchored()
                                .anchor(Anchor::BottomLeft)
                                .snap_to_window_with_margin(px(8.))
                                .child(div().pb(px(6.)).child(popover)),
                        )
                        .with_priority(2),
                    ),
                )
            });

        let branch_slot = self.git_context.branch.as_ref().map(|branch| {
            let label = if self.git_context.is_worktree {
                format!("{} · {branch}", t!("context-worktree-label"))
            } else {
                branch.clone()
            };
            let tip = if self.git_context.dirty_count > 0 {
                t!(
                    "context-branch-dirty-tooltip",
                    branch = branch.clone(),
                    count = self.git_context.dirty_count
                )
            } else {
                t!("context-branch-tooltip", branch = branch.clone())
            };
            let chip = self.render_strip_chip(
                "ctx-strip-branch",
                IconName::Fork,
                label,
                self.branch_picker_open,
                true,
                Tooltip::text(tip),
                cx.listener(|this, _, _, cx| {
                    this.branch_picker_open = !this.branch_picker_open;
                    this.project_picker_open = false;
                    if this.branch_picker_open {
                        this.refresh_git_context(cx);
                    }
                    cx.notify();
                }),
                cx,
            );
            div()
                .relative()
                .child(chip)
                .when(self.branch_picker_open, |this| {
                    let popover = self.render_branch_picker_popover(branch, cx);
                    this.child(
                        div().absolute().top_0().left_0().child(
                            deferred(
                                anchored()
                                    .anchor(Anchor::BottomLeft)
                                    .snap_to_window_with_margin(px(8.))
                                    .child(div().pb(px(6.)).child(popover)),
                            )
                            .with_priority(2),
                        ),
                    )
                })
        });

        let worktree_toggle = (self.git_context.is_repo && !self.git_context.is_worktree).then(
            || {
                let armed = self.prefers_worktree_on_first_send;
                let label = if armed {
                    t!("context-worktree-label")
                } else {
                    t!("context-local-label")
                };
                let tip = if armed {
                    t!("context-worktree-armed-tooltip")
                } else {
                    t!("context-local-tooltip")
                };
                h_flex()
                    .id("ctx-strip-worktree-toggle")
                    .gap(px(5.))
                    .h(ui_px(24., cx))
                    .px(px(8.))
                    .rounded(px(999.))
                    .cursor_pointer()
                    .when(armed, |this| {
                        this.bg(colors.info_background)
                            .border_1()
                            .border_color(colors.info.opacity(0.4))
                    })
                    .when(!armed, |this| {
                        this.hover(|style| style.bg(colors.ghost_element_hover))
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .tooltip(Tooltip::text(tip))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.prefers_worktree_on_first_send = !this.prefers_worktree_on_first_send;
                        cx.notify();
                    }))
                    .child(
                        Icon::new(if armed {
                            IconName::Fork
                        } else {
                            IconName::Folder
                        })
                        .size(IconSize::XSmall)
                        .color(if armed { Color::Accent } else { Color::Muted }),
                    )
                    .child(
                        Label::new(label)
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::MEDIUM)
                            .color(if armed { Color::Accent } else { Color::Muted }),
                    )
            },
        );

        Some(
            h_flex()
                .id("composer-context-strip")
                .w_full()
                .h(ui_px(32., cx))
                .px(px(10.))
                .gap(px(6.))
                .child(project_slot)
                .children(branch_slot)
                .children(worktree_toggle)
                .child(div().flex_1())
                .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_strip_chip(
        &self,
        id: &'static str,
        icon: IconName,
        label: String,
        active: bool,
        show_chevron: bool,
        tooltip: impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        h_flex()
            .id(id)
            .gap(px(5.))
            .h(ui_px(24., cx))
            .px(px(8.))
            .rounded(px(999.))
            .cursor_pointer()
            .when(active, |this| this.bg(colors.ghost_element_selected))
            .hover(|style| style.bg(colors.ghost_element_hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .tooltip(tooltip)
            .on_click(on_click)
            .child(Icon::new(icon).size(IconSize::XSmall).color(Color::Muted))
            .child(
                Label::new(label)
                    .size(LabelSize::XSmall)
                    .weight(FontWeight::MEDIUM)
                    .color(if active { Color::Default } else { Color::Muted })
                    .truncate(),
            )
            .when(show_chevron, |this| {
                this.child(
                    Icon::new(IconName::ChevronDown)
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                )
            })
    }

    fn render_project_picker_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let known: Vec<PathBuf> = cx
            .try_global::<KnownProjects>()
            .map(|projects| projects.0.clone())
            .unwrap_or_default();

        let rows = known.into_iter().enumerate().map(|(idx, path)| {
            let is_current = path == self.workspace;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| sessions::display_path(&path));
            let switch_path = path.clone();
            ListItem::new(("ctx-proj", idx))
                .toggle_state(is_current)
                .start_slot(
                    Icon::new(if remote_path::is_remote(&path) {
                        IconName::Server
                    } else {
                        IconName::Folder
                    })
                    .size(IconSize::XSmall)
                    .color(if is_current {
                        Color::Accent
                    } else {
                        Color::Muted
                    }),
                )
                .child(Label::new(name).size(LabelSize::Small).truncate())
                .when(is_current, |this| {
                    this.end_slot(
                        Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(Color::Accent),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project_picker_open = false;
                    if switch_path != this.workspace {
                        cx.emit(ChatEvent::SwitchProject(switch_path.clone()));
                    }
                    cx.notify();
                }))
        });

        gpuicn::theme::primitives::surface::menu(
            v_flex()
                .id("context-project-popover")
                .occlude()
                .w(px(260.))
                .gap(px(2.)),
            cx.ui_theme(),
        )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_context_strip_popovers(cx)))
            .child(
                div()
                    .id("ctx-proj-list")
                    .max_h(ui_px(220., cx))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().h(px(1.)).mx(px(4.)).bg(colors.border_variant))
            .child(
                ListItem::new("ctx-proj-open-folder")
                    .start_slot(
                        Icon::new(IconName::Plus)
                            .size(IconSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(Label::new(t!("context-open-project")).size(LabelSize::Small))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.project_picker_open = false;
                        cx.emit(ChatEvent::AddProject);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_branch_picker_popover(&self, current: &str, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let dirty = self.git_context.dirty_count;
        let rows = self
            .git_context
            .branches
            .iter()
            .enumerate()
            .map(|(idx, name)| {
                let is_current = name == current;
                let branch = name.clone();
                let mut item = ListItem::new(("ctx-branch", idx))
                    .toggle_state(is_current)
                    .start_slot(
                        Icon::new(IconName::Fork)
                            .size(IconSize::XSmall)
                            .color(if is_current {
                                Color::Accent
                            } else {
                                Color::Muted
                            }),
                    )
                    .child(Label::new(name.clone()).size(LabelSize::Small).truncate())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !is_current {
                            this.switch_branch(branch.clone(), cx);
                        } else {
                            this.branch_picker_open = false;
                            cx.notify();
                        }
                    }));
                if is_current && dirty > 0 {
                    item = item.end_slot(
                        Label::new(t!("context-branch-dirty-count", count = dirty))
                            .size(LabelSize::XSmall)
                            .color(Color::Warning),
                    );
                } else if is_current {
                    item = item.end_slot(
                        Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(Color::Accent),
                    );
                }
                item
            });

        let workspace_for_wt = self.workspace.clone();
        gpuicn::theme::primitives::surface::menu(
            v_flex()
                .id("context-branch-popover")
                .occlude()
                .w(px(260.))
                .gap(px(2.)),
            cx.ui_theme(),
        )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_context_strip_popovers(cx)))
            .child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .child(
                        Label::new(t!("context-branches-header"))
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::SEMIBOLD)
                            .color(Color::Placeholder),
                    ),
            )
            .child(
                div()
                    .id("ctx-branch-list")
                    .max_h(ui_px(220., cx))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().h(px(1.)).mx(px(4.)).bg(colors.border_variant))
            .child(
                ListItem::new("ctx-branch-new-worktree")
                    .start_slot(
                        Icon::new(IconName::Fork)
                            .size(IconSize::XSmall)
                            .color(Color::Accent),
                    )
                    .child(Label::new(t!("context-new-worktree-chat")).size(LabelSize::Small))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.branch_picker_open = false;
                        cx.emit(ChatEvent::OpenWorktreeManager(workspace_for_wt.clone()));
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_clean_worktree_branch_names() {
        let name = derive_worktree_branch_name("Fix the OAuth2 login timeout bug in Rust!");
        assert!(name.starts_with("wt/fix-the-oauth2-login-"));
        assert!(name.len() <= 40);

        let empty = derive_worktree_branch_name("   ");
        assert!(empty.starts_with("wt/session-"));
    }

    #[test]
    fn counts_non_empty_porcelain_lines() {
        assert_eq!(parse_git_status_dirty_count(""), 0);
        assert_eq!(
            parse_git_status_dirty_count(" M src/chat.rs\n?? src/new.rs\n\n"),
            2
        );
    }
}
