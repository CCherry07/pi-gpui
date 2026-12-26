//! Project trust store (`~/.pi/agent/trust.json`) aligned with `pi-rs` and Pie.
//!
//! `pi-rs` gates loading project-local resources (`.pi/settings.json`,
//! `.pi/extensions`, `.pi/skills`, `.pi/prompts`, `.pi/themes`, `.pi/SYSTEM.md`,
//! `.pi/mcp.json`, project `.agents/skills`, etc.) behind a trust decision.
//! Decisions live in `<agent_dir>/trust.json` as `{ "<canonical path>": true|false }`
//! with nearest-ancestor lookup.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::remote_path;

/// Resource entries inside `.pi/` that require project trust in `pi-rs`.
pub const TRUST_REQUIRING_RESOURCES: &[&str] = &[
    "mcp.json",
    "settings.json",
    "extensions",
    "plugins",
    "plugins.json",
    "plugins.lock",
    "agents",
    "skills",
    "prompts",
    "themes",
    "SYSTEM.md",
    "APPEND_SYSTEM.md",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustState {
    /// No trust-requiring project resources were detected.
    NotRequired,
    /// Project resources exist and no saved decision or `defaultProjectTrust = "always"` applies.
    Asked,
    /// Explicitly trusted (saved decision, session override, or `defaultProjectTrust = "always"`).
    Trusted,
    /// Explicitly untrusted for this project or an ancestor.
    Untrusted,
}

fn canonicalize_lossy(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Checks whether a local workspace contains any resource that `pi-rs` gates
/// behind project trust. Remote workspaces return `false` (checked remotely by pi).
pub fn has_trust_requiring_resources(workspace: &Path) -> bool {
    if remote_path::is_remote(workspace) {
        return false;
    }
    let canonical = canonicalize_lossy(workspace);
    let user_agents_skills = crate::sessions::home_directory()
        .map(|home| canonicalize_lossy(&home).join(".agents/skills"));

    let config_dir = canonical.join(".pi");
    if config_dir.exists() {
        for resource in TRUST_REQUIRING_RESOURCES {
            if config_dir.join(resource).exists() {
                return true;
            }
        }
    }

    let mut found_git_root = false;
    let mut cursor = canonical.as_path();
    loop {
        if !found_git_root {
            if cursor != canonical.as_path() && cursor.join(".pi/agents").exists() {
                return true;
            }
            if cursor.join(".git").exists() {
                found_git_root = true;
                if cursor.join(".hermes/skills").exists() {
                    return true;
                }
            }
        }

        let agents_skills = cursor.join(".agents/skills");
        if user_agents_skills.as_deref() != Some(agents_skills.as_path())
            && agents_skills.exists()
        {
            return true;
        }

        match cursor.parent() {
            Some(parent) if parent != cursor => cursor = parent,
            _ => return false,
        }
    }
}

/// Resolves the active `pi` agent directory (`~/.pi/agent` unless overridden).
pub fn default_agent_directory(launch: &crate::pi::Launch) -> Option<PathBuf> {
    launch
        .agent_directory()
        .or_else(|| Some(crate::sessions::home_directory()?.join(".pi/agent")))
}

pub fn trust_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("trust.json")
}

/// Reads `<agent_dir>/trust.json` into a path -> bool map.
pub fn read_store(agent_dir: &Path) -> BTreeMap<String, bool> {
    let Ok(bytes) = std::fs::read(trust_file(agent_dir)) else {
        return BTreeMap::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&bytes) else {
        return BTreeMap::new();
    };
    map.into_iter()
        .filter_map(|(key, value)| Some((key, value.as_bool()?)))
        .collect()
}

/// Nearest saved decision for `workspace` or one of its ancestors.
pub fn saved_decision(workspace: &Path, agent_dir: Option<&Path>) -> Option<(PathBuf, bool)> {
    let agent_dir = agent_dir?;
    if remote_path::is_remote(workspace) {
        return None;
    }
    let store = read_store(agent_dir);
    if store.is_empty() {
        return None;
    }
    let canonical = canonicalize_lossy(workspace);
    let mut cursor = canonical.as_path();
    loop {
        let key = cursor.to_string_lossy();
        if let Some(&decision) = store.get(key.as_ref()) {
            return Some((cursor.to_path_buf(), decision));
        }
        match cursor.parent() {
            Some(parent) if parent != cursor => cursor = parent,
            _ => return None,
        }
    }
}

/// Reads `defaultProjectTrust` from `<agent_dir>/settings.json`, defaulting to `"ask"`.
pub fn default_project_trust(agent_dir: Option<&Path>) -> String {
    let Some(agent_dir) = agent_dir else {
        return "ask".to_string();
    };
    std::fs::read(agent_dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value["defaultProjectTrust"].as_str().map(str::to_string))
        .unwrap_or_else(|| "ask".to_string())
}

/// Evaluates the UI trust state for `workspace`.
pub fn evaluate(
    workspace: &Path,
    agent_dir: Option<&Path>,
    session_override: Option<bool>,
) -> TrustState {
    if !has_trust_requiring_resources(workspace) {
        return TrustState::NotRequired;
    }
    if let Some(trusted) = session_override {
        return if trusted {
            TrustState::Trusted
        } else {
            TrustState::Untrusted
        };
    }
    if let Some((_, trusted)) = saved_decision(workspace, agent_dir) {
        return if trusted {
            TrustState::Trusted
        } else {
            TrustState::Untrusted
        };
    }
    if default_project_trust(agent_dir) == "always" {
        return TrustState::Trusted;
    }
    TrustState::Asked
}

/// CLI arguments that pin `pi-rs` trust behavior for a spawned RPC session.
pub fn launch_args(
    workspace: &Path,
    agent_dir: Option<&Path>,
    session_override: Option<bool>,
) -> Vec<String> {
    if remote_path::is_remote(workspace) {
        return Vec::new();
    }
    if let Some(trusted) = session_override {
        return vec![if trusted { "--approve" } else { "--no-approve" }.to_string()];
    }
    if let Some((_, trusted)) = saved_decision(workspace, agent_dir) {
        return vec![if trusted { "--approve" } else { "--no-approve" }.to_string()];
    }
    if default_project_trust(agent_dir) == "always" {
        return vec!["--approve".to_string()];
    }
    if has_trust_requiring_resources(workspace) {
        return vec!["--no-approve".to_string()];
    }
    Vec::new()
}

/// Persists a trust decision for `path` inside `<agent_dir>/trust.json`.
/// `None` clears the entry so ancestor / default rules apply again.
pub fn set_decision(path: &Path, agent_dir: &Path, decision: Option<bool>) -> std::io::Result<()> {
    let canonical = canonicalize_lossy(path);
    let key = canonical.to_string_lossy().into_owned();
    let mut store = read_store(agent_dir);
    match decision {
        Some(value) => {
            store.insert(key, value);
        }
        None => {
            store.remove(&key);
        }
    }
    std::fs::create_dir_all(agent_dir)?;
    let mut object = Map::new();
    for (k, v) in store {
        object.insert(k, Value::Bool(v));
    }
    let json = serde_json::to_string_pretty(&Value::Object(object))
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let target = trust_file(agent_dir);
    let tmp = agent_dir.join(format!("trust.json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, format!("{json}\n"))?;
    std::fs::rename(tmp, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pi-code-trust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detects_project_resources_and_persists_ancestor_decisions() {
        let root = temp_dir("basic");
        let agent_dir = root.join("agent");
        let parent = root.join("work");
        let project = parent.join("repo");
        std::fs::create_dir_all(&project).unwrap();

        assert!(!has_trust_requiring_resources(&project));
        assert_eq!(
            evaluate(&project, Some(&agent_dir), None),
            TrustState::NotRequired
        );
        assert!(launch_args(&project, Some(&agent_dir), None).is_empty());

        std::fs::create_dir_all(project.join(".pi")).unwrap();
        std::fs::write(project.join(".pi/settings.json"), "{}").unwrap();

        assert!(has_trust_requiring_resources(&project));
        assert_eq!(evaluate(&project, Some(&agent_dir), None), TrustState::Asked);
        assert_eq!(
            launch_args(&project, Some(&agent_dir), None),
            vec!["--no-approve"]
        );

        // Session-only override takes precedence without touching disk.
        assert_eq!(
            evaluate(&project, Some(&agent_dir), Some(true)),
            TrustState::Trusted
        );
        assert_eq!(
            launch_args(&project, Some(&agent_dir), Some(true)),
            vec!["--approve"]
        );

        // Trusting parent directory applies via nearest-ancestor lookup.
        set_decision(&parent, &agent_dir, Some(true)).unwrap();
        assert_eq!(
            evaluate(&project, Some(&agent_dir), None),
            TrustState::Trusted
        );
        assert_eq!(
            launch_args(&project, Some(&agent_dir), None),
            vec!["--approve"]
        );

        // Project-specific false overrides parent true.
        set_decision(&project, &agent_dir, Some(false)).unwrap();
        assert_eq!(
            evaluate(&project, Some(&agent_dir), None),
            TrustState::Untrusted
        );
        assert_eq!(
            launch_args(&project, Some(&agent_dir), None),
            vec!["--no-approve"]
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
