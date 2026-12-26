//! Session queue modes (`steeringMode`, `followUpMode`), auto-compaction, and
//! auto-retry settings in `<agent_dir>/settings.json`.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::lock::{patch_json_file, read_json_object};
use super::settings_file;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueMode {
    #[default]
    OneAtATime,
    All,
}

impl QueueMode {
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::OneAtATime => "one-at-a-time",
            Self::All => "all",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim() {
            "one-at-a-time" => Some(Self::OneAtATime),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModes {
    pub steering_mode: QueueMode,
    pub follow_up_mode: QueueMode,
    pub compaction_enabled: bool,
    pub compaction_reserve_tokens: u64,
    pub compaction_keep_recent_tokens: u64,
    pub retry_enabled: bool,
    pub retry_max_retries: u32,
    pub retry_base_delay_ms: u64,
}

impl Default for AgentModes {
    fn default() -> Self {
        Self {
            steering_mode: QueueMode::OneAtATime,
            follow_up_mode: QueueMode::OneAtATime,
            compaction_enabled: true,
            compaction_reserve_tokens: 16384,
            compaction_keep_recent_tokens: 20000,
            retry_enabled: true,
            retry_max_retries: 3,
            retry_base_delay_ms: 2000,
        }
    }
}

impl AgentModes {
    fn from_root(root: &Map<String, Value>) -> Self {
        let defaults = Self::default();
        let compaction = root.get("compaction").and_then(Value::as_object);
        let retry = root.get("retry").and_then(Value::as_object);
        Self {
            steering_mode: root
                .get("steeringMode")
                .and_then(Value::as_str)
                .and_then(QueueMode::from_wire)
                .unwrap_or(defaults.steering_mode),
            follow_up_mode: root
                .get("followUpMode")
                .and_then(Value::as_str)
                .and_then(QueueMode::from_wire)
                .unwrap_or(defaults.follow_up_mode),
            compaction_enabled: compaction
                .and_then(|c| c.get("enabled"))
                .and_then(Value::as_bool)
                .unwrap_or(defaults.compaction_enabled),
            compaction_reserve_tokens: compaction
                .and_then(|c| c.get("reserveTokens"))
                .and_then(Value::as_u64)
                .unwrap_or(defaults.compaction_reserve_tokens),
            compaction_keep_recent_tokens: compaction
                .and_then(|c| c.get("keepRecentTokens"))
                .and_then(Value::as_u64)
                .unwrap_or(defaults.compaction_keep_recent_tokens),
            retry_enabled: retry
                .and_then(|r| r.get("enabled"))
                .and_then(Value::as_bool)
                .unwrap_or(defaults.retry_enabled),
            retry_max_retries: retry
                .and_then(|r| r.get("maxRetries"))
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(defaults.retry_max_retries),
            retry_base_delay_ms: retry
                .and_then(|r| r.get("baseDelayMs"))
                .and_then(Value::as_u64)
                .unwrap_or(defaults.retry_base_delay_ms),
        }
    }
}

pub fn load(agent_dir: &Path) -> Result<AgentModes, String> {
    let root = read_json_object(&settings_file(agent_dir))?;
    Ok(AgentModes::from_root(&root))
}

pub fn save(agent_dir: &Path, modes: &AgentModes) -> Result<AgentModes, String> {
    let root = patch_json_file(&settings_file(agent_dir), |root| {
        root.insert(
            "steeringMode".into(),
            Value::String(modes.steering_mode.as_wire().into()),
        );
        root.insert(
            "followUpMode".into(),
            Value::String(modes.follow_up_mode.as_wire().into()),
        );

        let mut compaction = match root.get("compaction") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(existing)) => existing.clone(),
            Some(_) => return Err("compaction field in settings.json is not an object".into()),
        };
        compaction.insert("enabled".into(), json!(modes.compaction_enabled));
        compaction.insert(
            "reserveTokens".into(),
            json!(modes.compaction_reserve_tokens),
        );
        compaction.insert(
            "keepRecentTokens".into(),
            json!(modes.compaction_keep_recent_tokens),
        );
        root.insert("compaction".into(), Value::Object(compaction));

        let mut retry = match root.get("retry") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(existing)) => existing.clone(),
            Some(_) => return Err("retry field in settings.json is not an object".into()),
        };
        retry.insert("enabled".into(), json!(modes.retry_enabled));
        retry.insert("maxRetries".into(), json!(modes.retry_max_retries));
        retry.insert("baseDelayMs".into(), json!(modes.retry_base_delay_ms));
        root.insert("retry".into(), Value::Object(retry));
        Ok(())
    })?;
    Ok(AgentModes::from_root(&root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-modes-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip_preserves_sibling_compaction_and_retry_keys() {
        let dir = temp_dir("siblings");
        fs::write(
            dir.join("settings.json"),
            r#"{
  "compaction": {
    "enabled": true,
    "modelOverrides": { "anthropic/claude-sonnet": { "reserveTokens": 4096 } }
  },
  "retry": {
    "enabled": true,
    "provider": { "timeoutMs": 30000 }
  }
}"#,
        )
        .unwrap();

        let next = AgentModes {
            steering_mode: QueueMode::All,
            follow_up_mode: QueueMode::OneAtATime,
            compaction_enabled: false,
            compaction_reserve_tokens: 8192,
            compaction_keep_recent_tokens: 12000,
            retry_enabled: false,
            retry_max_retries: 5,
            retry_base_delay_ms: 1500,
        };
        let saved = save(&dir, &next).unwrap();
        assert_eq!(saved, next);
        assert_eq!(load(&dir).unwrap(), next);

        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(
            raw["compaction"]["modelOverrides"]["anthropic/claude-sonnet"]["reserveTokens"],
            json!(4096)
        );
        assert_eq!(raw["retry"]["provider"]["timeoutMs"], json!(30000));

        let _ = fs::remove_dir_all(&dir);
    }
}
