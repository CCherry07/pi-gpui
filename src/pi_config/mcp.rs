//! Local MCP server configuration (`mcp.json`) store, `.mcp.json.lock` coordination,
//! live `pi mcp list --json` inspection merger, and OAuth CLI wrappers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::pi::{CancellableChild, Installation};
use crate::pi_config::lock::{patch_json_file_with_lock, read_json_object};
use crate::trust::{self, TrustState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum McpScope {
    Global,
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpExposure {
    Codemode,
    Direct,
    Deferred,
    Hidden,
}

impl McpExposure {
    pub const ALL: [Self; 4] = [Self::Codemode, Self::Direct, Self::Deferred, Self::Hidden];

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Codemode => "codemode",
            Self::Direct => "direct",
            Self::Deferred => "deferred",
            Self::Hidden => "hidden",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "codemode" => Some(Self::Codemode),
            "direct" => Some(Self::Direct),
            "deferred" => Some(Self::Deferred),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpTransportKind {
    Stdio {
        command: String,
        args: Vec<String>,
        cwd: Option<String>,
        env: BTreeMap<String, String>,
    },
    Http {
        url: String,
        bearer_token_env_var: Option<String>,
        headers: BTreeMap<String, String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpLiveState {
    Configured,
    Pending,
    Connected,
    Disconnected,
    NeedsAuth,
    Disabled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerEntry {
    pub name: String,
    pub scope: McpScope,
    pub defining_scope: McpScope,
    pub has_project_override: bool,
    pub source_path: PathBuf,
    pub enabled: bool,
    pub exposure: McpExposure,
    pub description: Option<String>,
    pub transport: McpTransportKind,
    pub supports_oauth: bool,
    pub live_state: McpLiveState,
    pub tools: Vec<String>,
    pub resources: bool,
    pub auth_provider: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerDraft {
    pub name: String,
    pub original_name: Option<String>,
    pub enabled: bool,
    pub exposure: McpExposure,
    pub description: Option<String>,
    pub transport: McpTransportKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpSnapshot {
    pub servers: Vec<McpServerEntry>,
    pub errors: Vec<String>,
    pub project_trust: TrustState,
    pub global_path: PathBuf,
    pub project_path: Option<PathBuf>,
}

/// Returns the leading-dot lock path (`<dir>/.mcp.json.lock`) matching `pi-plugin-mcp`.
pub fn mcp_lock_path(mcp_json_path: &Path) -> PathBuf {
    let parent = mcp_json_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parent.join(".mcp.json.lock")
}

pub fn global_mcp_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("mcp.json")
}

pub fn project_mcp_file(project: &Path) -> PathBuf {
    project.join(".pi").join("mcp.json")
}

pub fn validate_server_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("MCP server name must use only letters, digits, '_' and '-'".to_string());
    }
    Ok(())
}

pub fn validate_env_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

fn ensure_project_writable(agent_dir: &Path, project: &Path) -> Result<(), String> {
    let trust_state = trust::evaluate(project, Some(agent_dir), None);
    let saved = trust::saved_decision(project, Some(agent_dir));
    if matches!(trust_state, TrustState::Asked | TrustState::Untrusted)
        || matches!(saved, Some((_, false)))
    {
        return Err(format!(
            "project {} must be trusted before modifying .pi/mcp.json",
            project.display()
        ));
    }
    Ok(())
}

fn target_mcp_path(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: McpScope,
) -> Result<PathBuf, String> {
    match scope {
        McpScope::Global => Ok(global_mcp_file(agent_dir)),
        McpScope::Project => {
            let dir =
                project.ok_or_else(|| "no active project selected for project MCP scope".to_string())?;
            ensure_project_writable(agent_dir, dir)?;
            Ok(project_mcp_file(dir))
        }
    }
}

fn extract_bearer_env_var(headers: &BTreeMap<String, String>) -> Option<String> {
    let (_, value) = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("authorization"))?;
    let rest = value.trim().strip_prefix("Bearer ")?.trim();
    let var = if let Some(inner) = rest.strip_prefix("${").and_then(|s| s.strip_suffix('}')) {
        inner.strip_prefix("env:").unwrap_or(inner)
    } else if let Some(inner) = rest.strip_prefix('$') {
        inner
    } else {
        return None;
    };
    validate_env_var_name(var).then(|| var.to_string())
}

fn has_transport_fields(obj: &Map<String, Value>) -> bool {
    ["command", "url", "type"]
        .iter()
        .any(|key| obj.contains_key(*key))
}

fn parse_entry_from_object(
    name: &str,
    obj: &Map<String, Value>,
    scope: McpScope,
    source_path: &Path,
) -> Result<McpServerEntry, String> {
    let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let exposure = obj
        .get("exposure")
        .and_then(Value::as_str)
        .and_then(McpExposure::from_wire)
        .unwrap_or(McpExposure::Codemode);
    let description = obj
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    let auth_provider = obj
        .get("auth")
        .and_then(Value::as_object)
        .and_then(|auth| auth.get("provider"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let explicit_type = obj.get("type").and_then(Value::as_str);
    let transport = if explicit_type == Some("http")
        || explicit_type == Some("streamable-http")
        || obj.get("url").and_then(Value::as_str).is_some()
    {
        let url = obj
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut headers = BTreeMap::new();
        if let Some(Value::Object(map)) = obj.get("headers") {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    headers.insert(k.clone(), s.to_string());
                }
            }
        }
        let bearer_token_env_var = extract_bearer_env_var(&headers);
        McpTransportKind::Http {
            url,
            bearer_token_env_var,
            headers,
        }
    } else if explicit_type == Some("stdio")
        || obj.get("command").and_then(Value::as_str).is_some()
    {
        let command = obj
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let args = obj
            .get("args")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let cwd = obj.get("cwd").and_then(Value::as_str).map(str::to_string);
        let mut env = BTreeMap::new();
        if let Some(Value::Object(map)) = obj.get("env") {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    env.insert(k.clone(), s.to_string());
                }
            }
        }
        McpTransportKind::Stdio {
            command,
            args,
            cwd,
            env,
        }
    } else {
        return Err(format!("MCP server {name}: missing transport (command or url)"));
    };

    let supports_oauth = auth_provider.is_none()
        && matches!(
            &transport,
            McpTransportKind::Http { headers, .. }
                if !headers.keys().any(|k| k.eq_ignore_ascii_case("authorization"))
        );

    Ok(McpServerEntry {
        name: name.to_string(),
        scope,
        defining_scope: scope,
        has_project_override: false,
        source_path: source_path.to_path_buf(),
        enabled,
        exposure,
        description,
        transport,
        supports_oauth,
        live_state: if enabled {
            McpLiveState::Configured
        } else {
            McpLiveState::Disabled
        },
        tools: Vec::new(),
        resources: false,
        auth_provider,
        error: None,
    })
}

pub fn load_disk(agent_dir: &Path, project: Option<&Path>) -> McpSnapshot {
    let global_path = global_mcp_file(agent_dir);
    let project_path = project.map(project_mcp_file);
    let project_trust = project
        .map(|dir| trust::evaluate(dir, Some(agent_dir), None))
        .unwrap_or(TrustState::NotRequired);

    let mut errors = Vec::new();
    let mut by_name: BTreeMap<String, McpServerEntry> = BTreeMap::new();

    // 1) Global mcp.json
    match read_json_object(&global_path) {
        Ok(root) => {
            if let Some(Value::Object(servers)) = root.get("mcpServers") {
                for (name, val) in servers {
                    let Some(obj) = val.as_object() else {
                        errors.push(format!("global MCP server {name}: must be a JSON object"));
                        continue;
                    };
                    match parse_entry_from_object(name, obj, McpScope::Global, &global_path) {
                        Ok(entry) => {
                            by_name.insert(name.clone(), entry);
                        }
                        Err(err) => errors.push(err),
                    }
                }
            }
        }
        Err(err) => errors.push(err),
    }

    // 2) Trusted project .pi/mcp.json (supports both full definitions and policy-only overrides)
    if let Some(proj_mcp_path) = &project_path
        && project_trust == TrustState::Trusted
    {
        match read_json_object(proj_mcp_path) {
            Ok(root) => {
                if let Some(Value::Object(servers)) = root.get("mcpServers") {
                    for (name, val) in servers {
                        let Some(obj) = val.as_object() else {
                            errors.push(format!(
                                "project MCP server {name}: must be a JSON object"
                            ));
                            continue;
                        };
                        if !has_transport_fields(obj) {
                            if let Some(existing) = by_name.get_mut(name) {
                                if let Some(enabled) = obj.get("enabled").and_then(Value::as_bool) {
                                    existing.enabled = enabled;
                                    existing.live_state = if enabled {
                                        McpLiveState::Configured
                                    } else {
                                        McpLiveState::Disabled
                                    };
                                }
                                if let Some(exp) = obj
                                    .get("exposure")
                                    .and_then(Value::as_str)
                                    .and_then(McpExposure::from_wire)
                                {
                                    existing.exposure = exp;
                                }
                                existing.scope = McpScope::Project;
                                existing.has_project_override = true;
                                existing.source_path = proj_mcp_path.clone();
                            } else {
                                errors.push(format!(
                                    "project MCP override {name}: no global server to override"
                                ));
                            }
                            continue;
                        }
                        match parse_entry_from_object(name, obj, McpScope::Project, proj_mcp_path) {
                            Ok(entry) => {
                                by_name.insert(name.clone(), entry);
                            }
                            Err(err) => errors.push(err),
                        }
                    }
                }
            }
            Err(err) => errors.push(err),
        }
    }

    McpSnapshot {
        servers: by_name.into_values().collect(),
        errors,
        project_trust,
        global_path,
        project_path,
    }
}

fn parse_live_state(raw: &str) -> McpLiveState {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pending" => McpLiveState::Pending,
        "connected" => McpLiveState::Connected,
        "disconnected" => McpLiveState::Disconnected,
        "needs-auth" | "needs sign-in" | "needs_auth" => McpLiveState::NeedsAuth,
        "disabled" => McpLiveState::Disabled,
        "failed" => McpLiveState::Failed,
        _ => McpLiveState::Configured,
    }
}

pub fn merge_live_inspection(disk: &mut McpSnapshot, json_stdout: &str) -> Result<(), String> {
    let trimmed = json_stdout.trim();
    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|error| format!("parse pi mcp list --json: {error}"))?;
    let root = parsed
        .as_object()
        .ok_or_else(|| "pi mcp list --json must return a JSON object".to_string())?;

    if let Some(Value::Array(reports)) = root.get("servers") {
        for report in reports {
            let Some(obj) = report.as_object() else {
                continue;
            };
            let Some(name) = obj.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(entry) = disk.servers.iter_mut().find(|server| server.name == name) else {
                continue;
            };
            if let Some(state) = obj.get("state").and_then(Value::as_str) {
                entry.live_state = parse_live_state(state);
            }
            if let Some(enabled) = obj.get("enabled").and_then(Value::as_bool) {
                entry.enabled = enabled;
            }
            if let Some(exp) = obj
                .get("exposure")
                .and_then(Value::as_str)
                .and_then(McpExposure::from_wire)
            {
                entry.exposure = exp;
            }
            if let Some(Value::Array(tools)) = obj.get("tools") {
                entry.tools = tools
                    .iter()
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect();
            }
            if let Some(resources) = obj.get("resources").and_then(Value::as_bool) {
                entry.resources = resources;
            }
            if let Some(provider) = obj.get("authProvider").and_then(Value::as_str) {
                entry.auth_provider = Some(provider.to_string());
                entry.supports_oauth = false;
            }
            entry.error = obj
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
    }

    if let Some(Value::Array(errs)) = root.get("errors") {
        let live_errors: Vec<String> = errs
            .iter()
            .filter_map(|e| e.as_str().map(str::to_string))
            .collect();
        for err in live_errors {
            if !disk.errors.contains(&err) {
                disk.errors.push(err);
            }
        }
    }

    Ok(())
}

pub fn probe_live(
    installation: &Installation,
    project: Option<&Path>,
    timeout: Duration,
) -> Result<String, String> {
    let out = installation.run_local_in(project, &["mcp", "list", "--json"], timeout)?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if stdout.starts_with('{') {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!("pi mcp list --json failed ({})", out.status))
    }
}

fn check_namespace_collision(
    servers: &Map<String, Value>,
    name: &str,
    original_name: Option<&str>,
) -> Result<(), String> {
    let namespace = name.replace('-', "_");
    for existing in servers.keys() {
        if existing == name || original_name == Some(existing.as_str()) {
            continue;
        }
        if existing.replace('-', "_") == namespace {
            return Err(format!(
                "MCP server {name}: namespace conflicts with {existing}"
            ));
        }
    }
    Ok(())
}

pub fn upsert_server(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: McpScope,
    entry: &McpServerDraft,
) -> Result<(), String> {
    let name = entry.name.trim();
    validate_server_name(name)?;

    match &entry.transport {
        McpTransportKind::Stdio { command, env, .. } => {
            if command.trim().is_empty() {
                return Err("stdio MCP server requires a non-empty command".to_string());
            }
            for key in env.keys() {
                if !validate_env_var_name(key) {
                    return Err(format!("invalid environment variable name: {key}"));
                }
            }
        }
        McpTransportKind::Http {
            url,
            bearer_token_env_var,
            ..
        } => {
            let trimmed_url = url.trim();
            if !(trimmed_url.starts_with("http://")
                || trimmed_url.starts_with("https://")
                || trimmed_url.starts_with('$'))
            {
                return Err("HTTP MCP server URL must start with http://, https://, or $"
                    .to_string());
            }
            if let Some(var) = bearer_token_env_var.as_deref().map(str::trim)
                && !var.is_empty()
                && !validate_env_var_name(var)
            {
                return Err(format!("invalid bearer token env var name: {var}"));
            }
        }
    }

    let path = target_mcp_path(agent_dir, project, scope)?;
    let lock_path = mcp_lock_path(&path);
    patch_json_file_with_lock(&path, &lock_path, |root| {
        root.entry("version").or_insert_with(|| json!(1));
        let servers = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "mcp.json: \"mcpServers\" must be an object".to_string())?;

        check_namespace_collision(servers, name, entry.original_name.as_deref())?;

        // Preserve existing valid extra fields (oauth, auth, toolExposure, timeout)
        let lookup_key = entry.original_name.as_deref().unwrap_or(name);
        let mut obj = servers
            .get(lookup_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        // Clear transport keys before writing the chosen transport variant
        for key in ["type", "command", "args", "cwd", "env", "url", "headers"] {
            obj.remove(key);
        }

        match &entry.transport {
            McpTransportKind::Stdio {
                command,
                args,
                cwd,
                env,
            } => {
                // oauth/auth are invalid on stdio in pi-mcp
                obj.remove("oauth");
                obj.remove("auth");
                obj.insert("type".into(), json!("stdio"));
                obj.insert("command".into(), json!(command.trim()));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(dir) = cwd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    obj.insert("cwd".into(), json!(dir));
                }
                if !env.is_empty() {
                    let mut env_obj = Map::new();
                    for (k, v) in env {
                        env_obj.insert(k.clone(), json!(v));
                    }
                    obj.insert("env".into(), Value::Object(env_obj));
                }
            }
            McpTransportKind::Http {
                url,
                bearer_token_env_var,
                headers,
            } => {
                obj.insert("type".into(), json!("http"));
                obj.insert("url".into(), json!(url.trim()));
                let mut merged_headers = headers.clone();
                if let Some(var) = bearer_token_env_var
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    merged_headers.retain(|k, _| !k.eq_ignore_ascii_case("authorization"));
                    merged_headers.insert("Authorization".into(), format!("Bearer ${{{var}}}"));
                }
                if !merged_headers.is_empty() {
                    let mut h_obj = Map::new();
                    for (k, v) in merged_headers {
                        h_obj.insert(k, json!(v));
                    }
                    obj.insert("headers".into(), Value::Object(h_obj));
                }
            }
        }

        if entry.enabled {
            obj.remove("enabled");
        } else {
            obj.insert("enabled".into(), json!(false));
        }

        if entry.exposure == McpExposure::Codemode {
            obj.remove("exposure");
        } else {
            obj.insert("exposure".into(), json!(entry.exposure.as_wire()));
        }

        match entry
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(desc) => {
                obj.insert("description".into(), json!(desc));
            }
            None => {
                obj.remove("description");
            }
        }

        if let Some(old) = entry.original_name.as_deref()
            && old != name
        {
            servers.remove(old);
        }
        servers.insert(name.to_string(), Value::Object(obj));
        Ok(())
    })?;
    Ok(())
}

fn global_server_policy(agent_dir: &Path, name: &str) -> Option<(bool, McpExposure)> {
    let root = read_json_object(&global_mcp_file(agent_dir)).ok()?;
    let obj = root.get("mcpServers")?.as_object()?.get(name)?.as_object()?;
    let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let exposure = obj
        .get("exposure")
        .and_then(Value::as_str)
        .and_then(McpExposure::from_wire)
        .unwrap_or(McpExposure::Codemode);
    Some((enabled, exposure))
}

pub fn set_server_enabled(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: McpScope,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    let path = target_mcp_path(agent_dir, project, scope)?;
    let lock_path = mcp_lock_path(&path);
    let global_baseline = if scope == McpScope::Project {
        global_server_policy(agent_dir, name)
    } else {
        None
    };

    patch_json_file_with_lock(&path, &lock_path, |root| {
        root.entry("version").or_insert_with(|| json!(1));
        let servers = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "mcp.json: \"mcpServers\" must be an object".to_string())?;

        let is_policy_only = match servers.get(name).and_then(Value::as_object) {
            Some(obj) => !has_transport_fields(obj),
            None => scope == McpScope::Project && global_baseline.is_some(),
        };

        if is_policy_only {
            let (base_enabled, _) = global_baseline.ok_or_else(|| {
                format!("MCP server {name}: cannot write policy override without a global server")
            })?;
            if enabled == base_enabled {
                if let Some(Value::Object(obj)) = servers.get_mut(name) {
                    obj.remove("enabled");
                    if obj.is_empty() {
                        servers.remove(name);
                    }
                }
            } else {
                let obj = servers
                    .entry(name.to_string())
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                    .ok_or_else(|| format!("MCP server {name} must be a JSON object"))?;
                obj.insert("enabled".into(), json!(enabled));
            }
            return Ok(());
        }

        let obj = servers
            .get_mut(name)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| format!("MCP server {name} not found"))?;
        if enabled {
            obj.remove("enabled");
        } else {
            obj.insert("enabled".into(), json!(false));
        }
        Ok(())
    })?;
    Ok(())
}

pub fn set_server_exposure(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: McpScope,
    name: &str,
    exposure: McpExposure,
) -> Result<(), String> {
    let path = target_mcp_path(agent_dir, project, scope)?;
    let lock_path = mcp_lock_path(&path);
    let global_baseline = if scope == McpScope::Project {
        global_server_policy(agent_dir, name)
    } else {
        None
    };

    patch_json_file_with_lock(&path, &lock_path, |root| {
        root.entry("version").or_insert_with(|| json!(1));
        let servers = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "mcp.json: \"mcpServers\" must be an object".to_string())?;

        let is_policy_only = match servers.get(name).and_then(Value::as_object) {
            Some(obj) => !has_transport_fields(obj),
            None => scope == McpScope::Project && global_baseline.is_some(),
        };

        if is_policy_only {
            let (_, base_exposure) = global_baseline.ok_or_else(|| {
                format!("MCP server {name}: cannot write policy override without a global server")
            })?;
            if exposure == base_exposure {
                if let Some(Value::Object(obj)) = servers.get_mut(name) {
                    obj.remove("exposure");
                    if obj.is_empty() {
                        servers.remove(name);
                    }
                }
            } else {
                let obj = servers
                    .entry(name.to_string())
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                    .ok_or_else(|| format!("MCP server {name} must be a JSON object"))?;
                obj.insert("exposure".into(), json!(exposure.as_wire()));
            }
            return Ok(());
        }

        let obj = servers
            .get_mut(name)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| format!("MCP server {name} not found"))?;
        if exposure == McpExposure::Codemode {
            obj.remove("exposure");
        } else {
            obj.insert("exposure".into(), json!(exposure.as_wire()));
        }
        Ok(())
    })?;
    Ok(())
}

pub fn remove_server(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: McpScope,
    name: &str,
) -> Result<(), String> {
    let path = target_mcp_path(agent_dir, project, scope)?;
    let lock_path = mcp_lock_path(&path);
    patch_json_file_with_lock(&path, &lock_path, |root| {
        if let Some(Value::Object(servers)) = root.get_mut("mcpServers") {
            servers.remove(name);
        }
        Ok(())
    })?;
    Ok(())
}

pub fn start_oauth_login(
    installation: &Installation,
    project: Option<&Path>,
    scope: McpScope,
    name: &str,
) -> Result<CancellableChild, String> {
    let mut args: Vec<&str> = vec!["mcp", "login", name];
    if scope == McpScope::Project {
        args.push("-l");
    }
    args.push("--timeout");
    args.push("120");
    installation.spawn_cancellable_in(project, &args)
}

pub fn run_oauth_logout(
    installation: &Installation,
    project: Option<&Path>,
    scope: McpScope,
    name: &str,
) -> Result<String, String> {
    let mut args: Vec<&str> = vec!["mcp", "logout", name];
    if scope == McpScope::Project {
        args.push("-l");
    }
    let out = installation.run_local_in(project, &args, Duration::from_secs(15))?;
    if out.success {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("pi mcp logout failed ({})", out.status)
        } else {
            stderr
        })
    }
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
            "pi-code-mcp-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn crud_uses_dot_mcp_lock_validates_namespaces_and_preserves_extra_fields() {
        let root = temp_dir("crud");
        let agent_dir = root.join("agent");
        fs::create_dir_all(&agent_dir).unwrap();
        let mcp_path = agent_dir.join("mcp.json");

        assert_eq!(mcp_lock_path(&mcp_path), agent_dir.join(".mcp.json.lock"));

        // Add stdio server to fresh file
        upsert_server(
            &agent_dir,
            None,
            McpScope::Global,
            &McpServerDraft {
                name: "foo-bar".into(),
                original_name: None,
                enabled: true,
                exposure: McpExposure::Direct,
                description: Some("Local helper".into()),
                transport: McpTransportKind::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@mcp/server".into()],
                    cwd: Some("/tmp".into()),
                    env: BTreeMap::from([("TOKEN".into(), "$MY_TOKEN".into())]),
                },
            },
        )
        .unwrap();

        assert!(
            agent_dir.join(".mcp.json.lock").exists(),
            "must acquire leading-dot .mcp.json.lock"
        );
        let raw: Value = serde_json::from_str(&fs::read_to_string(&mcp_path).unwrap()).unwrap();
        assert_eq!(raw["version"], json!(1));
        assert_eq!(raw["mcpServers"]["foo-bar"]["command"], json!("npx"));
        assert_eq!(raw["mcpServers"]["foo-bar"]["exposure"], json!("direct"));

        // Reject namespace collision foo_bar vs foo-bar
        assert!(
            upsert_server(
                &agent_dir,
                None,
                McpScope::Global,
                &McpServerDraft {
                    name: "foo_bar".into(),
                    original_name: None,
                    enabled: true,
                    exposure: McpExposure::Codemode,
                    description: None,
                    transport: McpTransportKind::Http {
                        url: "https://mcp.example.com".into(),
                        bearer_token_env_var: None,
                        headers: BTreeMap::new(),
                    },
                },
            )
            .is_err()
        );

        // Seed extra pi-rs fields (autoEnableCodemode, oauth, toolExposure) on an HTTP server
        fs::write(
            &mcp_path,
            serde_json::to_string_pretty(&json!({
                "version": 1,
                "autoEnableCodemode": true,
                "mcpServers": {
                    "gh": {
                        "type": "http",
                        "url": "https://api.github.com/mcp",
                        "oauth": { "clientId": "cid-123" },
                        "toolExposure": { "search": "direct" }
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        // Update HTTP server with bearer_token_env_var -> Authorization: Bearer ${GH_TOKEN}
        upsert_server(
            &agent_dir,
            None,
            McpScope::Global,
            &McpServerDraft {
                name: "gh".into(),
                original_name: Some("gh".into()),
                enabled: true,
                exposure: McpExposure::Deferred,
                description: None,
                transport: McpTransportKind::Http {
                    url: "https://api.github.com/mcp/v2".into(),
                    bearer_token_env_var: Some("GH_TOKEN".into()),
                    headers: BTreeMap::from([("X-Org".into(), "pi".into())]),
                },
            },
        )
        .unwrap();

        let after: Value = serde_json::from_str(&fs::read_to_string(&mcp_path).unwrap()).unwrap();
        assert_eq!(after["autoEnableCodemode"], json!(true));
        assert_eq!(after["mcpServers"]["gh"]["oauth"]["clientId"], json!("cid-123"));
        assert_eq!(after["mcpServers"]["gh"]["toolExposure"]["search"], json!("direct"));
        assert_eq!(
            after["mcpServers"]["gh"]["headers"]["Authorization"],
            json!("Bearer ${GH_TOKEN}")
        );
        assert!(
            after["mcpServers"]["gh"].get("bearerTokenEnvVar").is_none(),
            "must never write non-schema bearerTokenEnvVar key"
        );

        let snap = load_disk(&agent_dir, None);
        assert_eq!(snap.servers.len(), 1);
        assert_eq!(snap.servers[0].exposure, McpExposure::Deferred);
        if let McpTransportKind::Http {
            bearer_token_env_var,
            ..
        } = &snap.servers[0].transport
        {
            assert_eq!(bearer_token_env_var.as_deref(), Some("GH_TOKEN"));
        } else {
            panic!("expected HTTP transport");
        }

        remove_server(&agent_dir, None, McpScope::Global, "gh").unwrap();
        assert!(load_disk(&agent_dir, None).servers.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn handles_project_policy_only_overrides_and_rejects_untrusted_project_writes() {
        let root = temp_dir("policy-override");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi")).unwrap();

        fs::write(
            agent_dir.join("mcp.json"),
            r#"{"version": 1, "mcpServers": {"gh": {"url": "https://api.github.com/mcp"}}}"#,
        )
        .unwrap();
        fs::write(
            project.join(".pi/mcp.json"),
            r#"{"version": 1, "mcpServers": {"gh": {"enabled": false, "exposure": "hidden"}}}"#,
        )
        .unwrap();

        // Untrusted project: override ignored, writes rejected
        let untrusted = load_disk(&agent_dir, Some(&project));
        assert_eq!(untrusted.project_trust, TrustState::Asked);
        assert!(untrusted.servers[0].enabled);
        assert!(!untrusted.servers[0].has_project_override);
        assert!(
            set_server_enabled(&agent_dir, Some(&project), McpScope::Project, "gh", true).is_err()
        );

        // Trust project: policy-only override merges onto global server
        trust::set_decision(&project, &agent_dir, Some(true)).unwrap();
        let trusted = load_disk(&agent_dir, Some(&project));
        assert_eq!(trusted.servers.len(), 1);
        assert_eq!(trusted.servers[0].defining_scope, McpScope::Global);
        assert!(trusted.servers[0].has_project_override);
        assert!(!trusted.servers[0].enabled);
        assert_eq!(trusted.servers[0].exposure, McpExposure::Hidden);

        // Re-enabling + restoring default exposure on project policy override prunes empty override
        set_server_enabled(&agent_dir, Some(&project), McpScope::Project, "gh", true).unwrap();
        set_server_exposure(
            &agent_dir,
            Some(&project),
            McpScope::Project,
            "gh",
            McpExposure::Codemode,
        )
        .unwrap();
        let proj_raw: Value =
            serde_json::from_str(&fs::read_to_string(project.join(".pi/mcp.json")).unwrap())
                .unwrap();
        assert!(
            proj_raw["mcpServers"].get("gh").is_none(),
            "empty policy override must be pruned instead of leaving transport-less entry"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merges_partial_failure_mcp_list_json_preserving_healthy_servers_and_errors() {
        let root = temp_dir("merge");
        let agent_dir = root.join("agent");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::write(
            agent_dir.join("mcp.json"),
            serde_json::to_string_pretty(&json!({
                "version": 1,
                "mcpServers": {
                    "docs": { "command": "mcp-docs" },
                    "linear": { "url": "https://mcp.linear.app" },
                    "broken": { "command": "nonexistent-bin" }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let mut snap = load_disk(&agent_dir, None);
        let live_json = serde_json::to_string(&json!({
            "servers": [
                {
                    "name": "docs",
                    "scope": "global",
                    "source": agent_dir.join("mcp.json"),
                    "enabled": true,
                    "exposure": "codemode",
                    "transport": "stdio",
                    "state": "connected",
                    "tools": ["search_docs", "read_page"],
                    "resources": true
                },
                {
                    "name": "linear",
                    "scope": "global",
                    "source": agent_dir.join("mcp.json"),
                    "enabled": true,
                    "exposure": "codemode",
                    "transport": "http",
                    "state": "needs-auth",
                    "tools": []
                },
                {
                    "name": "broken",
                    "scope": "global",
                    "source": agent_dir.join("mcp.json"),
                    "enabled": true,
                    "exposure": "codemode",
                    "transport": "stdio",
                    "state": "failed",
                    "tools": [],
                    "error": "No such file or directory"
                }
            ],
            "errors": ["broken: spawn failed"]
        }))
        .unwrap();

        merge_live_inspection(&mut snap, &live_json).unwrap();
        let docs = snap.servers.iter().find(|s| s.name == "docs").unwrap();
        assert_eq!(docs.live_state, McpLiveState::Connected);
        assert_eq!(docs.tools, vec!["search_docs", "read_page"]);
        assert!(docs.resources);

        let linear = snap.servers.iter().find(|s| s.name == "linear").unwrap();
        assert_eq!(linear.live_state, McpLiveState::NeedsAuth);

        let broken = snap.servers.iter().find(|s| s.name == "broken").unwrap();
        assert_eq!(broken.live_state, McpLiveState::Failed);
        assert_eq!(broken.error.as_deref(), Some("No such file or directory"));
        assert_eq!(snap.errors, vec!["broken: spawn failed"]);

        let _ = fs::remove_dir_all(&root);
    }
}
