//! Pie-style Codemode JS script parser and summary extractor.
//!
//! Turns opaque `{ "code": "const jobs=[\n[\"release smoke\", ()=>tools.bash(...)]]" }`
//! arguments into concise, scannable summaries (`release smoke, model fixture (+3)`
//! or `read, grep, bash · 6 lines`) and clean syntax-highlighted JS source.

use std::path::PathBuf;

use serde_json::Value;

/// Added/removed line counts parsed from a file-writing tool or nested call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DiffStats {
    pub added: usize,
    pub removed: usize,
}

impl DiffStats {
    pub fn is_empty(self) -> bool {
        self.added == 0 && self.removed == 0
    }

    pub fn merge(&mut self, other: Self) {
        self.added += other.added;
        self.removed += other.removed;
    }
}

/// One tool call executed inside a `codemode` sandbox script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CodemodeNestedCall {
    pub id: String,
    pub tool_name: String,
    pub summary: String,
    pub path: Option<String>,
    pub status: NestedCallStatus,
    pub duration_ms: Option<u64>,
    pub diff_stats: Option<DiffStats>,
    pub output: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NestedCallStatus {
    Running,
    Done,
    Failed,
}

/// Structured details reported by `pi-rs` codemode tool execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CodemodeDetails {
    pub nested_calls: Vec<CodemodeNestedCall>,
    pub console: Vec<String>,
    pub script_error: Option<String>,
    pub full_output_path: Option<PathBuf>,
}

impl CodemodeDetails {
    pub fn is_empty(&self) -> bool {
        self.nested_calls.is_empty() && self.console.is_empty() && self.script_error.is_none()
    }
}

/// Parses structured `nestedCalls`, `console`, `scriptError`, and `fullOutputPath`
/// from a codemode `toolResult` / `partialResult` payload.
pub(super) fn parse_codemode_details(result: &Value) -> Option<CodemodeDetails> {
    let details = &result["details"];
    if !details.is_object() {
        return None;
    }
    let nested_calls: Vec<CodemodeNestedCall> = details
        .get("nestedCalls")
        .or_else(|| details.get("calls"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(idx, item)| {
            let tool_name = item["toolName"]
                .as_str()
                .or_else(|| item["name"].as_str())
                .or_else(|| item["tool"].as_str())?
                .to_string();
            let id = item["id"]
                .as_str()
                .or_else(|| item["callId"].as_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("nested-{idx}"));
            let path = item["path"]
                .as_str()
                .or_else(|| item["args"]["path"].as_str())
                .or_else(|| item["args"]["file_path"].as_str())
                .map(str::to_string);
            let summary = item["summary"]
                .as_str()
                .or_else(|| item["detail"].as_str())
                .or(path.as_deref())
                .or_else(|| item["args"]["command"].as_str())
                .or_else(|| item["args"]["pattern"].as_str())
                .or_else(|| item["args"]["query"].as_str())
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            let status = if item["isError"].as_bool() == Some(true)
                || matches!(item["status"].as_str(), Some("error" | "failed"))
            {
                NestedCallStatus::Failed
            } else if matches!(item["status"].as_str(), Some("running" | "pending")) {
                NestedCallStatus::Running
            } else {
                NestedCallStatus::Done
            };
            let duration_ms = item["durationMs"].as_u64();
            let output = item["diff"]
                .as_str()
                .or_else(|| item["output"].as_str())
                .or_else(|| item["result"].as_str())
                .or_else(|| item["error"].as_str())
                .unwrap_or_default()
                .to_string();
            let diff_stats = extract_diff_stats(&tool_name, &output, item);
            Some(CodemodeNestedCall {
                id,
                tool_name,
                summary,
                path,
                status,
                duration_ms,
                diff_stats,
                output,
            })
        })
        .collect();

    let console: Vec<String> = details
        .get("console")
        .or_else(|| details.get("logs"))
        .and_then(|v| {
            if let Some(arr) = v.as_array() {
                Some(
                    arr.iter()
                        .filter_map(|entry| {
                            entry
                                .as_str()
                                .or_else(|| entry["message"].as_str())
                                .or_else(|| entry["text"].as_str())
                                .map(str::to_string)
                        })
                        .collect(),
                )
            } else {
                v.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.lines().map(str::to_string).collect())
            }
        })
        .unwrap_or_default();

    let script_error = details
        .get("scriptError")
        .or_else(|| details.get("error"))
        .and_then(|v| {
            v.as_str()
                .or_else(|| v["message"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });

    let full_output_path = details["fullOutputPath"].as_str().map(PathBuf::from);
    let parsed = CodemodeDetails {
        nested_calls,
        console,
        script_error,
        full_output_path,
    };
    (!parsed.is_empty()).then_some(parsed)
}

/// Counts `+A -D` diff stats from a tool result (`details.diff`, `details.patch`,
/// explicit `additions`/`deletions`, or unified diff output).
pub(super) fn extract_diff_stats(
    tool_name: &str,
    output: &str,
    details: &Value,
) -> Option<DiffStats> {
    let lower = tool_name.to_ascii_lowercase();
    let is_write = matches!(
        lower.as_str(),
        "edit" | "write" | "patch" | "apply_patch" | "multi_edit" | "replace_file_content"
    ) || lower.ends_with("_edit")
        || lower.ends_with("_write");
    if !is_write {
        return None;
    }

    if let (Some(added), Some(removed)) = (
        details["additions"]
            .as_u64()
            .or_else(|| details["linesAdded"].as_u64()),
        details["deletions"]
            .as_u64()
            .or_else(|| details["linesRemoved"].as_u64()),
    ) {
        let stats = DiffStats {
            added: added as usize,
            removed: removed as usize,
        };
        if !stats.is_empty() {
            return Some(stats);
        }
    }

    let diff_source = details["diff"]
        .as_str()
        .or_else(|| details["patch"].as_str())
        .unwrap_or(output);
    let mut stats = count_unified_diff(diff_source);
    if stats.is_empty()
        && lower == "write"
        && let Some(content) = details["content"]
            .as_str()
            .or_else(|| details["args"]["content"].as_str())
    {
        stats.added = content.lines().count();
    }
    (!stats.is_empty()).then_some(stats)
}

fn count_unified_diff(text: &str) -> DiffStats {
    let mut stats = DiffStats::default();
    for line in text.lines() {
        if (line.starts_with('+') && !line.starts_with("+++"))
            || line.trim_start().starts_with("+ ")
        {
            stats.added += 1;
        } else if (line.starts_with('-') && !line.starts_with("---"))
            || line.trim_start().starts_with("- ")
        {
            stats.removed += 1;
        }
    }
    stats
}

pub fn is_codemode(name: &str) -> bool {
    name.eq_ignore_ascii_case("codemode") || name.eq_ignore_ascii_case("code_mode")
}

/// Extracts the raw JavaScript source string from Codemode tool arguments.
pub fn extract_code(args: &Value) -> Option<String> {
    args.get("code")
        .and_then(Value::as_str)
        .or_else(|| args.get("script").and_then(Value::as_str))
        .map(|s| s.trim_end().to_string())
        .filter(|s| !s.is_empty())
}

/// Summarizes a Codemode JavaScript snippet for the compact `# Code ...` row:
/// 1. Named job tuples like `["release smoke", () => ...]` -> `release smoke, model fixture (+3)`
/// 2. Distinct `tools.<name>(` calls + line count -> `read, grep, bash · 6 lines`
/// 3. Fallback line count or single-line preview.
pub fn summarize_js(code: &str) -> String {
    let job_labels = extract_job_labels(code);
    if !job_labels.is_empty() {
        let shown: Vec<&str> = job_labels.iter().take(2).map(String::as_str).collect();
        let extra = job_labels.len().saturating_sub(shown.len());
        return if extra > 0 {
            format!("{} (+{extra})", shown.join(", "))
        } else {
            shown.join(", ")
        };
    }

    let mut called: Vec<&str> = Vec::new();
    for chunk in code.split("tools.").skip(1) {
        let name: &str = chunk
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        if !name.is_empty() && !called.contains(&name) {
            called.push(name);
        }
    }

    let line_count = code.lines().count().max(1);
    if !called.is_empty() {
        let names = called.into_iter().take(3).collect::<Vec<_>>().join(", ");
        if line_count > 1 {
            format!("{names} · {}", t!("chat-codemode-lines", count = line_count))
        } else {
            names
        }
    } else if line_count > 1 {
        t!("chat-codemode-lines", count = line_count)
    } else {
        collapse_preview(code, 64)
    }
}

/// Scans `code` for tuple-style job entries such as `["label", () => ...]` or
/// `['label', async () => ...]` across both multiline and compact JS snippets.
fn extract_job_labels(code: &str) -> Vec<String> {
    let mut labels = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'[' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let quote = bytes[j];
                let start = j + 1;
                let mut k = start;
                while k < bytes.len() && bytes[k] != quote && bytes[k] != b'\n' {
                    if bytes[k] == b'\\' {
                        k += 2;
                    } else {
                        k += 1;
                    }
                }
                if k < bytes.len() && bytes[k] == quote {
                    let mut after = k + 1;
                    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
                        after += 1;
                    }
                    // Verify this tuple is a job entry (`["label", () =>` or `["label", async`).
                    if after < bytes.len() && bytes[after] == b',' {
                        let tail = code[after + 1..].trim_start();
                        let looks_like_fn = tail.starts_with('(')
                            || tail.starts_with("async")
                            || tail.starts_with("function");
                        if looks_like_fn {
                            let label = code[start..k].trim();
                            if !label.is_empty()
                                && label.chars().count() <= 48
                                && !labels.iter().any(|existing| existing == label)
                            {
                                labels.push(label.to_string());
                            }
                        }
                    }
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    labels
}

fn collapse_preview(code: &str, max_chars: usize) -> String {
    let collapsed: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (idx, ch) in collapsed.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_named_jobs_from_multiline_and_compact_scripts() {
        let multiline = r#"const jobs = [
  ["release config files", () => tools.read({path: "Cargo.toml"})],
  ["remote latest", () => tools.bash({command: "git status"})],
  ["ci logs", async () => tools.bash({command: "gh run view"})]
];"#;
        assert_eq!(
            summarize_js(multiline),
            "release config files, remote latest (+1)"
        );

        let compact = r#"const jobs=[["release smoke",()=>tools.bash({})],["model fixture",()=>tools.read({})],["a",()=>tools.read({})],["b",()=>tools.read({})],["c",()=>tools.read({})]];"#;
        assert_eq!(summarize_js(compact), "release smoke, model fixture (+3)");
    }

    #[test]
    fn falls_back_to_tool_names_and_line_count() {
        let script =
            "const a = await tools.read({path: 'a'});\nconst b = await tools.grep({pattern: 'x'});\nawait tools.bash({command: 'ls'});";
        assert_eq!(summarize_js(script), "read, grep, bash · 3 lines");
    }

    #[test]
    fn extracts_code_field_from_args() {
        let args = json!({ "code": "await tools.read({ path: 'Cargo.toml' });\n" });
        assert_eq!(
            extract_code(&args).as_deref(),
            Some("await tools.read({ path: 'Cargo.toml' });")
        );
    }

    #[test]
    fn parses_codemode_nested_calls_and_diff_stats() {
        let result = json!({
            "details": {
                "nestedCalls": [
                    {
                        "id": "c1",
                        "toolName": "edit",
                        "path": "src/main.rs",
                        "status": "done",
                        "durationMs": 42,
                        "diff": "-old\n+new1\n+new2"
                    },
                    {
                        "id": "c2",
                        "toolName": "bash",
                        "summary": "cargo test",
                        "isError": true,
                        "output": "assertion failed"
                    }
                ],
                "console": ["checked 2 files"],
                "scriptError": "exit code 1"
            }
        });
        let details = parse_codemode_details(&result).expect("codemode details");
        assert_eq!(details.nested_calls.len(), 2);
        assert_eq!(
            details.nested_calls[0].diff_stats,
            Some(DiffStats {
                added: 2,
                removed: 1
            })
        );
        assert_eq!(details.nested_calls[1].status, NestedCallStatus::Failed);
        assert_eq!(details.console, vec!["checked 2 files"]);
        assert_eq!(details.script_error.as_deref(), Some("exit code 1"));
    }
}
