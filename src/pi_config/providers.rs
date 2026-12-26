//! Custom Providers (`<agent_dir>/models.json`) CRUD strictly conforming to
//! `pi-plugin-models` (`#[serde(deny_unknown_fields)]` + `garde` validation),
//! 14 built-in presets, write-only API key fingerprinting, and `Load Models`
//! HTTP endpoint discovery.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Map, Value, json};

use crate::pi_config::lock::{patch_json_file, read_json_object};

pub const SUPPORTED_PI_APIS: &[&str] = &[
    "openai-completions",
    "openai-responses",
    "anthropic-messages",
    "google-generative-ai",
    "mistral-conversations",
    "azure-openai-responses",
    "google-vertex",
    "bedrock-converse-stream",
    "pi-messages",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub api: &'static str,
    pub default_base_url: &'static str,
    pub api_key_placeholder: &'static str,
    pub is_local: bool,
}

pub const PROVIDER_PRESETS: &[ProviderPreset; 14] = &[
    ProviderPreset {
        id: "custom",
        label: "Custom (OpenAI-compatible)",
        api: "openai-completions",
        default_base_url: "https://api.example.com/v1",
        api_key_placeholder: "$MY_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "openai",
        label: "OpenAI",
        api: "openai-responses",
        default_base_url: "https://api.openai.com/v1",
        api_key_placeholder: "$OPENAI_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "openrouter",
        label: "OpenRouter",
        api: "openai-completions",
        default_base_url: "https://openrouter.ai/api/v1",
        api_key_placeholder: "$OPENROUTER_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "deepseek",
        label: "DeepSeek",
        api: "openai-completions",
        default_base_url: "https://api.deepseek.com/v1",
        api_key_placeholder: "$DEEPSEEK_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "anthropic",
        label: "Anthropic",
        api: "anthropic-messages",
        default_base_url: "https://api.anthropic.com",
        api_key_placeholder: "$ANTHROPIC_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "google",
        label: "Google Gemini",
        api: "google-generative-ai",
        default_base_url: "https://generativelanguage.googleapis.com/v1beta",
        api_key_placeholder: "$GEMINI_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "xai",
        label: "xAI",
        api: "openai-completions",
        default_base_url: "https://api.x.ai/v1",
        api_key_placeholder: "$XAI_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "groq",
        label: "Groq",
        api: "openai-completions",
        default_base_url: "https://api.groq.com/openai/v1",
        api_key_placeholder: "$GROQ_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "mistral",
        label: "Mistral",
        api: "mistral-conversations",
        default_base_url: "https://api.mistral.ai/v1",
        api_key_placeholder: "$MISTRAL_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "together",
        label: "Together AI",
        api: "openai-completions",
        default_base_url: "https://api.together.xyz/v1",
        api_key_placeholder: "$TOGETHER_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "fireworks",
        label: "Fireworks AI",
        api: "openai-completions",
        default_base_url: "https://api.fireworks.ai/inference/v1",
        api_key_placeholder: "$FIREWORKS_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "deepinfra",
        label: "DeepInfra",
        api: "openai-completions",
        default_base_url: "https://api.deepinfra.com/v1/openai",
        api_key_placeholder: "$DEEPINFRA_API_KEY",
        is_local: false,
    },
    ProviderPreset {
        id: "ollama",
        label: "Ollama (Local)",
        api: "openai-completions",
        default_base_url: "http://127.0.0.1:11434/v1",
        api_key_placeholder: "",
        is_local: true,
    },
    ProviderPreset {
        id: "lmstudio",
        label: "LM Studio (Local)",
        api: "openai-completions",
        default_base_url: "http://127.0.0.1:1234/v1",
        api_key_placeholder: "",
        is_local: true,
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredApiKeyView {
    Empty,
    Reference(String),
    MaskedPlaintext { fingerprint: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomModelSummary {
    pub id: String,
    pub name: Option<String>,
    pub context_window: Option<u64>,
    pub max_tokens: Option<u64>,
    pub reasoning: bool,
    pub accepts_images: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomProviderSummary {
    pub id: String,
    pub name: Option<String>,
    pub api: Option<String>,
    pub base_url: Option<String>,
    pub api_key_view: StoredApiKeyView,
    pub is_local: bool,
    pub models: Vec<CustomModelSummary>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomProviderDraft {
    pub id: String,
    pub original_id: Option<String>,
    pub name: Option<String>,
    pub api: String,
    pub base_url: String,
    pub api_key_input: Option<String>,
    pub clear_api_key: bool,
    pub models: Vec<CustomModelSummary>,
}

pub fn models_file(agent_dir: &Path) -> PathBuf {
    agent_dir.join("models.json")
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub fn mask_api_key(raw: &str) -> StoredApiKeyView {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return StoredApiKeyView::Empty;
    }
    if trimmed.starts_with('$') || trimmed.starts_with('!') {
        return StoredApiKeyView::Reference(trimmed.to_string());
    }
    let tag = fnv1a_32(trimmed.as_bytes()) & 0xffff;
    StoredApiKeyView::MaskedPlaintext {
        fingerprint: format!("••••{tag:04x}"),
    }
}

pub fn is_local_base_url(url: &str) -> bool {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .or_else(|| url.trim().strip_prefix("https://"))
        .unwrap_or_default();
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .unwrap_or_default()
            .trim_start_matches('[')
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1" | "0.0.0.0"
    ) || host.to_ascii_lowercase().ends_with(".local")
}

pub fn load_custom_providers(agent_dir: &Path) -> Result<Vec<CustomProviderSummary>, String> {
    let root = read_json_object(&models_file(agent_dir))?;
    let Some(Value::Object(providers)) = root.get("providers") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(providers.len());
    for (id, val) in providers {
        let Some(obj) = val.as_object() else {
            continue;
        };
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let api = obj
            .get("api")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let base_url = obj
            .get("baseUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let api_key_view = obj
            .get("apiKey")
            .and_then(Value::as_str)
            .map(mask_api_key)
            .unwrap_or(StoredApiKeyView::Empty);

        let mut models = Vec::new();
        if let Some(Value::Array(items)) = obj.get("models") {
            for item in items {
                let Some(m) = item.as_object() else {
                    continue;
                };
                let Some(mid) = m
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let mname = m
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let context_window = m.get("contextWindow").and_then(Value::as_u64);
                let max_tokens = m.get("maxTokens").and_then(Value::as_u64);
                let reasoning = m
                    .get("reasoning")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let accepts_images = m
                    .get("input")
                    .and_then(Value::as_array)
                    .is_some_and(|inputs| {
                        inputs
                            .iter()
                            .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("image")))
                    });
                models.push(CustomModelSummary {
                    id: mid.to_string(),
                    name: mname,
                    context_window,
                    max_tokens,
                    reasoning,
                    accepts_images,
                });
            }
        }

        let has_overrides = obj
            .get("modelOverrides")
            .and_then(Value::as_object)
            .is_some_and(|m| !m.is_empty());
        let mut warnings = Vec::new();
        if let Some(proto) = &api
            && !SUPPORTED_PI_APIS.contains(&proto.as_str())
        {
            warnings.push(format!("Unsupported API protocol \"{proto}\""));
        }
        if base_url.is_none() && !has_overrides {
            warnings.push("Missing baseUrl".to_string());
        }
        if models.is_empty() && !has_overrides {
            warnings.push("No models configured".to_string());
        }

        let is_local = base_url.as_deref().is_some_and(is_local_base_url)
            || PROVIDER_PRESETS
                .iter()
                .any(|p| p.is_local && p.id.eq_ignore_ascii_case(id));

        out.push(CustomProviderSummary {
            id: id.clone(),
            name,
            api,
            base_url,
            api_key_view,
            is_local,
            models,
            warnings,
        });
    }
    Ok(out)
}

pub fn validate_provider_draft(draft: &CustomProviderDraft) -> Result<(), String> {
    let id = draft.id.trim();
    if id.is_empty() || id.chars().any(char::is_whitespace) {
        return Err("Provider ID must be non-empty and contain no whitespace".to_string());
    }
    let api = draft.api.trim();
    if !SUPPORTED_PI_APIS.contains(&api) {
        return Err(format!("Unsupported pi-rs API protocol: \"{api}\""));
    }
    let base_url = draft.base_url.trim();
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err("Base URL must start with http:// or https://".to_string());
    }
    if draft.models.is_empty() {
        return Err("Add at least one model before saving".to_string());
    }
    for model in &draft.models {
        if model.id.trim().is_empty() {
            return Err("Model ID cannot be empty".to_string());
        }
        if model.context_window == Some(0) {
            return Err(format!(
                "Model \"{}\": contextWindow must be at least 1",
                model.id
            ));
        }
        if model.max_tokens == Some(0) {
            return Err(format!(
                "Model \"{}\": maxTokens must be at least 1",
                model.id
            ));
        }
    }
    Ok(())
}

pub fn upsert_custom_provider(
    agent_dir: &Path,
    draft: &CustomProviderDraft,
) -> Result<Vec<CustomProviderSummary>, String> {
    validate_provider_draft(draft)?;
    let id = draft.id.trim().to_string();

    patch_json_file(&models_file(agent_dir), |root| {
        let providers = root
            .entry("providers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "models.json: \"providers\" must be an object".to_string())?;

        let lookup_key = draft.original_id.as_deref().unwrap_or(&id);
        let mut pobj = providers
            .get(lookup_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        // Map existing models by id so we preserve all valid unexposed ModelDefinition fields.
        let mut existing_models: HashMap<String, Map<String, Value>> = HashMap::new();
        if let Some(Value::Array(items)) = pobj.get("models") {
            for item in items {
                if let Some(m) = item.as_object()
                    && let Some(mid) = m.get("id").and_then(Value::as_str)
                {
                    existing_models.insert(mid.to_string(), m.clone());
                }
            }
        }

        // Strict pi-plugin-models ProviderDefinition camelCase fields (omit blanks!)
        match draft
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(name) => {
                pobj.insert("name".into(), json!(name));
            }
            None => {
                pobj.remove("name");
            }
        }
        pobj.insert("baseUrl".into(), json!(draft.base_url.trim()));
        pobj.insert("api".into(), json!(draft.api.trim()));

        if draft.clear_api_key {
            pobj.remove("apiKey");
        } else if let Some(key) = draft
            .api_key_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            pobj.insert("apiKey".into(), json!(key));
        } else if pobj
            .get("apiKey")
            .and_then(Value::as_str)
            .is_some_and(|existing| existing.trim().is_empty())
        {
            pobj.remove("apiKey");
        }

        let mut serialized_models = Vec::with_capacity(draft.models.len());
        for model in &draft.models {
            let mid = model.id.trim().to_string();
            let mut mobj = existing_models.remove(&mid).unwrap_or_default();
            mobj.insert("id".into(), json!(mid));
            match model
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(mname) => {
                    mobj.insert("name".into(), json!(mname));
                }
                None => {
                    mobj.remove("name");
                }
            }
            match model.context_window {
                Some(ctx) => {
                    mobj.insert("contextWindow".into(), json!(ctx));
                }
                None => {
                    mobj.remove("contextWindow");
                }
            }
            match model.max_tokens {
                Some(max) => {
                    mobj.insert("maxTokens".into(), json!(max));
                }
                None => {
                    mobj.remove("maxTokens");
                }
            }
            if model.reasoning {
                mobj.insert("reasoning".into(), json!(true));
            } else {
                mobj.remove("reasoning");
            }

            let had_input = mobj.contains_key("input");
            if model.accepts_images {
                let mut inputs: Vec<Value> = mobj
                    .get("input")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_else(|| vec![json!("text")]);
                if !inputs
                    .iter()
                    .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("text")))
                {
                    inputs.insert(0, json!("text"));
                }
                if !inputs
                    .iter()
                    .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("image")))
                {
                    inputs.push(json!("image"));
                }
                mobj.insert("input".into(), Value::Array(inputs));
            } else if had_input {
                let mut inputs: Vec<Value> = mobj
                    .get("input")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                inputs.retain(|v| !v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("image")));
                if inputs.is_empty() {
                    mobj.remove("input");
                } else {
                    mobj.insert("input".into(), Value::Array(inputs));
                }
            }

            serialized_models.push(Value::Object(mobj));
        }
        pobj.insert("models".into(), Value::Array(serialized_models));

        if let Some(old) = draft.original_id.as_deref()
            && old != id
        {
            providers.remove(old);
        }
        providers.insert(id, Value::Object(pobj));
        Ok(())
    })?;

    load_custom_providers(agent_dir)
}

pub fn remove_custom_provider(
    agent_dir: &Path,
    id: &str,
) -> Result<Vec<CustomProviderSummary>, String> {
    patch_json_file(&models_file(agent_dir), |root| {
        if let Some(Value::Object(providers)) = root.get_mut("providers") {
            providers.remove(id);
        }
        Ok(())
    })?;
    load_custom_providers(agent_dir)
}

pub fn parse_discovered_models(raw: &str) -> Result<Vec<CustomModelSummary>, String> {
    let parsed: Value =
        serde_json::from_str(raw).map_err(|error| format!("parse /models response: {error}"))?;
    let mut out = Vec::new();

    if let Some(Value::Array(items)) = parsed.get("data") {
        for item in items {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let Some(id) = obj
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let name = obj
                .get("name")
                .or_else(|| obj.get("display_name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let context_window = obj
                .get("contextWindow")
                .or_else(|| obj.get("context_window"))
                .or_else(|| obj.get("context_length"))
                .and_then(Value::as_u64)
                .filter(|n| *n > 0);
            let max_tokens = obj
                .get("maxTokens")
                .or_else(|| obj.get("max_tokens"))
                .or_else(|| obj.get("max_completion_tokens"))
                .and_then(Value::as_u64)
                .filter(|n| *n > 0);
            let reasoning = obj
                .get("reasoning")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| {
                    let lower = id.to_ascii_lowercase();
                    lower.contains("reasoner")
                        || lower.contains("-r1")
                        || lower.starts_with("o1")
                        || lower.starts_with("o3")
                        || lower.starts_with("o4")
                });
            let accepts_images = obj
                .get("architecture")
                .and_then(|a| a.get("input_modalities"))
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    arr.iter()
                        .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("image")))
                });
            out.push(CustomModelSummary {
                id: id.to_string(),
                name,
                context_window,
                max_tokens,
                reasoning,
                accepts_images,
            });
        }
        return Ok(out);
    }

    if let Some(Value::Array(items)) = parsed.get("models") {
        for item in items {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let Some(raw_id) = obj
                .get("name")
                .or_else(|| obj.get("model"))
                .or_else(|| obj.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let id = raw_id.strip_prefix("models/").unwrap_or(raw_id);
            let name = obj
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let context_window = obj
                .get("inputTokenLimit")
                .and_then(Value::as_u64)
                .filter(|n| *n > 0);
            let max_tokens = obj
                .get("outputTokenLimit")
                .and_then(Value::as_u64)
                .filter(|n| *n > 0);
            out.push(CustomModelSummary {
                id: id.to_string(),
                name,
                context_window,
                max_tokens,
                reasoning: false,
                accepts_images: false,
            });
        }
        return Ok(out);
    }

    Err("Unrecognized models response format (expected \"data\" or \"models\" array)".to_string())
}

fn resolve_probe_api_key(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.starts_with('!') {
        return None;
    }
    if let Some(var) = trimmed.strip_prefix('$') {
        let var = var
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or(var);
        std::env::var(var).ok().filter(|v| !v.trim().is_empty())
    } else {
        Some(trimmed.to_string())
    }
}

fn origin_of(url: &str) -> Option<String> {
    let scheme_end = url.find("://")?;
    let after_scheme = &url[scheme_end + 3..];
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    Some(format!("{}{}", &url[..scheme_end + 3], authority))
}

fn curl_json_get(url: &str, headers: &[(&str, String)]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    crate::platform::hide_console(&mut cmd);
    cmd.args(["-fsSL", "--max-time", "15", "-K", "-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|error| format!("spawn curl: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Pass Authorization / API key headers via stdin curl config so secrets never show in ps.
        for (name, value) in headers {
            let safe_value = value
                .replace(['\r', '\n'], "")
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            let _ = writeln!(stdin, "header = \"{name}: {safe_value}\"");
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("wait curl: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("HTTP request failed ({})", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Resolves the API key to send for an in-memory background `Load Models` probe:
/// uses the explicit user input if provided, returns `None` if the user chose to
/// clear the stored key, or reads `providers[provider_id].apiKey` strictly in memory
/// inside the background thread (never exposed to UI state or logs).
pub fn resolve_stored_api_key_for_probe(
    agent_dir: &Path,
    provider_id: Option<&str>,
    input_key: Option<&str>,
    clear_api_key: bool,
) -> Option<String> {
    if let Some(explicit) = input_key.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(explicit.to_string());
    }
    if clear_api_key {
        return None;
    }
    let id = provider_id?;
    let root = read_json_object(&models_file(agent_dir)).ok()?;
    root.get("providers")?
        .as_object()?
        .get(id)?
        .as_object()?
        .get("apiKey")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn fetch_endpoint_models(
    base_url: &str,
    api: &str,
    api_key: Option<&str>,
) -> Result<Vec<CustomModelSummary>, String> {
    let base = base_url.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("Base URL must start with http:// or https://".to_string());
    }
    let resolved_key = resolve_probe_api_key(api_key);

    let (primary_url, headers): (String, Vec<(&str, String)>) = match api {
        "anthropic-messages" => {
            let url = if base.ends_with("/v1") {
                format!("{base}/models")
            } else {
                format!("{base}/v1/models")
            };
            let mut h = vec![("anthropic-version", "2023-06-01".to_string())];
            if let Some(key) = &resolved_key {
                h.push(("x-api-key", key.clone()));
            }
            (url, h)
        }
        "google-generative-ai" => {
            let url = format!("{base}/models");
            let mut h = Vec::new();
            if let Some(key) = &resolved_key {
                h.push(("x-goog-api-key", key.clone()));
            }
            (url, h)
        }
        _ => {
            let url = format!("{base}/models");
            let mut h = Vec::new();
            if let Some(key) = &resolved_key {
                h.push(("Authorization", format!("Bearer {key}")));
            }
            (url, h)
        }
    };

    match curl_json_get(&primary_url, &headers) {
        Ok(body) => parse_discovered_models(&body),
        Err(primary_err) if is_local_base_url(base) => {
            if let Some(origin) = origin_of(base) {
                let ollama_url = format!("{origin}/api/tags");
                if let Ok(body) = curl_json_get(&ollama_url, &[]) {
                    return parse_discovered_models(&body);
                }
            }
            Err(primary_err)
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-providers-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn presets_use_canonical_pi_rs_apis_and_mask_api_key_protects_secrets() {
        assert_eq!(PROVIDER_PRESETS.len(), 14);
        for preset in PROVIDER_PRESETS {
            assert!(
                SUPPORTED_PI_APIS.contains(&preset.api),
                "preset {} uses unsupported api {}",
                preset.id,
                preset.api
            );
        }

        assert_eq!(mask_api_key(""), StoredApiKeyView::Empty);
        assert_eq!(mask_api_key("   "), StoredApiKeyView::Empty);
        assert_eq!(
            mask_api_key("$OPENAI_API_KEY"),
            StoredApiKeyView::Reference("$OPENAI_API_KEY".into())
        );
        assert_eq!(
            mask_api_key("!op read op://vault/key"),
            StoredApiKeyView::Reference("!op read op://vault/key".into())
        );

        let masked = mask_api_key("sk-1234567890abcdef");
        match masked {
            StoredApiKeyView::MaskedPlaintext { fingerprint } => {
                assert!(!fingerprint.contains("1234567890"));
                assert!(!fingerprint.contains("sk-1234567890abcdef"));
                assert!(!fingerprint.is_empty());
            }
            other => panic!("expected MaskedPlaintext, got {other:?}"),
        }
    }

    #[test]
    fn upsert_strictly_obeys_deny_unknown_fields_omits_blank_optionals_and_preserves_extra_schema_fields()
    {
        let root = temp_dir("models-strict");
        let agent_dir = root.join("agent");
        fs::create_dir_all(&agent_dir).unwrap();
        let models_path = agent_dir.join("models.json");

        // Seed BOM-prefixed models.json with every valid unexposed pi-plugin-models field
        let initial = json!({
            "$schema": "https://pi.dev/models.schema.json",
            "providers": {
                "acme": {
                    "name": "Acme AI",
                    "baseUrl": "https://old.acme.ai/v1",
                    "apiKey": "sk-secret-9999",
                    "api": "openai-completions",
                    "oauth": { "clientId": "cid" },
                    "headers": { "X-Custom": "1" },
                    "compat": { "supportsDeveloperRole": false },
                    "authHeader": true,
                    "modelOverrides": { "legacy": { "name": "Legacy" } },
                    "models": [
                        {
                            "type": "chat",
                            "output": ["text"],
                            "id": "acme-pro",
                            "name": "Acme Pro",
                            "reasoning": true,
                            "input": ["text", "image"],
                            "contextWindow": 128000,
                            "maxTokens": 8192,
                            "samplingParams": { "temperature": 0.2 },
                            "thinkingLevelMap": { "high": "max" },
                            "cost": { "input": 1.0, "output": 2.0 },
                            "inputLimits": { "maxImageBytes": 1000000 },
                            "promptCache": { "enabled": true }
                        }
                    ]
                }
            }
        });
        fs::write(
            &models_path,
            format!("\u{feff}{}\n", serde_json::to_string_pretty(&initial).unwrap()),
        )
        .unwrap();

        // Loaded summary must never expose raw plaintext secret
        let loaded = load_custom_providers(&agent_dir).unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(matches!(
            loaded[0].api_key_view,
            StoredApiKeyView::MaskedPlaintext { .. }
        ));
        assert!(loaded[0].models[0].accepts_images);
        assert!(loaded[0].models[0].reasoning);

        // Edit baseUrl while leaving api_key_input blank -> preserves secret & extra schema fields
        let updated = upsert_custom_provider(
            &agent_dir,
            &CustomProviderDraft {
                id: "acme".into(),
                original_id: Some("acme".into()),
                name: Some("Acme AI".into()),
                api: "openai-completions".into(),
                base_url: "https://new.acme.ai/v1".into(),
                api_key_input: None,
                clear_api_key: false,
                models: vec![CustomModelSummary {
                    id: "acme-pro".into(),
                    name: Some("Acme Pro".into()),
                    context_window: Some(200_000),
                    max_tokens: Some(8192),
                    reasoning: true,
                    accepts_images: true,
                }],
            },
        )
        .unwrap();
        assert_eq!(updated[0].base_url.as_deref(), Some("https://new.acme.ai/v1"));

        // Add keyless local Ollama provider -> must omit apiKey rather than writing ""
        upsert_custom_provider(
            &agent_dir,
            &CustomProviderDraft {
                id: "ollama".into(),
                original_id: None,
                name: Some("   ".into()),
                api: "openai-completions".into(),
                base_url: "http://127.0.0.1:11434/v1".into(),
                api_key_input: Some("   ".into()),
                clear_api_key: false,
                models: vec![CustomModelSummary {
                    id: "qwen2.5-coder:14b".into(),
                    name: None,
                    context_window: Some(32768),
                    max_tokens: None,
                    reasoning: false,
                    accepts_images: false,
                }],
            },
        )
        .unwrap();

        // Reject context_window == 0 (garde range(min = 1))
        assert!(
            upsert_custom_provider(
                &agent_dir,
                &CustomProviderDraft {
                    id: "bad-ctx".into(),
                    original_id: None,
                    name: None,
                    api: "openai-completions".into(),
                    base_url: "https://bad.example.com/v1".into(),
                    api_key_input: None,
                    clear_api_key: false,
                    models: vec![CustomModelSummary {
                        id: "m1".into(),
                        name: None,
                        context_window: Some(0),
                        max_tokens: None,
                        reasoning: false,
                        accepts_images: false,
                    }],
                },
            )
            .is_err()
        );

        let on_disk: Value =
            serde_json::from_str(&fs::read_to_string(&models_path).unwrap()).unwrap();
        let allowed_top: HashSet<&str> = ["$schema", "providers"].into_iter().collect();
        for key in on_disk.as_object().unwrap().keys() {
            assert!(allowed_top.contains(key.as_str()), "unexpected top key: {key}");
        }

        let allowed_provider: HashSet<&str> = [
            "name",
            "baseUrl",
            "apiKey",
            "api",
            "oauth",
            "headers",
            "compat",
            "authHeader",
            "models",
            "modelOverrides",
        ]
        .into_iter()
        .collect();
        let allowed_model: HashSet<&str> = [
            "type",
            "output",
            "id",
            "name",
            "api",
            "baseUrl",
            "reasoning",
            "thinkingLevelMap",
            "input",
            "inputLimits",
            "promptCache",
            "samplingParamsByThinkingLevel",
            "cost",
            "contextWindow",
            "maxTokens",
            "samplingParams",
            "headers",
            "compat",
        ]
        .into_iter()
        .collect();

        for (pid, pval) in on_disk["providers"].as_object().unwrap() {
            let pobj = pval.as_object().unwrap();
            for key in pobj.keys() {
                assert!(
                    allowed_provider.contains(key.as_str()),
                    "provider {pid} has non-schema key {key}"
                );
            }
            for mval in pobj["models"].as_array().unwrap() {
                for key in mval.as_object().unwrap().keys() {
                    assert!(
                        allowed_model.contains(key.as_str()),
                        "provider {pid} model has non-schema key {key}"
                    );
                }
            }
        }

        let acme = &on_disk["providers"]["acme"];
        assert_eq!(acme["apiKey"], json!("sk-secret-9999"));
        assert_eq!(acme["compat"]["supportsDeveloperRole"], json!(false));
        assert_eq!(acme["headers"]["X-Custom"], json!("1"));
        assert_eq!(acme["oauth"]["clientId"], json!("cid"));
        assert_eq!(acme["authHeader"], json!(true));
        assert_eq!(acme["modelOverrides"]["legacy"]["name"], json!("Legacy"));
        let acme_model = &acme["models"][0];
        assert_eq!(acme_model["type"], json!("chat"));
        assert_eq!(acme_model["output"], json!(["text"]));
        assert_eq!(acme_model["input"], json!(["text", "image"]));
        assert_eq!(acme_model["samplingParams"]["temperature"], json!(0.2));
        assert_eq!(acme_model["thinkingLevelMap"]["high"], json!("max"));
        assert_eq!(acme_model["cost"]["input"], json!(1.0));
        assert_eq!(acme_model["inputLimits"]["maxImageBytes"], json!(1000000));
        assert_eq!(acme_model["promptCache"]["enabled"], json!(true));

        let ollama = &on_disk["providers"]["ollama"];
        assert!(ollama.get("apiKey").is_none(), "blank apiKey must be omitted");
        assert!(ollama.get("name").is_none(), "blank name must be omitted");

        let after_remove = remove_custom_provider(&agent_dir, "ollama").unwrap();
        assert_eq!(after_remove.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_openai_and_ollama_models_discovery_payloads() {
        let openai = serde_json::to_string(&json!({
            "data": [
                {
                    "id": "deepseek-r1",
                    "name": "DeepSeek R1",
                    "context_window": 128000,
                    "reasoning": true
                }
            ]
        }))
        .unwrap();
        let parsed = parse_discovered_models(&openai).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "deepseek-r1");
        assert_eq!(parsed[0].context_window, Some(128000));
        assert!(parsed[0].reasoning);

        let ollama = serde_json::to_string(&json!({
            "models": [
                { "name": "qwen2.5-coder:14b" }
            ]
        }))
        .unwrap();
        let parsed_ollama = parse_discovered_models(&ollama).unwrap();
        assert_eq!(parsed_ollama.len(), 1);
        assert_eq!(parsed_ollama[0].id, "qwen2.5-coder:14b");
    }

    #[test]
    fn load_models_probe_falls_back_to_stored_plaintext_key_unless_cleared() {
        let root = temp_dir("probe-stored-key");
        let agent_dir = root.join("agent");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::write(
            models_file(&agent_dir),
            serde_json::to_string_pretty(&json!({
                "providers": {
                    "acme": {
                        "baseUrl": "https://api.acme.ai/v1",
                        "api": "openai-completions",
                        "apiKey": "sk-live-secret-999"
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        assert_eq!(
            resolve_stored_api_key_for_probe(&agent_dir, Some("acme"), None, false).as_deref(),
            Some("sk-live-secret-999")
        );
        assert_eq!(
            resolve_stored_api_key_for_probe(&agent_dir, Some("acme"), Some("   "), false)
                .as_deref(),
            Some("sk-live-secret-999")
        );
        assert_eq!(
            resolve_stored_api_key_for_probe(&agent_dir, Some("acme"), None, true),
            None
        );
        assert_eq!(
            resolve_stored_api_key_for_probe(
                &agent_dir,
                Some("acme"),
                Some("sk-override"),
                false
            )
            .as_deref(),
            Some("sk-override")
        );

        let _ = fs::remove_dir_all(&root);
    }
}
