//! Git Worktree isolation manager for parallel agent sessions.
//!
//! Creates and manages isolated git worktrees under `<repo_parent>/.pi-worktrees/<repo>/<slug>`
//! so each background or parallel Pi session can edit and build on its own branch
//! without colliding with the main working tree.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub is_main: bool,
}

/// Converts a branch name like `feat/Add Auth_2` into a filesystem-safe directory slug.
pub fn sanitize_branch_slug(branch: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in branch.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        "worktree".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Parses `git worktree list --porcelain` output into structured worktree entries.
pub fn parse_porcelain(output: &str) -> Vec<WorktreeInfo> {
    let mut entries = Vec::new();
    let mut path: Option<PathBuf> = None;
    let mut head = String::new();
    let mut branch: Option<String> = None;

    let flush = |entries: &mut Vec<WorktreeInfo>,
                 path: &mut Option<PathBuf>,
                 head: &mut String,
                 branch: &mut Option<String>| {
        if let Some(p) = path.take() {
            let is_main = entries.is_empty();
            entries.push(WorktreeInfo {
                path: p,
                head: std::mem::take(head),
                branch: branch.take(),
                is_main,
            });
        }
    };

    for line in output.lines() {
        if line.trim().is_empty() {
            flush(&mut entries, &mut path, &mut head, &mut branch);
            continue;
        }
        if let Some(rest) = line.strip_prefix("worktree ") {
            flush(&mut entries, &mut path, &mut head, &mut branch);
            path = Some(PathBuf::from(rest.trim()));
        } else if let Some(rest) = line.strip_prefix("HEAD ") {
            head = rest.trim().chars().take(8).collect();
        } else if let Some(rest) = line.strip_prefix("branch ") {
            let short = rest
                .trim()
                .strip_prefix("refs/heads/")
                .unwrap_or(rest.trim());
            branch = Some(short.to_string());
        }
    }
    flush(&mut entries, &mut path, &mut head, &mut branch);
    entries
}

fn run_git_with(git: &Path, repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(git);
    command.current_dir(repo).args(args);
    crate::platform::hide_console(&mut command);
    let output = command.output().map_err(|error| error.to_string())?;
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

/// Lists all git worktrees belonging to the repository containing `workspace`.
pub fn list(workspace: &Path) -> Result<Vec<WorktreeInfo>, String> {
    list_with_git(workspace, Path::new("git"))
}

pub fn list_with_git(workspace: &Path, git: &Path) -> Result<Vec<WorktreeInfo>, String> {
    let stdout = run_git_with(git, workspace, &["worktree", "list", "--porcelain"])?;
    Ok(parse_porcelain(&stdout))
}

/// Creates a new isolated worktree for `branch_name` under
/// `<repo_parent>/.pi-worktrees/<repo_name>/<slug>`. If the branch already
/// exists locally, checks it out; otherwise creates a new branch from HEAD.
#[allow(dead_code)]
pub fn create(workspace: &Path, branch_name: &str) -> Result<PathBuf, String> {
    create_with_options(workspace, branch_name, Path::new("git"), false)
}

pub fn create_with_options(
    workspace: &Path,
    branch_name: &str,
    git: &Path,
    checkout_submodules: bool,
) -> Result<PathBuf, String> {
    let branch = branch_name.trim();
    if branch.is_empty() {
        return Err("Branch name cannot be empty.".to_string());
    }
    let root_raw = run_git_with(git, workspace, &["rev-parse", "--show-toplevel"])?;
    let root = PathBuf::from(root_raw.trim());
    let repo_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repo");
    let parent = root.parent().unwrap_or(&root);
    let slug = sanitize_branch_slug(branch);
    let base_dir = parent.join(".pi-worktrees").join(repo_name);
    std::fs::create_dir_all(&base_dir).map_err(|error| error.to_string())?;

    let mut target = base_dir.join(&slug);
    let mut suffix = 2usize;
    while target.exists() {
        target = base_dir.join(format!("{slug}-{suffix}"));
        suffix += 1;
    }

    let branch_exists = run_git_with(
        git,
        &root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok();

    let target_str = target.to_string_lossy().into_owned();
    if branch_exists {
        run_git_with(git, &root, &["worktree", "add", &target_str, branch])?;
    } else {
        run_git_with(git, &root, &["worktree", "add", "-b", branch, &target_str])?;
    }
    let created = std::fs::canonicalize(&target).unwrap_or(target);
    if checkout_submodules {
        let _ = run_git_with(
            git,
            &created,
            &["submodule", "update", "--init", "--recursive"],
        );
    }
    Ok(created)
}

/// Removes an existing non-main worktree cleanly.
#[allow(dead_code)]
pub fn remove(workspace: &Path, worktree_path: &Path) -> Result<(), String> {
    remove_with_git(workspace, worktree_path, Path::new("git"))
}

pub fn remove_with_git(
    workspace: &Path,
    worktree_path: &Path,
    git: &Path,
) -> Result<(), String> {
    let target = worktree_path.to_string_lossy().into_owned();
    run_git_with(git, workspace, &["worktree", "remove", &target])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_branch_names_into_safe_slugs() {
        assert_eq!(sanitize_branch_slug("feat/auth-v2"), "feat-auth-v2");
        assert_eq!(sanitize_branch_slug("  Fix: Bug #42! "), "fix-bug-42");
        assert_eq!(sanitize_branch_slug("///"), "worktree");
    }

    #[test]
    fn parses_git_worktree_porcelain_output() {
        let sample = "\
worktree /Users/me/repo
HEAD 1234567890abcdef1234567890abcdef12345678
branch refs/heads/main

worktree /Users/me/.pi-worktrees/repo/feat-auth
HEAD fedcba0987654321fedcba0987654321fedcba09
branch refs/heads/feat/auth

worktree /Users/me/.pi-worktrees/repo/detached
HEAD aaaaaaaabbbbbbbbccccccccddddddddeeeeeeee
detached
";
        let list = parse_porcelain(sample);
        assert_eq!(list.len(), 3);
        assert!(list[0].is_main);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[0].head, "12345678");
        assert!(!list[1].is_main);
        assert_eq!(list[1].branch.as_deref(), Some("feat/auth"));
        assert_eq!(list[2].branch, None);
    }
}
