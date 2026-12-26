//! Hidden Git Ref Turn Checkpoints (`refs/pi-checkpoints/<session>/<turn>`).
//!
//! Before each user prompt in a local Git repository, captures a full working-tree
//! snapshot (tracked + untracked non-ignored files) using a temporary `GIT_INDEX_FILE`
//! so the user's `HEAD`, staging area, and `git stash` are never polluted.

use std::path::Path;
use std::process::Command;

use gpui::{FontWeight, div, prelude::*, px};

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TurnCheckpoint {
    pub ref_name: String,
    pub tree_sha: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckpointRestorePreview {
    pub row_index: usize,
    pub tree_sha: String,
    /// `(status_code, path)` pairs from `git diff --name-status`.
    pub changed_files: Vec<(String, String)>,
    pub loading: bool,
    pub restoring: bool,
}

fn sanitize_ref_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(40)
        .collect();
    if clean.is_empty() {
        "session".to_string()
    } else {
        clean
    }
}

#[allow(dead_code)]
const DEFAULT_MAX_UNTRACKED_BYTES: u64 = 25 * 1024 * 1024;

fn next_temp_index_path(prefix: &str) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "pi-code-{prefix}-{}-{}-{seq}.tmp",
        std::process::id(),
        now_ms()
    ))
}

fn git_cmd(git: &Path, workspace: &Path) -> Command {
    let mut cmd = Command::new(git);
    cmd.current_dir(workspace);
    crate::platform::hide_console(&mut cmd);
    cmd
}

/// Populates `tmp_index` with all tracked changes/deletions plus untracked
/// non-ignored files whose size is at most `max_untracked_bytes`, leaving the
/// repository's real `.git/index` completely untouched.
fn stage_snapshot_into_temp_index(
    workspace: &Path,
    git: &Path,
    tmp_index: &Path,
    max_untracked_bytes: u64,
) -> bool {
    if let Ok(index_path_out) = git_cmd(git, workspace)
        .args(["rev-parse", "--git-path", "index"])
        .output()
        && index_path_out.status.success()
    {
        let raw = String::from_utf8_lossy(&index_path_out.stdout)
            .trim()
            .to_string();
        if !raw.is_empty() {
            let candidate = PathBuf::from(&raw);
            let real_index = if candidate.is_absolute() {
                candidate
            } else {
                workspace.join(candidate)
            };
            if real_index.is_file() {
                let _ = std::fs::copy(&real_index, tmp_index);
            }
        }
    }

    // Stage all tracked modifications and deletions into the temporary index.
    let add_u_ok = git_cmd(git, workspace)
        .env("GIT_INDEX_FILE", tmp_index)
        .args(["add", "-u"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !add_u_ok {
        return false;
    }

    // Enumerate untracked non-ignored files and stage only those within the byte cap.
    let Ok(untracked_out) = git_cmd(git, workspace)
        .args(["ls-files", "--others", "--exclude-standard", "-z"])
        .output()
    else {
        return false;
    };
    if !untracked_out.status.success() {
        return false;
    }
    let eligible: Vec<String> = untracked_out
        .stdout
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .filter_map(|slice| std::str::from_utf8(slice).ok())
        .filter(|rel| {
            std::fs::symlink_metadata(workspace.join(rel))
                .is_ok_and(|meta| meta.is_file() && meta.len() <= max_untracked_bytes)
        })
        .map(str::to_string)
        .collect();

    for chunk in eligible.chunks(100) {
        let ok = git_cmd(git, workspace)
            .env("GIT_INDEX_FILE", tmp_index)
            .args(["add", "--"])
            .args(chunk)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return false;
        }
    }
    true
}

/// Captures a hidden Git tree ref for the current working directory without
/// modifying `HEAD`, the real Git index, or the stash list.
#[cfg(test)]
pub(super) fn capture_checkpoint(
    workspace: &Path,
    session_key: &str,
    turn_id: usize,
) -> Option<TurnCheckpoint> {
    capture_checkpoint_with_options(
        workspace,
        session_key,
        turn_id,
        Path::new("git"),
        DEFAULT_MAX_UNTRACKED_BYTES,
    )
}

/// Captures a hidden Git tree ref using a configurable Git executable and
/// maximum untracked file size cap.
pub(super) fn capture_checkpoint_with_options(
    workspace: &Path,
    session_key: &str,
    turn_id: usize,
    git: &Path,
    max_untracked_bytes: u64,
) -> Option<TurnCheckpoint> {
    if crate::remote_path::is_remote(workspace) || !workspace.exists() {
        return None;
    }
    let check = git_cmd(git, workspace)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()?;
    if !check.status.success() {
        return None;
    }

    let tmp_index = next_temp_index_path(&format!("idx-{turn_id}"));

    if !stage_snapshot_into_temp_index(workspace, git, &tmp_index, max_untracked_bytes) {
        let _ = std::fs::remove_file(&tmp_index);
        return None;
    }

    let write_tree = git_cmd(git, workspace)
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["write-tree"])
        .output()
        .ok();
    let _ = std::fs::remove_file(&tmp_index);

    let write_tree = write_tree.filter(|out| out.status.success())?;
    let tree_sha = String::from_utf8_lossy(&write_tree.stdout)
        .trim()
        .to_string();
    if tree_sha.is_empty() {
        return None;
    }

    let slug = sanitize_ref_segment(session_key);
    let ref_name = format!("refs/pi-checkpoints/{slug}/turn-{turn_id}");
    let updated = git_cmd(git, workspace)
        .args(["update-ref", &ref_name, &tree_sha])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    updated.then_some(TurnCheckpoint { ref_name, tree_sha })
}

/// Computes which working-tree files differ from `tree_sha` using a temp index.
#[cfg(test)]
pub(super) fn preview_restore(
    workspace: &Path,
    tree_sha: &str,
) -> Result<Vec<(String, String)>, String> {
    preview_restore_with_options(
        workspace,
        tree_sha,
        Path::new("git"),
        DEFAULT_MAX_UNTRACKED_BYTES,
    )
}

pub(super) fn preview_restore_with_options(
    workspace: &Path,
    tree_sha: &str,
    git: &Path,
    max_untracked_bytes: u64,
) -> Result<Vec<(String, String)>, String> {
    let tmp_index = next_temp_index_path("diff-idx");
    if !stage_snapshot_into_temp_index(workspace, git, &tmp_index, max_untracked_bytes) {
        let _ = std::fs::remove_file(&tmp_index);
        return Err("failed to stage working tree snapshot into temporary index".to_string());
    }
    let out = git_cmd(git, workspace)
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["diff", "--cached", "--name-status", tree_sha])
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp_index);
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let changes = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(2, '\t');
            let status = parts.next()?.trim().to_string();
            let path = parts.next()?.trim().to_string();
            (!path.is_empty()).then_some((status, path))
        })
        .collect();
    Ok(changes)
}

/// Restores the working tree to match `tree_sha` without changing `HEAD`.
#[cfg(test)]
pub(super) fn apply_restore(workspace: &Path, tree_sha: &str) -> Result<usize, String> {
    apply_restore_with_options(
        workspace,
        tree_sha,
        Path::new("git"),
        DEFAULT_MAX_UNTRACKED_BYTES,
    )
}

pub(super) fn apply_restore_with_options(
    workspace: &Path,
    tree_sha: &str,
    git: &Path,
    max_untracked_bytes: u64,
) -> Result<usize, String> {
    // Capture current changes relative to snapshot so files created after the
    // checkpoint are cleanly removed too (skipping oversized untracked files).
    let changes = preview_restore_with_options(workspace, tree_sha, git, max_untracked_bytes)?;
    let restored_count = changes.len();

    // Checkout all snapshot files directly into working tree via a temp index
    // so the user's real staged index stays untouched unless needed.
    let tmp_index = std::env::temp_dir().join(format!(
        "pi-code-restore-idx-{}-{}.tmp",
        std::process::id(),
        now_ms()
    ));
    let read_ok = git_cmd(git, workspace)
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["read-tree", tree_sha])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !read_ok {
        let _ = std::fs::remove_file(&tmp_index);
        return Err("git read-tree failed".to_string());
    }

    let checkout_out = git_cmd(git, workspace)
        .env("GIT_INDEX_FILE", &tmp_index)
        .args(["checkout-index", "-a", "-f"])
        .output()
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp_index);
            e.to_string()
        })?;
    let _ = std::fs::remove_file(&tmp_index);
    if !checkout_out.status.success() {
        return Err(String::from_utf8_lossy(&checkout_out.stderr)
            .trim()
            .to_string());
    }

    // Remove files that were added AFTER the checkpoint snapshot (`status == "A"`).
    for (status, rel_path) in &changes {
        if status.starts_with('A') {
            let full = workspace.join(rel_path);
            if full.is_file() {
                let _ = std::fs::remove_file(&full);
            }
        }
    }

    Ok(restored_count)
}

impl ChatView {
    /// Captures a hidden Git checkpoint for `row_index` asynchronously.
    pub(super) fn capture_turn_checkpoint(&mut self, row_index: usize, cx: &mut Context<Self>) {
        let settings = crate::settings::Settings::get(cx);
        if !settings.checkpoint_enabled
            || !self.git_context.is_repo
            || crate::remote_path::is_remote(&self.workspace)
        {
            return;
        }
        let git = settings.resolved_git_executable();
        let max_bytes = settings.checkpoint_max_untracked_bytes();
        let workspace = self.workspace.clone();
        let session_key = self
            .session_file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.handle.clone());
        let task = cx.background_spawn(async move {
            capture_checkpoint_with_options(&workspace, &session_key, row_index, &git, max_bytes)
        });
        cx.spawn(async move |this, cx| {
            if let Some(cp) = task.await {
                this.update(cx, |this, cx| {
                    this.turn_checkpoints.insert(row_index, cp);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Opens the restore confirmation modal for `row_index` and computes changed files.
    pub(super) fn open_checkpoint_restore(&mut self, row_index: usize, cx: &mut Context<Self>) {
        let Some(cp) = self.turn_checkpoints.get(&row_index).cloned() else {
            return;
        };
        let settings = crate::settings::Settings::get(cx);
        let git = settings.resolved_git_executable();
        let max_bytes = settings.checkpoint_max_untracked_bytes();
        self.checkpoint_restore = Some(CheckpointRestorePreview {
            row_index,
            tree_sha: cp.tree_sha.clone(),
            changed_files: Vec::new(),
            loading: true,
            restoring: false,
        });
        cx.notify();
        let workspace = self.workspace.clone();
        let tree_sha = cp.tree_sha;
        let task = cx.background_spawn(async move {
            preview_restore_with_options(&workspace, &tree_sha, &git, max_bytes)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Some(preview) = &mut this.checkpoint_restore
                    && preview.row_index == row_index
                {
                    preview.loading = false;
                    match result {
                        Ok(files) => preview.changed_files = files,
                        Err(error) => {
                            this.checkpoint_restore = None;
                            let previous_len = this.rows.len();
                            this.push_notice(
                                Tone::Error,
                                t!("checkpoint-restore-failed", error = error),
                            );
                            this.sync_list(previous_len, Vec::new());
                        }
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn confirm_checkpoint_restore(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.checkpoint_restore else {
            return;
        };
        if preview.restoring {
            return;
        }
        preview.restoring = true;
        let tree_sha = preview.tree_sha.clone();
        let workspace = self.workspace.clone();
        let settings = crate::settings::Settings::get(cx);
        let git = settings.resolved_git_executable();
        let max_bytes = settings.checkpoint_max_untracked_bytes();
        cx.notify();
        let task = cx.background_spawn(async move {
            apply_restore_with_options(&workspace, &tree_sha, &git, max_bytes)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.checkpoint_restore = None;
                let previous_len = this.rows.len();
                match result {
                    Ok(count) => {
                        this.push_notice(
                            Tone::Info,
                            t!("checkpoint-restored", count = count),
                        );
                        this.refresh_git_context(cx);
                    }
                    Err(error) => {
                        this.push_notice(
                            Tone::Error,
                            t!("checkpoint-restore-failed", error = error),
                        );
                    }
                }
                this.sync_list(previous_len, Vec::new());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_checkpoint_restore_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use gpuicn::alert_dialog::{alert_dialog_cancel, alert_dialog_with};
        use gpuicn::dialog::{
            dialog_description, dialog_footer, dialog_header, dialog_popup, dialog_title,
        };
        use gpuicn::{Button as UiButton, ButtonSize as UiButtonSize, ButtonVariant};

        let preview = self.checkpoint_restore.clone();
        let colors = cx.theme().colors.clone();
        let view = cx.entity().downgrade();
        let confirm_view = view.clone();

        alert_dialog_with(
            "checkpoint-restore-dialog",
            &self.checkpoint_dialog_handle,
            move |_, cx| {
                let Some(preview) = preview.as_ref() else {
                    return div().into_any_element();
                };
                let body: AnyElement = if preview.loading {
                    h_flex()
                        .py(px(16.))
                        .justify_center()
                        .gap(px(8.))
                        .child(Spinner::new().size(IconSize::Small).color(Color::Accent))
                        .child(
                            Label::new(t!("checkpoint-computing-diff"))
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        )
                        .into_any_element()
                } else if preview.changed_files.is_empty() {
                    div()
                        .py(px(8.))
                        .child(
                            Label::new(t!("checkpoint-no-changes"))
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        )
                        .into_any_element()
                } else {
                    let rows = preview.changed_files.iter().map(|(status, path)| {
                        let (badge, color) = match status.chars().next() {
                            Some('A') => ("−", Color::Error),
                            Some('D') => ("+", Color::Success),
                            _ => ("↺", Color::Warning),
                        };
                        h_flex()
                            .w_full()
                            .h(ui_px(24., cx))
                            .px(px(8.))
                            .gap(px(8.))
                            .child(
                                Label::new(badge)
                                    .size(LabelSize::XSmall)
                                    .weight(FontWeight::SEMIBOLD)
                                    .color(color)
                                    .monospace(),
                            )
                            .child(
                                div().flex_1().min_w(px(0.)).child(
                                    Label::new(path.clone())
                                        .size(LabelSize::XSmall)
                                        .monospace()
                                        .truncate(),
                                ),
                            )
                    });
                    div()
                        .id("checkpoint-diff-files")
                        .w_full()
                        .max_h(ui_px(200., cx))
                        .overflow_y_scroll()
                        .rounded(cx.ui_theme().radius.md)
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.panel_background)
                        .py(px(4.))
                        .children(rows)
                        .into_any_element()
                };

                dialog_popup(
                    "checkpoint-restore-popup",
                    t!("checkpoint-restore-title"),
                    cx,
                )
                .max_w(px(460.))
                .child(
                    dialog_header(cx)
                        .child(
                            h_flex().gap(px(8.)).child(
                                Icon::new(IconName::Restore)
                                    .size(IconSize::Small)
                                    .color(Color::Warning),
                            )
                            .child(
                                dialog_title("checkpoint-restore-title", cx)
                                    .child(t!("checkpoint-restore-title")),
                            ),
                        )
                        .child(
                            dialog_description("checkpoint-restore-desc", cx)
                                .child(t!("checkpoint-restore-body")),
                        ),
                )
                .child(body)
                .child(
                    dialog_footer(cx)
                        .child(
                            alert_dialog_cancel("checkpoint-cancel")
                                .size(UiButtonSize::Sm)
                                .label(t!("checkpoint-cancel")),
                        )
                        .child(
                            UiButton::new("checkpoint-confirm")
                                .variant(ButtonVariant::Default)
                                .size(UiButtonSize::Sm)
                                .disabled(preview.loading || preview.restoring)
                                .label(t!("checkpoint-confirm"))
                                .on_click(move |_, _, cx| {
                                    let _ = confirm_view
                                        .update(cx, |this, cx| this.confirm_checkpoint_restore(cx));
                                }),
                        ),
                )
                .into_any_element()
            },
            window,
            cx,
        )
        .on_open_change(move |open, _, _, cx| {
            if !open {
                let _ = view.update(cx, |this, cx| {
                    this.checkpoint_restore = None;
                    cx.notify();
                });
            }
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_and_restores_working_tree_without_touching_head() {
        let dir = std::env::temp_dir().join(format!(
            "pi-code-checkpoint-test-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let run = |args: &[&str]| {
            let status = Command::new("git")
                .current_dir(&dir)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        std::fs::write(dir.join("a.txt"), "v1\n").unwrap();
        run(&["add", "a.txt"]);
        run(&["commit", "-q", "-m", "init"]);

        // Dirty modification before user turn.
        std::fs::write(dir.join("a.txt"), "v2\n").unwrap();
        let cp = capture_checkpoint(&dir, "test-session", 0).expect("capture checkpoint");
        assert!(cp.ref_name.starts_with("refs/pi-checkpoints/"));

        // Agent edits a.txt and creates b.txt.
        std::fs::write(dir.join("a.txt"), "v3\n").unwrap();
        std::fs::write(dir.join("b.txt"), "new file\n").unwrap();

        let preview = preview_restore(&dir, &cp.tree_sha).expect("preview");
        assert_eq!(preview.len(), 2);

        let restored = apply_restore(&dir, &cp.tree_sha).expect("apply restore");
        assert_eq!(restored, 2);
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "v2\n");
        assert!(!dir.join("b.txt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_untracked_files_exceeding_max_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "pi-code-checkpoint-maxbytes-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let run = |args: &[&str]| {
            let status = Command::new("git")
                .current_dir(&dir)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        std::fs::write(dir.join("small.txt"), "base\n").unwrap();
        run(&["add", "small.txt"]);
        run(&["commit", "-q", "-m", "init"]);

        // Modify tracked file, add small untracked file (100B), and add oversized untracked file (2 MiB).
        std::fs::write(dir.join("small.txt"), "modified\n").unwrap();
        std::fs::write(dir.join("keep.txt"), vec![b'k'; 100]).unwrap();
        std::fs::write(dir.join("big.bin"), vec![0xABu8; 2 * 1024 * 1024]).unwrap();

        let index_before = std::fs::read(dir.join(".git/index")).unwrap();
        let cp = capture_checkpoint_with_options(
            &dir,
            "max-bytes-session",
            1,
            Path::new("git"),
            1024 * 1024,
        )
        .expect("capture checkpoint with options");

        let index_after = std::fs::read(dir.join(".git/index")).unwrap();
        assert_eq!(index_before, index_after, "real git index must not be modified");

        let tree_files = Command::new("git")
            .current_dir(&dir)
            .args(["ls-tree", "-r", "--name-only", &cp.tree_sha])
            .output()
            .unwrap();
        assert!(tree_files.status.success());
        let listing = String::from_utf8_lossy(&tree_files.stdout);
        let names: Vec<&str> = listing.lines().collect();
        assert!(names.contains(&"small.txt"), "tracked file missing: {names:?}");
        assert!(names.contains(&"keep.txt"), "small untracked file missing: {names:?}");
        assert!(!names.contains(&"big.bin"), "oversized untracked file should be skipped: {names:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_index_paths_are_unique_and_staging_errors_propagate() {
        let p1 = next_temp_index_path("diff-idx");
        let p2 = next_temp_index_path("diff-idx");
        assert_ne!(p1, p2, "temp index paths must be unique within the same ms");

        let dir = std::env::temp_dir().join(format!(
            "pi-code-cp-err-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let res = preview_restore_with_options(
            &dir,
            "HEAD",
            Path::new("/nonexistent/pi-code-git-binary"),
            1024,
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(res.is_err(), "staging failure must return Err");
    }
}
