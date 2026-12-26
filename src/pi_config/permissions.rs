//! Declarative tool permission rules (`deny` > `ask` > `allow`) and `defaultMode`
//! in `<agent_dir>/settings.json`, normalized to `pi-rs` canonical kebab-case.

use std::path::Path;

use serde_json::{Map, Value};

use super::lock::{patch_json_file, read_json_object};
use super::settings_file;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionRuleBucket {
    Deny,
    Ask,
    Allow,
}

impl PermissionRuleBucket {
    pub fn key(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionRuleSet {
    pub deny: Vec<String>,
    pub ask: Vec<String>,
    pub allow: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredPermissionsConfig {
    pub default_mode: Option<String>,
    pub rules: PermissionRuleSet,
}

impl StoredPermissionsConfig {
    fn from_root(root: &Map<String, Value>) -> Self {
        let Some(perms) = root.get("permissions").and_then(Value::as_object) else {
            return Self::default();
        };
        let default_mode = perms
            .get("defaultMode")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| normalize_mode_kebab(raw).unwrap_or(raw).to_string());
        Self {
            default_mode,
            rules: PermissionRuleSet {
                deny: parse_rule_list(perms.get("deny")),
                ask: parse_rule_list(perms.get("ask")),
                allow: parse_rule_list(perms.get("allow")),
            },
        }
    }
}

fn parse_rule_list(value: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    for entry in value.and_then(Value::as_array).into_iter().flatten() {
        let Some(rule) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if !out.iter().any(|existing| existing == rule) {
            out.push(rule.to_string());
        }
    }
    out
}

/// Normalizes camelCase, snake_case, and kebab-case permission mode tokens to
/// `pi-rs` canonical kebab-case (`settings.schema.json`).
pub fn normalize_mode_kebab(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "default" => Some("default"),
        "accept-edits" | "acceptedits" | "accept_edits" => Some("accept-edits"),
        "auto" => Some("auto"),
        "plan" => Some("plan"),
        "dont-ask" | "dontask" | "dont_ask" => Some("dont-ask"),
        "bypass" => Some("bypass"),
        _ => None,
    }
}

pub fn load(agent_dir: &Path) -> Result<StoredPermissionsConfig, String> {
    let root = read_json_object(&settings_file(agent_dir))?;
    Ok(StoredPermissionsConfig::from_root(&root))
}

pub fn set_default_mode(
    agent_dir: &Path,
    mode: Option<&str>,
) -> Result<StoredPermissionsConfig, String> {
    let normalized = match mode.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => Some(
            normalize_mode_kebab(raw)
                .ok_or_else(|| format!("unsupported permission mode: {raw}"))?,
        ),
    };
    let root = patch_json_file(&settings_file(agent_dir), |root| {
        mutate_permissions(root, |perms| match normalized {
            Some(mode) => {
                perms.insert("defaultMode".into(), Value::String(mode.into()));
            }
            None => {
                perms.remove("defaultMode");
            }
        })
    })?;
    Ok(StoredPermissionsConfig::from_root(&root))
}

pub fn add_rule(
    agent_dir: &Path,
    bucket: PermissionRuleBucket,
    rule: &str,
) -> Result<StoredPermissionsConfig, String> {
    let rule = rule.trim();
    if rule.is_empty() {
        return Err("permission rule cannot be empty".to_string());
    }
    let root = patch_json_file(&settings_file(agent_dir), |root| {
        mutate_permissions(root, |perms| {
            let mut list = parse_rule_list(perms.get(bucket.key()));
            if !list.iter().any(|existing| existing == rule) {
                list.push(rule.to_string());
            }
            perms.insert(
                bucket.key().into(),
                Value::Array(list.into_iter().map(Value::String).collect()),
            );
        })
    })?;
    Ok(StoredPermissionsConfig::from_root(&root))
}

pub fn remove_rule(
    agent_dir: &Path,
    bucket: PermissionRuleBucket,
    rule: &str,
) -> Result<StoredPermissionsConfig, String> {
    let target = rule.trim();
    let root = patch_json_file(&settings_file(agent_dir), |root| {
        mutate_permissions(root, |perms| {
            let mut list = parse_rule_list(perms.get(bucket.key()));
            list.retain(|existing| existing != target);
            if list.is_empty() {
                perms.remove(bucket.key());
            } else {
                perms.insert(
                    bucket.key().into(),
                    Value::Array(list.into_iter().map(Value::String).collect()),
                );
            }
        })
    })?;
    Ok(StoredPermissionsConfig::from_root(&root))
}

fn mutate_permissions<F>(root: &mut Map<String, Value>, mutate: F) -> Result<(), String>
where
    F: FnOnce(&mut Map<String, Value>),
{
    let mut perms = match root.get("permissions") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(existing)) => existing.clone(),
        Some(_) => return Err("permissions field in settings.json is not an object".to_string()),
    };
    mutate(&mut perms);
    for key in ["deny", "ask", "allow"] {
        if perms
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        {
            perms.remove(key);
        }
    }
    if perms.is_empty() {
        root.remove("permissions");
    } else {
        root.insert("permissions".into(), Value::Object(perms));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-perms-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalizes_camel_and_kebab_modes_and_prunes_empty_buckets() {
        assert_eq!(normalize_mode_kebab("acceptEdits"), Some("accept-edits"));
        assert_eq!(normalize_mode_kebab("accept_edits"), Some("accept-edits"));
        assert_eq!(normalize_mode_kebab("accept-edits"), Some("accept-edits"));
        assert_eq!(normalize_mode_kebab("dontAsk"), Some("dont-ask"));
        assert_eq!(normalize_mode_kebab("dont_ask"), Some("dont-ask"));
        assert_eq!(normalize_mode_kebab("dont-ask"), Some("dont-ask"));
        assert_eq!(normalize_mode_kebab("plan"), Some("plan"));
        assert_eq!(normalize_mode_kebab("default"), Some("default"));
        assert_eq!(normalize_mode_kebab("auto"), Some("auto"));
        assert_eq!(normalize_mode_kebab("bypass"), Some("bypass"));
        assert_eq!(normalize_mode_kebab("unknown"), None);

        let dir = temp_dir("normalize");
        let after_mode = set_default_mode(&dir, Some("acceptEdits")).unwrap();
        assert_eq!(after_mode.default_mode.as_deref(), Some("accept-edits"));
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(raw["permissions"]["defaultMode"], "accept-edits");

        let after_dont_ask = set_default_mode(&dir, Some("dontAsk")).unwrap();
        assert_eq!(after_dont_ask.default_mode.as_deref(), Some("dont-ask"));

        // Duplicate rules dedup cleanly.
        let cfg = add_rule(&dir, PermissionRuleBucket::Deny, "Bash(rm -rf *)").unwrap();
        assert_eq!(cfg.rules.deny, vec!["Bash(rm -rf *)"]);
        let cfg = add_rule(&dir, PermissionRuleBucket::Deny, "Bash(rm -rf *)").unwrap();
        assert_eq!(cfg.rules.deny, vec!["Bash(rm -rf *)"]);

        // Removing the last rule + clearing defaultMode prunes empty buckets and permissions object.
        let cfg = remove_rule(&dir, PermissionRuleBucket::Deny, "Bash(rm -rf *)").unwrap();
        assert!(cfg.rules.deny.is_empty());
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert!(raw["permissions"].get("deny").is_none());

        let cfg = set_default_mode(&dir, None).unwrap();
        assert_eq!(cfg, StoredPermissionsConfig::default());
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert!(raw.get("permissions").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
