//! Local Git & GitHub CLI environment inspection, shallow child repo discovery,
//! and per-repo `user.name` / `user.email` management.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitEnvInfo {
    pub executable: PathBuf,
    pub available: bool,
    pub version: Option<String>,
    pub global_name: Option<String>,
    pub global_email: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GhEnvInfo {
    pub available: bool,
    pub version: Option<String>,
    pub authenticated: bool,
    pub account_summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredRepo {
    pub path: PathBuf,
    pub relative_label: String,
    pub branch: Option<String>,
    pub is_worktree: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitRepoIdentity {
    pub name: Option<String>,
    pub email: Option<String>,
    pub local_name: Option<String>,
    pub local_email: Option<String>,
    pub origin_url: Option<String>,
}

fn run_capture(program: &Path, args: &[&str], cwd: Option<&Path>) -> Option<(bool, String)> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    crate::platform::hide_console(&mut cmd);
    let output = cmd.output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let combined = if stdout.is_empty() { stderr } else { stdout };
    Some((output.status.success(), combined))
}

fn git_get(git: &Path, cwd: Option<&Path>, args: &[&str]) -> Option<String> {
    let (ok, text) = run_capture(git, args, cwd)?;
    (ok && !text.is_empty()).then_some(text)
}

pub fn probe_git(git_executable: &Path) -> GitEnvInfo {
    let version = git_get(git_executable, None, &["--version"]);
    let available = version.is_some();
    let global_name = available
        .then(|| git_get(git_executable, None, &["config", "--global", "--get", "user.name"]))
        .flatten();
    let global_email = available
        .then(|| git_get(git_executable, None, &["config", "--global", "--get", "user.email"]))
        .flatten();
    GitEnvInfo {
        executable: git_executable.to_path_buf(),
        available,
        version,
        global_name,
        global_email,
    }
}

pub fn parse_gh_auth_summary(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| line.contains("Logged in"))
        .or_else(|| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .map(str::to_string)
}

pub fn probe_gh() -> GhEnvInfo {
    let gh = Path::new("gh");
    let version = git_get(gh, None, &["--version"])
        .and_then(|text| text.lines().next().map(str::trim).map(str::to_string));
    if version.is_none() {
        return GhEnvInfo::default();
    }
    let (authenticated, account_summary) = match run_capture(gh, &["auth", "status"], None) {
        Some((ok, text)) => (ok, parse_gh_auth_summary(&text)),
        None => (false, None),
    };
    GhEnvInfo {
        available: true,
        version,
        authenticated,
        account_summary,
    }
}

/// Shallow cycle-safe discovery of nested Git repositories under `root` up to
/// `max_depth` levels deep (typically `2`).
pub fn discover_child_repos(root: &Path, max_depth: usize) -> Vec<DiscoveredRepo> {
    let mut visited = HashSet::new();
    if let Ok(canon) = fs::canonicalize(root) {
        visited.insert(canon);
    }
    let mut repos = Vec::new();
    scan_children(root, root, 0, max_depth, &mut visited, &mut repos);
    repos.sort_by(|a, b| a.relative_label.cmp(&b.relative_label));
    repos
}

fn scan_children(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<DiscoveredRepo>,
) {
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if IGNORED_DIRS.contains(&name_str.as_ref()) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !visited.insert(canon) {
            continue;
        }
        let dot_git = path.join(".git");
        if dot_git.exists() {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(DiscoveredRepo {
                branch: read_head_branch(&dot_git),
                is_worktree: dot_git.is_file(),
                path,
                relative_label: relative,
            });
            continue;
        }
        scan_children(root, &path, depth + 1, max_depth, visited, out);
    }
}

fn read_head_branch(dot_git: &Path) -> Option<String> {
    let git_dir = if dot_git.is_dir() {
        dot_git.to_path_buf()
    } else {
        let pointer = fs::read_to_string(dot_git).ok()?;
        let rest = pointer.trim().strip_prefix("gitdir:")?.trim();
        let candidate = PathBuf::from(rest);
        if candidate.is_absolute() {
            candidate
        } else {
            dot_git.parent()?.join(candidate)
        }
    };
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_name) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(ref_name.to_string())
    } else if let Some(ref_name) = trimmed.strip_prefix("ref: ") {
        Some(ref_name.to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

pub fn read_repo_identity(git_executable: &Path, repo: &Path) -> Option<GitRepoIdentity> {
    let inside = git_get(
        git_executable,
        Some(repo),
        &["rev-parse", "--is-inside-work-tree"],
    );
    if inside.as_deref() != Some("true") {
        return None;
    }
    Some(GitRepoIdentity {
        name: git_get(git_executable, Some(repo), &["config", "--get", "user.name"]),
        email: git_get(git_executable, Some(repo), &["config", "--get", "user.email"]),
        local_name: git_get(
            git_executable,
            Some(repo),
            &["config", "--local", "--get", "user.name"],
        ),
        local_email: git_get(
            git_executable,
            Some(repo),
            &["config", "--local", "--get", "user.email"],
        ),
        origin_url: git_get(
            git_executable,
            Some(repo),
            &["config", "--get", "remote.origin.url"],
        ),
    })
}

pub fn set_local_identity(
    git_executable: &Path,
    repo: &Path,
    name: &str,
    email: &str,
) -> Result<(), String> {
    update_local_config_key(git_executable, repo, "user.name", name.trim())?;
    update_local_config_key(git_executable, repo, "user.email", email.trim())?;
    Ok(())
}

fn update_local_config_key(
    git_executable: &Path,
    repo: &Path,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let mut cmd = Command::new(git_executable);
    cmd.current_dir(repo);
    if value.is_empty() {
        cmd.args(["config", "--local", "--unset", key]);
    } else {
        cmd.args(["config", "--local", key, value]);
    }
    crate::platform::hide_console(&mut cmd);
    let output = cmd
        .output()
        .map_err(|error| format!("run git config for {key}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    // `git config --unset` exits with code 5 when the key does not exist.
    if value.is_empty() && output.status.code() == Some(5) {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() {
        format!("git config failed for {key} ({})", output.status)
    } else {
        stderr
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-git-env-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn discovers_child_repos_and_handles_symlink_cycles() {
        let root = temp_dir("discover");
        let repo_a = root.join("service-a");
        let repo_b = root.join("nested").join("service-b");
        let too_deep = root.join("a").join("b").join("c");
        fs::create_dir_all(repo_a.join(".git")).unwrap();
        fs::create_dir_all(repo_b.join(".git")).unwrap();
        fs::create_dir_all(too_deep.join(".git")).unwrap();
        // Ignored vendor directory must not be traversed.
        fs::create_dir_all(root.join("node_modules").join("dep").join(".git")).unwrap();

        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&root, root.join("loop-back"));
        }

        let found = discover_child_repos(&root, 2);
        let labels: Vec<&str> = found.iter().map(|r| r.relative_label.as_str()).collect();
        assert_eq!(labels, vec!["nested/service-b", "service-a"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_and_updates_local_git_identity() {
        let repo = temp_dir("identity");
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .expect("git init");
        assert!(status.success());

        set_local_identity(Path::new("git"), &repo, "Alice Dev", "alice@example.com").unwrap();
        let identity = read_repo_identity(Path::new("git"), &repo).unwrap();
        assert_eq!(identity.local_name.as_deref(), Some("Alice Dev"));
        assert_eq!(identity.local_email.as_deref(), Some("alice@example.com"));
        assert_eq!(identity.name.as_deref(), Some("Alice Dev"));
        assert_eq!(identity.email.as_deref(), Some("alice@example.com"));

        // Clearing local identity removes repo-local overrides.
        set_local_identity(Path::new("git"), &repo, "", "").unwrap();
        let cleared = read_repo_identity(Path::new("git"), &repo).unwrap();
        assert_eq!(cleared.local_name, None);
        assert_eq!(cleared.local_email, None);

        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn parses_gh_auth_status_logged_in_line() {
        let sample = "github.com\n  ✓ Logged in to github.com account alice (keyring)\n  - Active account: true\n";
        assert_eq!(
            parse_gh_auth_summary(sample).as_deref(),
            Some("✓ Logged in to github.com account alice (keyring)")
        );
        assert_eq!(
            parse_gh_auth_summary("\n  not logged in\n").as_deref(),
            Some("not logged in")
        );
        assert_eq!(parse_gh_auth_summary("   \n  "), None);
    }
}
