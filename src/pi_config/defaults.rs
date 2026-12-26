//! Default model and thinking level stored in `<agent_dir>/settings.json`.

use std::path::Path;

use serde_json::{Map, Value};

use super::lock::{patch_json_file, read_json_object};
use super::settings_file;

pub const THINKING_LEVELS: &[&str] = &["off", "minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentDefaults {
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub default_thinking_level: Option<String>,
}

impl AgentDefaults {
    fn from_map(map: &Map<String, Value>) -> Self {
        let string = |key: &str| {
            map.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        Self {
            default_provider: string("defaultProvider"),
            default_model: string("defaultModel"),
            default_thinking_level: string("defaultThinkingLevel"),
        }
    }
}

pub fn load(agent_dir: &Path) -> Result<AgentDefaults, String> {
    let map = read_json_object(&settings_file(agent_dir))?;
    Ok(AgentDefaults::from_map(&map))
}

pub fn set_thinking_level(agent_dir: &Path, level: Option<&str>) -> Result<AgentDefaults, String> {
    let normalized = match level.map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(raw) => {
            let matched = THINKING_LEVELS
                .iter()
                .copied()
                .find(|candidate| candidate.eq_ignore_ascii_case(raw))
                .ok_or_else(|| format!("unsupported thinking level: {raw}"))?;
            Some(matched)
        }
    };
    let map = patch_json_file(&settings_file(agent_dir), |root| {
        match normalized {
            Some(level) => {
                root.insert("defaultThinkingLevel".into(), Value::String(level.into()));
            }
            None => {
                root.remove("defaultThinkingLevel");
            }
        }
        Ok(())
    })?;
    Ok(AgentDefaults::from_map(&map))
}

pub fn set_default_model(
    agent_dir: &Path,
    model: Option<(&str, &str)>,
) -> Result<AgentDefaults, String> {
    let normalized = match model {
        None => None,
        Some((provider, model_id)) => {
            let provider = provider.trim();
            let model_id = model_id.trim();
            if provider.is_empty() || model_id.is_empty() {
                return Err("default provider and model must be non-empty".to_string());
            }
            Some((provider.to_string(), model_id.to_string()))
        }
    };
    let map = patch_json_file(&settings_file(agent_dir), |root| {
        match normalized {
            Some((provider, model_id)) => {
                root.insert("defaultProvider".into(), Value::String(provider));
                root.insert("defaultModel".into(), Value::String(model_id));
            }
            None => {
                root.remove("defaultProvider");
                root.remove("defaultModel");
            }
        }
        Ok(())
    })?;
    Ok(AgentDefaults::from_map(&map))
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
            "pi-code-defaults-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip_and_clear_to_pi_default() {
        let dir = temp_dir("roundtrip");
        assert_eq!(load(&dir).unwrap(), AgentDefaults::default());

        let updated = set_default_model(&dir, Some(("anthropic", "claude-sonnet-4-6"))).unwrap();
        assert_eq!(updated.default_provider.as_deref(), Some("anthropic"));
        assert_eq!(updated.default_model.as_deref(), Some("claude-sonnet-4-6"));

        let updated = set_thinking_level(&dir, Some("high")).unwrap();
        assert_eq!(updated.default_thinking_level.as_deref(), Some("high"));

        let loaded = load(&dir).unwrap();
        assert_eq!(loaded, updated);

        // Offline reset back to Pi defaults (removes keys cleanly).
        let cleared_model = set_default_model(&dir, None).unwrap();
        assert_eq!(cleared_model.default_provider, None);
        assert_eq!(cleared_model.default_model, None);
        assert_eq!(cleared_model.default_thinking_level.as_deref(), Some("high"));

        let cleared_all = set_thinking_level(&dir, None).unwrap();
        assert_eq!(cleared_all, AgentDefaults::default());

        let _ = fs::remove_dir_all(&dir);
    }
}
