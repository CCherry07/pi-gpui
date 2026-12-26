//! Scoped first-party `pi-rs` feature flags (`Global` / `Project` / `Workspace`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::pi_config::lock::{
    default_lock_path, patch_json_file, patch_json_value_file, read_json_object, read_json_value,
};
use crate::pi_config::{settings_file, workspaces_file};
use crate::trust::{self, TrustState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureDescriptor {
    pub key: &'static str,
    pub default_enabled: bool,
}

pub const FIRST_PARTY_FEATURES: &[FeatureDescriptor; 7] = &[
    FeatureDescriptor { key: "skills", default_enabled: true },
    FeatureDescriptor { key: "promptTemplates", default_enabled: true },
    FeatureDescriptor { key: "sessionTransfer", default_enabled: true },
    FeatureDescriptor { key: "memory", default_enabled: false },
    FeatureDescriptor { key: "subagents", default_enabled: false },
    FeatureDescriptor { key: "schedule", default_enabled: false },
    FeatureDescriptor { key: "hashline", default_enabled: false },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeatureScope {
    Global,
    Project,
    Workspace(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureSource {
    Default,
    Global,
    Project,
    Workspace,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectiveFeature {
    pub key: &'static str,
    pub default_enabled: bool,
    pub effective: bool,
    pub source: FeatureSource,
    pub global_override: Option<bool>,
    pub second_layer_override: Option<bool>,
    pub overridden_by_higher_scope: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeaturesSnapshot {
    pub second_scope: Option<FeatureScope>,
    pub project_trust: TrustState,
    pub features: Vec<EffectiveFeature>,
    pub global_path: PathBuf,
    pub second_path: Option<PathBuf>,
}

fn validate_feature_key(key: &str) -> Result<(), String> {
    if FIRST_PARTY_FEATURES.iter().any(|desc| desc.key == key) {
        Ok(())
    } else {
        Err(format!("unknown first-party feature flag: {key}"))
    }
}

fn project_settings_file(project: &Path) -> PathBuf {
    project.join(".pi").join("settings.json")
}

fn ensure_project_writable(agent_dir: &Path, project: &Path) -> Result<(), String> {
    let trust_state = trust::evaluate(project, Some(agent_dir), None);
    let saved = trust::saved_decision(project, Some(agent_dir));
    if matches!(trust_state, TrustState::Asked | TrustState::Untrusted)
        || matches!(saved, Some((_, false)))
    {
        return Err(format!(
            "project {} must be trusted before modifying .pi/settings.json",
            project.display()
        ));
    }
    Ok(())
}

fn read_features_map(object: &Map<String, Value>) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    let Some(Value::Object(features)) = object.get("features") else {
        return out;
    };
    for desc in FIRST_PARTY_FEATURES {
        if let Some(value) = features.get(desc.key).and_then(Value::as_bool) {
            out.insert(desc.key.to_string(), value);
        }
    }
    out
}

fn apply_feature_mutation(
    object: &mut Map<String, Value>,
    key: &str,
    value: Option<bool>,
) -> Result<(), String> {
    match value {
        Some(flag) => {
            let features = object
                .entry("features")
                .or_insert_with(|| Value::Object(Map::new()));
            let map = features
                .as_object_mut()
                .ok_or_else(|| "settings.json: \"features\" must be an object".to_string())?;
            map.insert(key.to_string(), Value::Bool(flag));
        }
        None => {
            if let Some(Value::Object(map)) = object.get_mut("features") {
                map.remove(key);
                if map.is_empty() {
                    object.remove("features");
                }
            }
        }
    }
    Ok(())
}

fn clear_all_features(object: &mut Map<String, Value>) -> Result<(), String> {
    if let Some(features) = object.get_mut("features") {
        let map = features
            .as_object_mut()
            .ok_or_else(|| "settings.json: \"features\" must be an object".to_string())?;
        for desc in FIRST_PARTY_FEATURES {
            map.remove(desc.key);
        }
        if map.is_empty() {
            object.remove("features");
        }
    }
    Ok(())
}

fn workspace_entries<'a>(root: &'a Value) -> Result<&'a [Value], String> {
    match root {
        Value::Array(items) => Ok(items.as_slice()),
        Value::Object(map) => match map.get("workspaces") {
            Some(Value::Array(items)) => Ok(items.as_slice()),
            None => Ok(&[]),
            _ => Err("workspaces.json: \"workspaces\" must be an array".to_string()),
        },
        _ => Err("workspaces.json must be a JSON array or object".to_string()),
    }
}

fn workspace_entries_mut<'a>(root: &'a mut Value) -> Result<&'a mut Vec<Value>, String> {
    match root {
        Value::Array(items) => Ok(items),
        Value::Object(map) => {
            let entry = map
                .entry("workspaces")
                .or_insert_with(|| Value::Array(Vec::new()));
            entry
                .as_array_mut()
                .ok_or_else(|| "workspaces.json: \"workspaces\" must be an array".to_string())
        }
        _ => Err("workspaces.json must be a JSON array or object".to_string()),
    }
}

fn read_workspace_features(
    agent_dir: &Path,
    preset_name: &str,
) -> Result<BTreeMap<String, bool>, String> {
    let path = workspaces_file(agent_dir);
    let Some(root) = read_json_value(&path)? else {
        return Ok(BTreeMap::new());
    };
    let entries = workspace_entries(&root)?;
    let Some(entry) = entries.iter().find(|item| {
        item.get("name").and_then(Value::as_str) == Some(preset_name)
    }) else {
        return Ok(BTreeMap::new());
    };
    Ok(entry
        .get("settings")
        .and_then(Value::as_object)
        .map(read_features_map)
        .unwrap_or_default())
}

pub fn load_effective(
    agent_dir: &Path,
    project: Option<&Path>,
    workspace_preset: Option<&str>,
) -> Result<FeaturesSnapshot, String> {
    let global_path = settings_file(agent_dir);
    let global_obj = read_json_object(&global_path)?;
    let global_map = read_features_map(&global_obj);

    let project_trust = project
        .map(|dir| trust::evaluate(dir, Some(agent_dir), None))
        .unwrap_or(TrustState::NotRequired);

    let active_workspace = workspace_preset
        .map(str::trim)
        .filter(|name| !name.is_empty());

    let (second_scope, second_path, second_map) = if let Some(preset_name) = active_workspace {
        // Active workspace preset supersedes .pi/settings.json per pi-rs resolution rules.
        let ws_path = workspaces_file(agent_dir);
        let ws_map = read_workspace_features(agent_dir, preset_name)?;
        (
            Some(FeatureScope::Workspace(preset_name.to_string())),
            Some(ws_path),
            ws_map,
        )
    } else if let Some(project_dir) = project {
        let proj_path = project_settings_file(project_dir);
        let proj_map = if project_trust == TrustState::Trusted {
            let proj_obj = read_json_object(&proj_path)?;
            read_features_map(&proj_obj)
        } else {
            BTreeMap::new()
        };
        (Some(FeatureScope::Project), Some(proj_path), proj_map)
    } else {
        (None, None, BTreeMap::new())
    };

    let features = FIRST_PARTY_FEATURES
        .iter()
        .map(|desc| {
            let global_override = global_map.get(desc.key).copied();
            let second_layer_override = second_map.get(desc.key).copied();
            let (effective, source) = if let Some(flag) = second_layer_override {
                let src = match second_scope {
                    Some(FeatureScope::Workspace(_)) => FeatureSource::Workspace,
                    _ => FeatureSource::Project,
                };
                (flag, src)
            } else if let Some(flag) = global_override {
                (flag, FeatureSource::Global)
            } else {
                (desc.default_enabled, FeatureSource::Default)
            };
            EffectiveFeature {
                key: desc.key,
                default_enabled: desc.default_enabled,
                effective,
                source,
                global_override,
                second_layer_override,
                overridden_by_higher_scope: second_layer_override.is_some(),
            }
        })
        .collect();

    Ok(FeaturesSnapshot {
        second_scope,
        project_trust,
        features,
        global_path,
        second_path,
    })
}

pub fn set_feature(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: &FeatureScope,
    key: &str,
    value: Option<bool>,
) -> Result<FeaturesSnapshot, String> {
    validate_feature_key(key)?;
    let reload_workspace = match scope {
        FeatureScope::Global => {
            patch_json_file(&settings_file(agent_dir), |map| {
                apply_feature_mutation(map, key, value)
            })?;
            None
        }
        FeatureScope::Project => {
            let project_dir =
                project.ok_or_else(|| "no active project selected for project scope".to_string())?;
            ensure_project_writable(agent_dir, project_dir)?;
            patch_json_file(&project_settings_file(project_dir), |map| {
                apply_feature_mutation(map, key, value)
            })?;
            None
        }
        FeatureScope::Workspace(preset_name) => {
            let ws_path = workspaces_file(agent_dir);
            patch_json_value_file(
                &ws_path,
                &default_lock_path(&ws_path),
                || Value::Array(Vec::new()),
                |root| {
                    let entries = workspace_entries_mut(root)?;
                    let entry = entries
                        .iter_mut()
                        .find(|item| {
                            item.get("name").and_then(Value::as_str) == Some(preset_name.as_str())
                        })
                        .ok_or_else(|| {
                            format!("workspace preset \"{preset_name}\" not found in workspaces.json")
                        })?;
                    let entry_obj = entry.as_object_mut().ok_or_else(|| {
                        format!("workspace preset \"{preset_name}\" must be a JSON object")
                    })?;
                    let settings = entry_obj
                        .entry("settings")
                        .or_insert_with(|| Value::Object(Map::new()));
                    let settings_obj = settings.as_object_mut().ok_or_else(|| {
                        format!(
                            "workspace preset \"{preset_name}\": \"settings\" must be an object"
                        )
                    })?;
                    apply_feature_mutation(settings_obj, key, value)
                },
            )?;
            Some(preset_name.as_str())
        }
    };
    load_effective(agent_dir, project, reload_workspace)
}

pub fn reset_scope(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: &FeatureScope,
) -> Result<FeaturesSnapshot, String> {
    let reload_workspace = match scope {
        FeatureScope::Global => {
            patch_json_file(&settings_file(agent_dir), clear_all_features)?;
            None
        }
        FeatureScope::Project => {
            let project_dir =
                project.ok_or_else(|| "no active project selected for project scope".to_string())?;
            ensure_project_writable(agent_dir, project_dir)?;
            patch_json_file(&project_settings_file(project_dir), clear_all_features)?;
            None
        }
        FeatureScope::Workspace(preset_name) => {
            let ws_path = workspaces_file(agent_dir);
            patch_json_value_file(
                &ws_path,
                &default_lock_path(&ws_path),
                || Value::Array(Vec::new()),
                |root| {
                    let entries = workspace_entries_mut(root)?;
                    let Some(entry) = entries.iter_mut().find(|item| {
                        item.get("name").and_then(Value::as_str) == Some(preset_name.as_str())
                    }) else {
                        return Ok(());
                    };
                    if let Some(settings_obj) = entry
                        .as_object_mut()
                        .and_then(|obj| obj.get_mut("settings"))
                        .and_then(Value::as_object_mut)
                    {
                        clear_all_features(settings_obj)?;
                    }
                    Ok(())
                },
            )?;
            Some(preset_name.as_str())
        }
    };
    load_effective(agent_dir, project, reload_workspace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust;
    use serde_json::{Value, json};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-features-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn find<'a>(snap: &'a FeaturesSnapshot, key: &str) -> &'a EffectiveFeature {
        snap.features.iter().find(|f| f.key == key).unwrap()
    }

    #[test]
    fn resolves_builtin_global_and_trusted_project_precedence() {
        let root = temp_dir("precedence");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi")).unwrap();
        trust::set_decision(&project, &agent_dir, Some(true)).unwrap();

        let initial = load_effective(&agent_dir, Some(&project), None).unwrap();
        assert_eq!(initial.features.len(), 7);
        assert!(find(&initial, "skills").effective);
        assert!(find(&initial, "promptTemplates").effective);
        assert!(find(&initial, "sessionTransfer").effective);
        assert!(!find(&initial, "memory").effective);
        assert!(!find(&initial, "subagents").effective);
        assert!(!find(&initial, "schedule").effective);
        assert!(!find(&initial, "hashline").effective);
        assert_eq!(find(&initial, "hashline").source, FeatureSource::Default);

        // Global overrides Default
        let after_global = set_feature(
            &agent_dir,
            Some(&project),
            &FeatureScope::Global,
            "hashline",
            Some(true),
        )
        .unwrap();
        let h = find(&after_global, "hashline");
        assert!(h.effective);
        assert_eq!(h.source, FeatureSource::Global);
        assert_eq!(h.global_override, Some(true));
        assert!(!h.overridden_by_higher_scope);

        // Trusted Project overrides Global
        let after_project = set_feature(
            &agent_dir,
            Some(&project),
            &FeatureScope::Project,
            "hashline",
            Some(false),
        )
        .unwrap();
        let h = find(&after_project, "hashline");
        assert!(!h.effective);
        assert_eq!(h.source, FeatureSource::Project);
        assert_eq!(h.global_override, Some(true));
        assert_eq!(h.second_layer_override, Some(false));
        assert!(h.overridden_by_higher_scope);

        // Resetting Project scope returns to Global inherited value
        let after_reset = reset_scope(&agent_dir, Some(&project), &FeatureScope::Project).unwrap();
        let h = find(&after_reset, "hashline");
        assert!(h.effective);
        assert_eq!(h.source, FeatureSource::Global);
        assert_eq!(h.second_layer_override, None);
        assert!(!h.overridden_by_higher_scope);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_untrusted_project_writes_without_creating_dot_pi() {
        let root = temp_dir("untrusted");
        let agent_dir = root.join("agent");
        let project_with_dot_pi = root.join("proj-existing");
        let project_untrusted_clean = root.join("proj-clean");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project_with_dot_pi.join(".pi")).unwrap();
        fs::create_dir_all(&project_untrusted_clean).unwrap();

        let orig = "{\n  \"features\": { \"hashline\": true }\n}\n";
        fs::write(project_with_dot_pi.join(".pi/settings.json"), orig).unwrap();

        // Untrusted (Asked) project's .pi/settings.json must be ignored on load
        let snap = load_effective(&agent_dir, Some(&project_with_dot_pi), None).unwrap();
        assert_eq!(snap.project_trust, TrustState::Asked);
        assert!(!find(&snap, "hashline").effective);
        assert_eq!(find(&snap, "hashline").source, FeatureSource::Default);

        // Writing to Asked project must fail and leave disk untouched
        assert!(
            set_feature(
                &agent_dir,
                Some(&project_with_dot_pi),
                &FeatureScope::Project,
                "hashline",
                Some(false),
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(project_with_dot_pi.join(".pi/settings.json")).unwrap(),
            orig
        );

        // Explicitly untrusted clean project must fail without creating .pi/
        trust::set_decision(&project_untrusted_clean, &agent_dir, Some(false)).unwrap();
        assert!(
            set_feature(
                &agent_dir,
                Some(&project_untrusted_clean),
                &FeatureScope::Project,
                "memory",
                Some(true),
            )
            .is_err()
        );
        assert!(!project_untrusted_clean.join(".pi").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn workspace_preset_overrides_global_skips_project_and_preserves_array_or_object_roots() {
        let root = temp_dir("workspace");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi")).unwrap();
        trust::set_decision(&project, &agent_dir, Some(true)).unwrap();

        // Project sets memory=true, but active Workspace preset should skip .pi/settings.json
        fs::write(
            project.join(".pi/settings.json"),
            r#"{"features": {"memory": true, "schedule": true}}"#,
        )
        .unwrap();

        // 1) BOM-prefixed top-level Array workspaces.json
        let ws_file = crate::pi_config::workspaces_file(&agent_dir);
        fs::write(
            &ws_file,
            "\u{feff}[\n  {\"name\": \"fast\", \"cwd\": \"/tmp/a\", \"settings\": {\"features\": {\"hashline\": true}}},\n  {\"name\": \"sibling\", \"cwd\": \"/tmp/b\"}\n]\n",
        )
        .unwrap();

        let snap = load_effective(&agent_dir, Some(&project), Some("fast")).unwrap();
        assert_eq!(
            snap.second_scope,
            Some(FeatureScope::Workspace("fast".to_string()))
        );
        assert!(find(&snap, "hashline").effective);
        assert_eq!(find(&snap, "hashline").source, FeatureSource::Workspace);
        assert!(
            !find(&snap, "memory").effective,
            "workspace preset must skip .pi/settings.json"
        );

        let updated = set_feature(
            &agent_dir,
            Some(&project),
            &FeatureScope::Workspace("fast".into()),
            "subagents",
            Some(true),
        )
        .unwrap();
        assert!(find(&updated, "subagents").effective);
        let raw_arr: Value = serde_json::from_str(&fs::read_to_string(&ws_file).unwrap()).unwrap();
        assert!(raw_arr.is_array(), "array root shape must be preserved");
        assert_eq!(raw_arr.as_array().unwrap().len(), 2);
        assert_eq!(raw_arr[1]["name"], json!("sibling"));
        assert_eq!(raw_arr[0]["cwd"], json!("/tmp/a"));

        // 2) Object-wrapped { "$schema": ..., "workspaces": [...] } root
        fs::write(
            &ws_file,
            r#"{"$schema": "https://pi.dev/workspaces.schema.json", "extraTop": true, "workspaces": [{"name": "fast", "settings": {"features": {"hashline": true}}}, {"name": "other"}]}"#,
        )
        .unwrap();
        let _ = set_feature(
            &agent_dir,
            Some(&project),
            &FeatureScope::Workspace("fast".into()),
            "schedule",
            Some(true),
        )
        .unwrap();
        let raw_obj: Value = serde_json::from_str(&fs::read_to_string(&ws_file).unwrap()).unwrap();
        assert_eq!(
            raw_obj["$schema"],
            json!("https://pi.dev/workspaces.schema.json")
        );
        assert_eq!(raw_obj["extraTop"], json!(true));
        assert_eq!(raw_obj["workspaces"].as_array().unwrap().len(), 2);
        assert_eq!(raw_obj["workspaces"][1]["name"], json!("other"));
        assert_eq!(
            raw_obj["workspaces"][0]["settings"]["features"]["schedule"],
            json!(true)
        );

        let _ = fs::remove_dir_all(&root);
    }
}
