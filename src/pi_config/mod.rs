//! Local `pi` configuration store (`<agent_dir>/settings.json`, etc.).
//!
//! All writes acquire an exclusive OS advisory file lock on `<path>.lock` and
//! replace the target atomically while preserving unrelated JSON keys.
//! Remote SSH setups are explicitly excluded (`resolve_agent_dir` returns
//! `None` when `launch.host.is_some()`).

pub mod budget;
pub mod defaults;
pub mod features;
pub mod git_env;
pub mod lock;
pub mod mcp;
pub mod modes;
pub mod permissions;
pub mod plugins;
pub mod project_insights;
pub mod providers;
pub mod skills;

use std::path::{Path, PathBuf};

use crate::pi::Launch;

/// Resolves the local agent directory for `launch`. Returns `None` for remote
/// SSH launches or when the home directory cannot be determined.
pub fn resolve_agent_dir(launch: &Launch) -> Option<PathBuf> {
    if launch.host.is_some() {
        return None;
    }
    let dir = launch.agent_directory()?;
    let text = dir.to_string_lossy();
    if text == "~" || text.starts_with("~/") || text.starts_with("~\\") {
        Some(crate::setups::expand(&text))
    } else {
        Some(dir)
    }
}

/// Path to `<agent_dir>/settings.json`.
pub fn settings_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("settings.json")
}

/// Path to `<agent_dir>/workspaces.json`.
pub fn workspaces_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("workspaces.json")
}

/// Well-known configuration files in `<agent_dir>`: `(label, path, previewable)`.
/// `auth.json` is never previewable (`APP_PRINCIPLES.md` §4).
pub fn config_files(agent_dir: &Path) -> Vec<(&'static str, PathBuf, bool)> {
    vec![
        ("settings.json", agent_dir.join("settings.json"), true),
        ("models.json", agent_dir.join("models.json"), true),
        ("mcp.json", agent_dir.join("mcp.json"), true),
        ("keybindings.json", agent_dir.join("keybindings.json"), true),
        ("trust.json", agent_dir.join("trust.json"), true),
        ("budget.json", agent_dir.join("budget.json"), true),
        ("auth.json", agent_dir.join("auth.json"), false),
    ]
}
