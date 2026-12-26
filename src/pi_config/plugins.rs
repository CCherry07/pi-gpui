//! Pi Native Plugins (`pi plugin`) & Pi JS Packages (`settings.json["packages"]`
//! + `pi install/remove/update` + npm `pi-package` gallery search).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::pi::Installation;
use crate::pi_config::lock::{patch_json_file, read_json_object};
use crate::pi_config::{resolve_agent_dir, settings_file};
use crate::pi_updates::PackageUpdate;
use crate::trust::{self, TrustState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PiPluginScope {
    Global,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativePluginEntry {
    pub id: String,
    pub version: String,
    pub kind: String,
    pub source: String,
    pub scope: PiPluginScope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativePluginAction {
    Install {
        source: String,
        scope: PiPluginScope,
    },
    Sync {
        scope: PiPluginScope,
    },
    Remove {
        id: String,
        scope: PiPluginScope,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsPackageEntry {
    pub source: String,
    pub scope: PiPluginScope,
    pub is_object_form: bool,
    pub autoload: Option<bool>,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsPackageAction {
    Install {
        source: String,
        scope: PiPluginScope,
    },
    Remove {
        source: String,
        scope: PiPluginScope,
    },
    UpdateSingle {
        source: String,
    },
    UpdateAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpmGalleryItem {
    pub name: String,
    pub version: String,
    pub description: String,
    pub source: String,
    pub homepage: Option<String>,
}

fn ensure_project_writable(agent_dir: Option<&Path>, project: &Path) -> Result<(), String> {
    let trust_state = trust::evaluate(project, agent_dir, None);
    let saved = trust::saved_decision(project, agent_dir);
    if matches!(trust_state, TrustState::Asked | TrustState::Untrusted)
        || matches!(saved, Some((_, false)))
    {
        return Err(format!(
            "project {} must be trusted before modifying project plugins or packages",
            project.display()
        ));
    }
    Ok(())
}

pub fn parse_native_plugin_list(stdout: &str, scope: PiPluginScope) -> Vec<NativePluginEntry> {
    let mut entries = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || (trimmed.starts_with("No ") && trimmed.contains("native plugins installed"))
        {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(id), Some(version), Some(kind), Some(source)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() {
            continue;
        }
        entries.push(NativePluginEntry {
            id: id.to_string(),
            version: version.trim().to_string(),
            kind: kind.trim().to_string(),
            source: source.trim().to_string(),
            scope,
        });
    }
    entries
}

pub fn list_native_plugins(
    installation: &Installation,
    project: Option<&Path>,
    scope: PiPluginScope,
) -> Result<Vec<NativePluginEntry>, String> {
    let args: &[&str] = match scope {
        PiPluginScope::Global => &["plugin", "list"],
        PiPluginScope::Project => {
            let dir = project
                .ok_or_else(|| "no active project selected for local native plugins".to_string())?;
            let agent_dir = resolve_agent_dir(&installation.launch);
            ensure_project_writable(agent_dir.as_deref(), dir)?;
            &["plugin", "list", "--local"]
        }
    };
    let out = installation.run_local_in(project, args, Duration::from_secs(20))?;
    if !out.success {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("pi plugin list failed ({})", out.status)
        });
    }
    Ok(parse_native_plugin_list(
        &String::from_utf8_lossy(&out.stdout),
        scope,
    ))
}

pub fn run_native_plugin_cmd(
    installation: &Installation,
    project: Option<&Path>,
    action: NativePluginAction,
) -> Result<String, String> {
    let scope = match &action {
        NativePluginAction::Install { scope, .. }
        | NativePluginAction::Sync { scope }
        | NativePluginAction::Remove { scope, .. } => *scope,
    };
    if scope == PiPluginScope::Project {
        let dir = project
            .ok_or_else(|| "no active project selected for local native plugin action".to_string())?;
        let agent_dir = resolve_agent_dir(&installation.launch);
        ensure_project_writable(agent_dir.as_deref(), dir)?;
    }

    let mut owned_args: Vec<String> = vec!["plugin".to_string()];
    match action {
        NativePluginAction::Install { source, scope } => {
            let trimmed = source.trim();
            if trimmed.is_empty() {
                return Err("plugin source cannot be empty".to_string());
            }
            owned_args.push("install".to_string());
            owned_args.push(trimmed.to_string());
            if scope == PiPluginScope::Project {
                owned_args.push("--local".to_string());
            }
        }
        NativePluginAction::Sync { scope } => {
            owned_args.push("sync".to_string());
            if scope == PiPluginScope::Project {
                owned_args.push("--local".to_string());
            }
        }
        NativePluginAction::Remove { id, scope } => {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                return Err("plugin id cannot be empty".to_string());
            }
            owned_args.push("remove".to_string());
            owned_args.push(trimmed.to_string());
            if scope == PiPluginScope::Project {
                owned_args.push("--local".to_string());
            }
        }
    }

    let arg_refs: Vec<&str> = owned_args.iter().map(String::as_str).collect();
    let out = installation.run_local_in(project, &arg_refs, Duration::from_secs(180))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.success {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("pi plugin command failed ({})", out.status)
        })
    }
}

fn parse_packages_array(
    value: Option<&Value>,
    scope: PiPluginScope,
    updates: &[PackageUpdate],
    out: &mut Vec<JsPackageEntry>,
) {
    let Some(Value::Array(items)) = value else {
        return;
    };
    for item in items {
        let (source, is_object_form, autoload) = match item {
            Value::String(s) if !s.trim().is_empty() => (s.trim().to_string(), false, None),
            Value::Object(obj) => {
                let Some(src) = obj
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let autoload = obj.get("autoload").and_then(Value::as_bool);
                (src.to_string(), true, autoload)
            }
            _ => continue,
        };
        let update = updates.iter().find(|u| u.source == source);
        out.push(JsPackageEntry {
            source,
            scope,
            is_object_form,
            autoload,
            installed_version: update.map(|u| u.current.clone()),
            latest_version: update.map(|u| u.latest.clone()),
        });
    }
}

pub fn load_js_packages(
    agent_dir: &Path,
    project: Option<&Path>,
    updates: &[PackageUpdate],
) -> Result<Vec<JsPackageEntry>, String> {
    let mut packages = Vec::new();
    let global_obj = read_json_object(&settings_file(agent_dir))?;
    parse_packages_array(
        global_obj.get("packages"),
        PiPluginScope::Global,
        updates,
        &mut packages,
    );

    if let Some(project_dir) = project
        && trust::evaluate(project_dir, Some(agent_dir), None) == TrustState::Trusted
    {
        let project_obj = read_json_object(&project_dir.join(".pi").join("settings.json"))?;
        parse_packages_array(
            project_obj.get("packages"),
            PiPluginScope::Project,
            updates,
            &mut packages,
        );
    }

    Ok(packages)
}

pub fn remove_js_package_from_settings(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: PiPluginScope,
    source: &str,
) -> Result<(), String> {
    let path = match scope {
        PiPluginScope::Global => settings_file(agent_dir),
        PiPluginScope::Project => {
            let dir =
                project.ok_or_else(|| "no active project selected for project package".to_string())?;
            ensure_project_writable(Some(agent_dir), dir)?;
            dir.join(".pi").join("settings.json")
        }
    };
    patch_json_file(&path, |map| {
        if let Some(Value::Array(items)) = map.get_mut("packages") {
            items.retain(|item| match item {
                Value::String(s) => s.trim() != source,
                Value::Object(obj) => obj
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    != Some(source),
                _ => true,
            });
        }
        Ok(())
    })?;
    Ok(())
}

pub fn run_js_package_cmd(
    installation: &Installation,
    project: Option<&Path>,
    action: JsPackageAction,
) -> Result<String, String> {
    match action {
        JsPackageAction::UpdateAll => crate::pi_updates::run(installation, &[]),
        JsPackageAction::UpdateSingle { source } => {
            let trimmed = source.trim();
            if trimmed.is_empty() {
                return Err("package source cannot be empty".to_string());
            }
            crate::pi_updates::run(installation, &[trimmed])
        }
        JsPackageAction::Install { source, scope } => {
            let trimmed = source.trim();
            if trimmed.is_empty() {
                return Err("package source cannot be empty".to_string());
            }
            if scope == PiPluginScope::Project {
                let dir = project
                    .ok_or_else(|| "no active project selected for project package install".to_string())?;
                let agent_dir = resolve_agent_dir(&installation.launch);
                ensure_project_writable(agent_dir.as_deref(), dir)?;
            }
            let mut args = vec!["install", trimmed];
            if scope == PiPluginScope::Project {
                args.push("-l");
            }
            let out = installation.run_local_in(project, &args, Duration::from_secs(300))?;
            format_cli_result(out, "pi install")
        }
        JsPackageAction::Remove { source, scope } => {
            let trimmed = source.trim();
            if trimmed.is_empty() {
                return Err("package source cannot be empty".to_string());
            }
            if scope == PiPluginScope::Project {
                let dir = project
                    .ok_or_else(|| "no active project selected for project package remove".to_string())?;
                let agent_dir = resolve_agent_dir(&installation.launch);
                ensure_project_writable(agent_dir.as_deref(), dir)?;
            }
            let mut args = vec!["remove", trimmed];
            if scope == PiPluginScope::Project {
                args.push("-l");
            }
            let out = installation.run_local_in(project, &args, Duration::from_secs(60))?;
            format_cli_result(out, "pi remove")
        }
    }
}

fn format_cli_result(out: crate::place::Output, label: &str) -> Result<String, String> {
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.success {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("{label} failed ({})", out.status)
        })
    }
}

pub fn parse_npm_gallery_json(raw: &str) -> Result<Vec<NpmGalleryItem>, String> {
    let parsed: Value =
        serde_json::from_str(raw).map_err(|error| format!("parse npm search response: {error}"))?;
    let objects = parsed
        .get("objects")
        .and_then(Value::as_array)
        .ok_or_else(|| "npm search response missing \"objects\" array".to_string())?;
    let mut items = Vec::with_capacity(objects.len());
    for entry in objects {
        let Some(pkg) = entry.get("package").and_then(Value::as_object) else {
            continue;
        };
        let Some(name) = pkg
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let version = pkg
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let description = pkg
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let homepage = pkg.get("links").and_then(Value::as_object).and_then(|links| {
            links
                .get("homepage")
                .or_else(|| links.get("npm"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        items.push(NpmGalleryItem {
            name: name.to_string(),
            version,
            description,
            source: format!("npm:{name}"),
            homepage,
        });
    }
    Ok(items)
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else if *byte == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn search_npm_pi_packages(query: &str) -> Result<Vec<NpmGalleryItem>, String> {
    let trimmed = query.trim();
    let search_text = if trimmed.is_empty() {
        "keywords:pi-package".to_string()
    } else {
        format!("keywords:pi-package {trimmed}")
    };
    let url = format!(
        "https://registry.npmjs.org/-/v1/search?text={}&size=25",
        percent_encode_query(&search_text)
    );
    let mut cmd = Command::new("curl");
    crate::platform::hide_console(&mut cmd);
    let output = cmd
        .args(["-fsSL", "--max-time", "15", &url])
        .output()
        .map_err(|error| format!("run curl for npm registry: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("npm registry request failed ({})", output.status)
        } else {
            stderr
        });
    }
    parse_npm_gallery_json(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-plugins-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_native_plugin_list_tab_rows_and_empty_message() {
        assert!(
            parse_native_plugin_list("No global native plugins installed.\n", PiPluginScope::Global)
                .is_empty()
        );
        assert!(
            parse_native_plugin_list("No local native plugins installed.\n", PiPluginScope::Project)
                .is_empty()
        );

        let raw = "budget-tracker\t0.4.1\tfeature\tgithub:pi-rs/budget@v0.4.1\n\
                   custom-model\t1.0.0\tprovider\tregistry:custom-model@1.0.0\n";
        let list = parse_native_plugin_list(raw, PiPluginScope::Global);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "budget-tracker");
        assert_eq!(list[0].version, "0.4.1");
        assert_eq!(list[0].kind, "feature");
        assert_eq!(list[0].source, "github:pi-rs/budget@v0.4.1");
        assert_eq!(list[0].scope, PiPluginScope::Global);
        assert_eq!(list[1].id, "custom-model");
    }

    #[test]
    fn js_packages_parse_and_remove_preserve_sibling_object_entries() {
        let root = temp_dir("js-pkgs");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi")).unwrap();

        let settings_path = agent_dir.join("settings.json");
        fs::write(
            &settings_path,
            serde_json::to_string_pretty(&json!({
                "packages": [
                    "npm:pkg-a",
                    {
                        "source": "npm:pkg-b",
                        "autoload": false,
                        "extensions": ["./ext.js"]
                    }
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let updates = vec![PackageUpdate {
            source: "npm:pkg-a".into(),
            name: "pkg-a".into(),
            current: "1.0.0".into(),
            latest: "1.2.0".into(),
        }];
        let loaded = load_js_packages(&agent_dir, Some(&project), &updates).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].source, "npm:pkg-a");
        assert!(!loaded[0].is_object_form);
        assert_eq!(loaded[0].installed_version.as_deref(), Some("1.0.0"));
        assert_eq!(loaded[0].latest_version.as_deref(), Some("1.2.0"));
        assert_eq!(loaded[1].source, "npm:pkg-b");
        assert!(loaded[1].is_object_form);
        assert_eq!(loaded[1].autoload, Some(false));

        remove_js_package_from_settings(&agent_dir, Some(&project), PiPluginScope::Global, "npm:pkg-a")
            .unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
        assert_eq!(
            after["packages"],
            json!([
                {
                    "source": "npm:pkg-b",
                    "autoload": false,
                    "extensions": ["./ext.js"]
                }
            ])
        );

        // Untrusted project refuses writes
        fs::write(project.join(".pi/settings.json"), r#"{"packages": ["npm:local-pkg"]}"#).unwrap();
        assert!(
            remove_js_package_from_settings(
                &agent_dir,
                Some(&project),
                PiPluginScope::Project,
                "npm:local-pkg",
            )
            .is_err()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_npm_registry_search_response_into_gallery_items() {
        let raw = serde_json::to_string(&json!({
            "objects": [
                {
                    "package": {
                        "name": "@pi/subagents",
                        "version": "2.1.0",
                        "description": "Subagent helper package",
                        "links": {
                            "homepage": "https://github.com/pi/subagents",
                            "npm": "https://www.npmjs.com/package/@pi/subagents"
                        }
                    }
                }
            ]
        }))
        .unwrap();

        let items = parse_npm_gallery_json(&raw).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "@pi/subagents");
        assert_eq!(items[0].version, "2.1.0");
        assert_eq!(items[0].description, "Subagent helper package");
        assert_eq!(items[0].source, "npm:@pi/subagents");
        assert_eq!(
            items[0].homepage.as_deref(),
            Some("https://github.com/pi/subagents")
        );
    }
}
