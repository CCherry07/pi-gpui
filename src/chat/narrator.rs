//! Dynamic, context-aware focus narrator for folded work groups and thinking
//! traces (ported from Pie's `ProcessFocusNarrator` + `ThinkingHeadlineExtractor`).
//!
//! - While a work group is live, promotes the active tool + concrete target
//!   (`Editing src/App.tsx`, `Running npm test`) or the latest meaningful
//!   reasoning heading/clause from streaming thinking.
//! - Once settled, summarizes the group's semantic thinking focus paired with
//!   concise counted tool facets (`Edited 3 files · Ran 5 commands`), concrete
//!   target names, and aggregated diff stats + modified paths.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::codemode::{self, DiffStats, NestedCallStatus};
use super::folding::WorkGroup;
use super::{Row, ToolStatus};
use crate::sessions;

const GENERIC_HEADINGS: &[&str] = &[
    "plan",
    "planning",
    "thinking",
    "thought",
    "thoughts",
    "summary",
    "analysis",
    "reasoning",
    "notes",
    "note",
    "approach",
    "steps",
    "step",
    "step 1",
    "step 2",
    "step 3",
    "overview",
    "context",
    "goal",
    "计划",
    "思考",
    "分析",
    "总结",
    "思路",
    "步骤",
    "概述",
];

const RAW_CODE_PREFIXES: &[&str] = &[
    "{", "}", "[", "]", "import ", "func ", "fn ", "pub ", "struct ", "class ", "let ", "var ",
    "const ", "return ", "if ", "for ", "while ", "//", "/*", "diff --", "@@ ", "+++", "---",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FocusIcon {
    Thinking,
    Edit,
    Read,
    Command,
    Search,
    Script,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProcessFocusSummary {
    pub title: String,
    pub subtitle: Option<String>,
    pub icon: FocusIcon,
    pub file_icon_path: Option<String>,
    pub diff_stats: Option<DiffStats>,
    pub diff_paths: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ToolFamily {
    Edit,
    Command,
    Search,
    Read,
    Script,
    Other,
}

/// Priority ranking so high-signal outcomes (edits, commands) lead ahead of reads.
const FAMILY_IMPACT_ORDER: &[ToolFamily] = &[
    ToolFamily::Edit,
    ToolFamily::Command,
    ToolFamily::Search,
    ToolFamily::Read,
    ToolFamily::Script,
    ToolFamily::Other,
];

impl ToolFamily {
    fn of(tool_name: &str) -> Self {
        let lower = tool_name.to_ascii_lowercase();
        if codemode::is_codemode(&lower) {
            return Self::Script;
        }
        match lower.as_str() {
            "edit" | "write" | "hashline_edit" | "multiedit" | "patch" | "apply_patch" => {
                Self::Edit
            }
            "bash" | "shell" | "powershell" | "terminal" => Self::Command,
            "grep" | "search" | "ripgrep" | "tool_search" | "find" | "glob" | "ls"
            | "web_search" | "websearch" => Self::Search,
            "read" | "web_extract" | "webfetch" | "fetch" => Self::Read,
            _ => Self::Other,
        }
    }

    fn icon(self) -> FocusIcon {
        match self {
            Self::Edit => FocusIcon::Edit,
            Self::Command => FocusIcon::Command,
            Self::Search => FocusIcon::Search,
            Self::Read => FocusIcon::Read,
            Self::Script => FocusIcon::Script,
            Self::Other => FocusIcon::Tool,
        }
    }

    fn facet_label(self, count: usize) -> String {
        match self {
            Self::Edit => t!("narrator-facet-edit", count = count),
            Self::Command => t!("narrator-facet-command", count = count),
            Self::Search => t!("narrator-facet-search", count = count),
            Self::Read => t!("narrator-facet-read", count = count),
            Self::Script => t!("narrator-facet-script", count = count),
            Self::Other => t!("narrator-facet-tool", count = count),
        }
    }
}

/// Extracts the most recent meaningful focus heading or prose clause from a
/// live streaming thinking trace.
pub(super) fn latest_thinking_focus(text: &str, max_chars: usize) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    // Bound work on long traces to the trailing ~12 KiB aligned on a line break.
    let window = if text.len() > 12_288 {
        let mut start = text.len() - 12_288;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        match text[start..].find('\n') {
            Some(nl) => &text[start + nl + 1..],
            None => &text[start..],
        }
    } else {
        text
    };
    let lines: Vec<&str> = window
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    for line in lines.iter().rev() {
        if let Some(heading) = parse_explicit_heading(line)
            && !is_generic_heading(&heading)
        {
            return Some(clamp_text(&heading, max_chars));
        }
    }
    fallback_intent_clause(&lines, true, max_chars)
}

/// Extracts the best semantic summary title across one or more settled thinking
/// blocks (prefers the first substantive explicit heading, falling back to a
/// clean opening prose clause).
pub(super) fn settled_thinking_focus<'a>(
    thoughts: impl IntoIterator<Item = &'a str>,
    max_chars: usize,
) -> Option<String> {
    let non_empty: Vec<&str> = thoughts
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if non_empty.is_empty() {
        return None;
    }

    for text in &non_empty {
        for raw_line in text.lines() {
            if let Some(heading) = parse_explicit_heading(raw_line)
                && !is_generic_heading(&heading)
            {
                return Some(clamp_text(&heading, max_chars));
            }
        }
    }

    let first_lines: Vec<&str> = non_empty[0].lines().collect();
    fallback_intent_clause(&first_lines, false, max_chars)
}

fn parse_explicit_heading(raw_line: &str) -> Option<String> {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('#') {
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        let rest = &trimmed[hashes..];
        if hashes <= 4 && (rest.starts_with(' ') || rest.starts_with('\t')) {
            let cleaned = clean_decorators(rest);
            if cleaned.chars().count() >= 4 {
                return Some(cleaned);
            }
        }
    }
    if ((trimmed.starts_with("**") && trimmed.ends_with("**"))
        || (trimmed.starts_with("__") && trimmed.ends_with("__")))
        && trimmed.len() > 6
    {
        let inner = &trimmed[2..trimmed.len() - 2];
        if !inner.contains("**") && !inner.contains("__") {
            let cleaned = clean_decorators(inner);
            if cleaned.chars().count() >= 4 {
                return Some(cleaned);
            }
        }
    }
    None
}

fn fallback_intent_clause(lines: &[&str], prefer_latest: bool, max_chars: usize) -> Option<String> {
    let iter: Vec<&str> = if prefer_latest {
        lines.iter().rev().copied().collect()
    } else {
        lines.to_vec()
    };
    let mut inside_code_fence = false;
    for raw_line in iter {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            inside_code_fence = !inside_code_fence;
            continue;
        }
        if inside_code_fence || trimmed.is_empty() || looks_like_raw_code(trimmed) {
            continue;
        }
        let cleaned = clean_decorators(trimmed);
        if cleaned.chars().count() < 4 || is_generic_heading(&cleaned) {
            continue;
        }
        let clause = first_clause(&cleaned, max_chars);
        if clause.chars().count() >= 4 {
            return Some(clause);
        }
    }
    None
}

fn clean_decorators(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    loop {
        let trimmed = s.trim_start_matches(['#', '>', '-', '*', '•', ' ', '\t']);
        if trimmed.len() == s.len() {
            break;
        }
        s = trimmed.to_string();
    }
    s = s.replace("**", "").replace("__", "").replace('`', "");
    s = s.trim().to_string();
    while s.ends_with(':') || s.ends_with('：') {
        s.pop();
        s = s.trim().to_string();
    }
    s
}

fn is_generic_heading(text: &str) -> bool {
    let key = text
        .trim()
        .trim_matches(['.', ':', '：', '!', '！', '?', '？', '…'])
        .to_lowercase();
    key.chars().count() < 2 || GENERIC_HEADINGS.contains(&key.as_str())
}

fn looks_like_raw_code(line: &str) -> bool {
    RAW_CODE_PREFIXES
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

fn first_clause(text: &str, max_chars: usize) -> String {
    let mut chars = text.char_indices().peekable();
    let mut count = 0usize;
    while let Some((idx, ch)) = chars.next() {
        if matches!(ch, '。' | '！' | '？' | '；' | ';' | '\n') && count >= 6 {
            let slice = text[..idx].trim();
            if !slice.is_empty() {
                return clamp_text(slice, max_chars);
            }
        }
        if ch == '.' && count >= 14 {
            let is_end = chars.peek().is_none_or(|(_, next)| next.is_whitespace());
            if is_end {
                let slice = text[..idx].trim();
                if !slice.is_empty() {
                    return clamp_text(slice, max_chars);
                }
            }
        }
        count += 1;
    }
    clamp_text(text, max_chars)
}

fn clamp_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(1).max(1);
    let cut_byte = text
        .char_indices()
        .nth(keep)
        .map_or(text.len(), |(idx, _)| idx);
    let prefix = &text[..cut_byte];
    if let Some(space) = prefix.rfind(' ')
        && prefix[..space].chars().count() >= max_chars / 2
    {
        return format!("{}…", prefix[..space].trim_end());
    }
    format!("{}…", prefix.trim_end())
}

/// Compact whole-second duration matching Pie (`2s`, `1m 14s`, `1h 5m`).
pub(super) fn format_compact_duration(duration_ms: u64) -> String {
    let secs = (duration_ms / 1_000).max(1);
    if secs < 60 {
        return format!("{secs}s");
    }
    if secs < 3_600 {
        let mins = secs / 60;
        let rem = secs % 60;
        return if rem == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m {rem}s")
        };
    }
    let hours = secs / 3_600;
    let mins = (secs % 3_600) / 60;
    if mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {mins}m")
    }
}

/// Localized natural duration for Pie-style completed-turn fold summaries
/// (`"39s"` / `"39秒"`, `"1m 39s"` / `"1分钟 39秒"`, `"1h 5m"` / `"1小时 5分钟"`).
pub(super) fn format_localized_duration(duration_ms: u64) -> String {
    let total = (duration_ms / 1_000).max(1);
    if total < 60 {
        return t!("narrator-dur-s", secs = total);
    }
    if total < 3_600 {
        let mins = total / 60;
        let secs = total % 60;
        return if secs == 0 {
            t!("narrator-dur-m", mins = mins)
        } else {
            t!("narrator-dur-ms", mins = mins, secs = secs)
        };
    }
    let hours = total / 3_600;
    let mins = (total % 3_600) / 60;
    if mins == 0 {
        t!("narrator-dur-h", hours = hours)
    } else {
        t!("narrator-dur-hm", hours = hours, mins = mins)
    }
}

/// Quiet disclosure title for a completed turn folded directly above its final
/// assistant reply (matching Pie's `ProcessFocusNarrator.turnFoldSummaryTitle`):
/// `"Worked for 1m 39s"` / `"用时 1分钟 39秒"`, or `"Thought for 12s"` / `"思考了 12秒"`.
pub(super) fn turn_fold_summary_title(
    thinking_only: bool,
    duration_ms: Option<u64>,
    step_count: usize,
) -> String {
    if let Some(ms) = duration_ms
        && ms >= 500
    {
        let duration = format_localized_duration(ms);
        return if thinking_only {
            t!("chat-turn-thought-for", duration = duration)
        } else {
            t!("chat-turn-worked-for", duration = duration)
        };
    }
    if thinking_only {
        return t!("chat-thought-label");
    }
    if step_count > 0 {
        return t!("chat-group-worked", count = step_count);
    }
    t!("chat-turn-worked-fallback")
}

#[derive(Default)]
struct GroupFacts {
    counts: HashMap<ToolFamily, usize>,
    appearance_order: Vec<ToolFamily>,
    edited_files: Vec<String>,
    read_files: Vec<String>,
    commands: Vec<String>,
    searches: Vec<String>,
    diff_stats: DiffStats,
    diff_paths: Vec<PathBuf>,
    completed_tools: usize,
}

impl GroupFacts {
    fn record_family(&mut self, family: ToolFamily) {
        if !self.counts.contains_key(&family) {
            self.appearance_order.push(family);
        }
        *self.counts.entry(family).or_default() += 1;
    }

    fn push_unique(list: &mut Vec<String>, raw: &str) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !list.iter().any(|existing| existing == trimmed) {
            list.push(trimmed.to_string());
        }
    }

    fn push_diff_path(&mut self, path: PathBuf) {
        if !self.diff_paths.contains(&path) {
            self.diff_paths.push(path);
        }
    }

    fn ordered_families(&self) -> Vec<ToolFamily> {
        let mut ranked = Vec::new();
        for &family in FAMILY_IMPACT_ORDER {
            if self.counts.get(&family).copied().unwrap_or(0) > 0 {
                ranked.push(family);
            }
        }
        for &family in &self.appearance_order {
            if self.counts.get(&family).copied().unwrap_or(0) > 0 && !ranked.contains(&family) {
                ranked.push(family);
            }
        }
        ranked
    }

    fn dominant_icon(&self, fallback: FocusIcon) -> FocusIcon {
        self.ordered_families()
            .first()
            .map(|f| f.icon())
            .unwrap_or(fallback)
    }

    fn concise_facets(&self, exclude: Option<ToolFamily>, max_facets: usize) -> Option<String> {
        let remaining: Vec<ToolFamily> = self
            .ordered_families()
            .into_iter()
            .filter(|&f| Some(f) != exclude)
            .collect();
        if remaining.is_empty() {
            return None;
        }
        let mut parts: Vec<String> = remaining
            .iter()
            .take(max_facets)
            .map(|&f| f.facet_label(self.counts.get(&f).copied().unwrap_or(1)))
            .collect();
        let overflow: usize = remaining
            .iter()
            .skip(max_facets)
            .map(|f| self.counts.get(f).copied().unwrap_or(0))
            .sum();
        if overflow > 0 {
            parts.push(t!("narrator-more", count = overflow));
        }
        Some(parts.join(" · "))
    }
}

fn short_file_name(path: &str) -> String {
    let trimmed = path.trim();
    Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

fn resolve_path(raw: &str, workspace: &Path) -> PathBuf {
    let p = PathBuf::from(raw.trim());
    if p.is_absolute() {
        p
    } else {
        workspace.join(p)
    }
}

impl GroupFacts {
    fn absorb_tool(
        &mut self,
        name: &str,
        target_file: Option<&str>,
        detail: &str,
        stats: Option<DiffStats>,
        resolved_diff_path: Option<PathBuf>,
        completed: bool,
    ) {
        if completed {
            self.completed_tools += 1;
        }
        let family = ToolFamily::of(name);
        self.record_family(family);
        if let Some(s) = stats
            && !s.is_empty()
        {
            self.diff_stats.merge(s);
            if let Some(p) = resolved_diff_path {
                self.push_diff_path(p);
            }
        }
        match family {
            ToolFamily::Edit => {
                if let Some(file) = target_file {
                    Self::push_unique(&mut self.edited_files, &short_file_name(file));
                } else if !detail.trim().is_empty() {
                    Self::push_unique(&mut self.edited_files, &short_file_name(detail));
                }
            }
            ToolFamily::Read => {
                if let Some(file) = target_file {
                    Self::push_unique(&mut self.read_files, &short_file_name(file));
                } else if !detail.trim().is_empty() {
                    Self::push_unique(&mut self.read_files, &short_file_name(detail));
                }
            }
            ToolFamily::Command => {
                let cmd = sessions::one_line(detail, 36);
                Self::push_unique(&mut self.commands, &cmd);
            }
            ToolFamily::Search => {
                let q = sessions::one_line(detail, 32);
                Self::push_unique(&mut self.searches, &q);
            }
            ToolFamily::Script | ToolFamily::Other => {}
        }
    }
}

fn collect_facts(rows: &[Row], members: &[usize], workspace: &Path) -> GroupFacts {
    let mut facts = GroupFacts::default();

    for &idx in members {
        let Some(Row::Tool {
            name,
            detail,
            file,
            status,
            diff_stats,
            codemode_details,
            ..
        }) = rows.get(idx)
        else {
            continue;
        };

        if let Some(details) = codemode_details.as_deref()
            && !details.nested_calls.is_empty()
        {
            for nested in &details.nested_calls {
                let resolved = nested.path.as_deref().map(|p| resolve_path(p, workspace));
                facts.absorb_tool(
                    &nested.tool_name,
                    nested.path.as_deref(),
                    &nested.summary,
                    nested.diff_stats,
                    resolved,
                    nested.status != NestedCallStatus::Running,
                );
            }
            continue;
        }

        let resolved = file.as_ref().map(|f| f.resolved_path(workspace));
        let file_str = resolved.as_ref().map(|p| p.to_string_lossy().into_owned());
        facts.absorb_tool(
            name,
            file_str.as_deref(),
            detail,
            *diff_stats,
            resolved,
            *status != ToolStatus::Running,
        );
    }

    facts
}

fn live_tool_phrase(tool_name: &str, target_file: Option<&str>, detail: &str) -> (String, FocusIcon) {
    let lower = tool_name.to_ascii_lowercase();
    if codemode::is_codemode(&lower) {
        let summary = sessions::one_line(detail, 46);
        let title = if summary.is_empty() {
            t!("narrator-live-script-generic")
        } else {
            t!("narrator-live-script", target = summary)
        };
        return (title, FocusIcon::Script);
    }
    match lower.as_str() {
        "read" => {
            let name = target_file
                .map(short_file_name)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    let s = short_file_name(detail);
                    (!s.is_empty()).then_some(s)
                });
            let title = match name {
                Some(target) => t!("narrator-live-reading", target = target),
                None => t!("narrator-live-reading-file"),
            };
            (title, FocusIcon::Read)
        }
        "write" => {
            let name = target_file
                .map(short_file_name)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    let s = short_file_name(detail);
                    (!s.is_empty()).then_some(s)
                });
            let title = match name {
                Some(target) => t!("narrator-live-creating", target = target),
                None => t!("narrator-live-creating-file"),
            };
            (title, FocusIcon::Edit)
        }
        "edit" | "hashline_edit" | "multiedit" | "patch" | "apply_patch" => {
            let name = target_file
                .map(short_file_name)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    let s = short_file_name(detail);
                    (!s.is_empty()).then_some(s)
                });
            let title = match name {
                Some(target) => t!("narrator-live-editing", target = target),
                None => t!("narrator-live-editing-file"),
            };
            (title, FocusIcon::Edit)
        }
        "bash" | "shell" | "powershell" | "terminal" => {
            let cmd = sessions::one_line(detail, 48);
            let title = if cmd.is_empty() {
                t!("narrator-live-running-cmd")
            } else {
                t!("narrator-live-running", target = cmd)
            };
            (title, FocusIcon::Command)
        }
        "grep" | "search" | "ripgrep" | "tool_search" | "web_search" | "websearch" => {
            let q = sessions::one_line(detail, 40);
            let title = if q.is_empty() {
                t!("narrator-live-searching-code")
            } else {
                t!("narrator-live-searching", target = q)
            };
            (title, FocusIcon::Search)
        }
        "find" | "glob" | "ls" => {
            let q = sessions::one_line(detail, 40);
            let title = if q.is_empty() {
                t!("narrator-live-finding-files")
            } else {
                t!("narrator-live-finding", target = q)
            };
            (title, FocusIcon::Search)
        }
        _ => {
            let detail = sessions::one_line(detail, 40);
            let target = if detail.is_empty() {
                tool_name.to_string()
            } else {
                format!("{tool_name} · {detail}")
            };
            (t!("narrator-live-running", target = target), FocusIcon::Tool)
        }
    }
}

fn concrete_files_title(files: &[String], is_edit: bool) -> String {
    match files {
        [first] => {
            if is_edit {
                t!("narrator-edited-one", first = first)
            } else {
                t!("narrator-read-one", first = first)
            }
        }
        [first, second] => {
            if is_edit {
                t!("narrator-edited-two", first = first, second = second)
            } else {
                t!("narrator-read-two", first = first, second = second)
            }
        }
        [first, rest @ ..] => {
            let rem = rest.len();
            if is_edit {
                t!("narrator-edited-many", first = first, rest = rem)
            } else {
                t!("narrator-read-many", first = first, rest = rem)
            }
        }
        [] => String::new(),
    }
}

fn single_family_title(family: ToolFamily, facts: &GroupFacts) -> String {
    let count = facts.counts.get(&family).copied().unwrap_or(1);
    match family {
        ToolFamily::Edit if !facts.edited_files.is_empty() => {
            concrete_files_title(&facts.edited_files, true)
        }
        ToolFamily::Read if !facts.read_files.is_empty() => {
            concrete_files_title(&facts.read_files, false)
        }
        ToolFamily::Command if !facts.commands.is_empty() => {
            let first = &facts.commands[0];
            if count <= 1 {
                t!("narrator-ran-one", first = first)
            } else {
                t!("narrator-ran-many", first = first, rest = count - 1)
            }
        }
        ToolFamily::Search if !facts.searches.is_empty() => {
            let first = &facts.searches[0];
            if count <= 1 {
                t!("narrator-searched-one", first = first)
            } else {
                t!("narrator-searched-many", first = first, rest = count - 1)
            }
        }
        _ => family.facet_label(count),
    }
}

/// Synthesizes a Pie-style dynamic focus summary for a folded `WorkGroup`.
pub(super) fn summarize_work_group(
    rows: &[Row],
    group: &WorkGroup,
    workspace: &Path,
    include_thinking: bool,
) -> ProcessFocusSummary {
    let facts = collect_facts(rows, &group.members, workspace);
    let diff_stats = (!facts.diff_stats.is_empty()).then_some(facts.diff_stats);
    let diff_paths = facts.diff_paths.clone();

    let thoughts: Vec<&str> = if include_thinking {
        group
            .members
            .iter()
            .copied()
            .chain(group.trailing_thought_row)
            .filter_map(|idx| match rows.get(idx) {
                Some(Row::Assistant { thinking, .. }) => Some(thinking.iter().map(String::as_str)),
                _ => None,
            })
            .flatten()
            .collect()
    } else {
        Vec::new()
    };

    // 1. Live narration: active tool > streaming thinking > latest thinking > working fallback.
    if group.live {
        for &idx in group.members.iter().rev() {
            if let Some(Row::Tool {
                name,
                detail,
                file,
                status: ToolStatus::Running,
                codemode_details,
                ..
            }) = rows.get(idx)
            {
                let (title, icon, active_file_path) = if let Some(details) = codemode_details.as_deref()
                    && let Some(running_nested) = details
                        .nested_calls
                        .iter()
                        .rev()
                        .find(|c| c.status == NestedCallStatus::Running)
                {
                    let (t, ic) = live_tool_phrase(
                        &running_nested.tool_name,
                        running_nested.path.as_deref(),
                        &running_nested.summary,
                    );
                    (t, ic, running_nested.path.clone())
                } else {
                    let file_str = file
                        .as_ref()
                        .map(|f| f.resolved_path(workspace).to_string_lossy().into_owned());
                    let (t, ic) = live_tool_phrase(name, file_str.as_deref(), detail);
                    (t, ic, file_str)
                };
                let subtitle = (facts.completed_tools >= 2)
                    .then(|| t!("narrator-completed", count = facts.completed_tools));
                return ProcessFocusSummary {
                    title,
                    subtitle,
                    icon,
                    file_icon_path: active_file_path,
                    diff_stats,
                    diff_paths,
                };
            }
        }

        if include_thinking {
            for &idx in group.members.iter().rev() {
                if let Some(Row::Assistant {
                    thinking,
                    streaming: true,
                    ..
                }) = rows.get(idx)
                    && let Some(last_thought) = thinking.iter().rev().find(|s| !s.trim().is_empty())
                {
                    let title = latest_thinking_focus(last_thought, 74)
                        .unwrap_or_else(|| t!("narrator-thinking"));
                    return ProcessFocusSummary {
                        title,
                        subtitle: facts.concise_facets(None, 2),
                        icon: FocusIcon::Thinking,
                        file_icon_path: None,
                        diff_stats,
                        diff_paths,
                    };
                }
            }
            if let Some(last_thought) = thoughts.iter().rev().find(|s| !s.trim().is_empty())
                && let Some(focus) = latest_thinking_focus(last_thought, 74)
            {
                return ProcessFocusSummary {
                    title: focus,
                    subtitle: facts.concise_facets(None, 2),
                    icon: facts.dominant_icon(FocusIcon::Thinking),
                    file_icon_path: None,
                    diff_stats,
                    diff_paths,
                };
            }
        }

        return ProcessFocusSummary {
            title: t!("narrator-working"),
            subtitle: facts.concise_facets(None, 2),
            icon: facts.dominant_icon(FocusIcon::Thinking),
            file_icon_path: None,
            diff_stats,
            diff_paths,
        };
    }

    // 2. Settled narration: semantic thinking focus > concrete single-family > concrete edits > prioritized facets.
    let has_tools = !facts.counts.is_empty();
    let default_icon = if has_tools {
        facts.dominant_icon(FocusIcon::Tool)
    } else {
        FocusIcon::Thinking
    };

    if include_thinking
        && let Some(heading) = settled_thinking_focus(thoughts.iter().copied(), 72)
    {
        return ProcessFocusSummary {
            title: heading,
            subtitle: facts.concise_facets(None, 3),
            icon: if has_tools {
                default_icon
            } else {
                FocusIcon::Thinking
            },
            file_icon_path: None,
            diff_stats,
            diff_paths,
        };
    }

    let ordered = facts.ordered_families();
    if ordered.len() == 1 {
        let sole = ordered[0];
        let single_file = match sole {
            ToolFamily::Edit if facts.edited_files.len() == 1 => Some(facts.edited_files[0].clone()),
            ToolFamily::Read if facts.read_files.len() == 1 => Some(facts.read_files[0].clone()),
            _ => None,
        };
        return ProcessFocusSummary {
            title: single_family_title(sole, &facts),
            subtitle: None,
            icon: sole.icon(),
            file_icon_path: single_file,
            diff_stats,
            diff_paths,
        };
    }

    if !facts.edited_files.is_empty() {
        let single_file = (facts.edited_files.len() == 1).then(|| facts.edited_files[0].clone());
        return ProcessFocusSummary {
            title: concrete_files_title(&facts.edited_files, true),
            subtitle: facts.concise_facets(Some(ToolFamily::Edit), 2),
            icon: FocusIcon::Edit,
            file_icon_path: single_file,
            diff_stats,
            diff_paths,
        };
    }

    if let Some(facets) = facts.concise_facets(None, 3) {
        return ProcessFocusSummary {
            title: facets,
            subtitle: None,
            icon: default_icon,
            file_icon_path: None,
            diff_stats,
            diff_paths,
        };
    }

    // Commentary-only settled group without thinking or tools: preview the commentary line.
    for &idx in &group.members {
        if let Some(Row::Assistant { text, .. }) = rows.get(idx)
            && !text.trim().is_empty()
            && let Some(clause) = settled_thinking_focus([text.as_str()], 72)
        {
            return ProcessFocusSummary {
                title: clause,
                subtitle: None,
                icon: FocusIcon::Thinking,
                file_icon_path: None,
                diff_stats,
                diff_paths,
            };
        }
    }

    ProcessFocusSummary {
        title: group.kind.label(),
        subtitle: None,
        icon: default_icon,
        file_icon_path: None,
        diff_stats,
        diff_paths,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_explicit_bold_and_markdown_headings_skipping_generic_ones() {
        let trace = "\
**Plan**
Let me check the files.
**Diagnosing diff filter mismatch**
Inspecting src/diff.rs now.";
        assert_eq!(
            latest_thinking_focus(trace, 72).as_deref(),
            Some("Diagnosing diff filter mismatch")
        );
        assert_eq!(
            settled_thinking_focus([trace], 72).as_deref(),
            Some("Diagnosing diff filter mismatch")
        );

        let atx = "## 检查跨仓库 Git 根目录\n先看 load_changes。";
        assert_eq!(
            settled_thinking_focus([atx], 72).as_deref(),
            Some("检查跨仓库 Git 根目录")
        );
    }

    #[test]
    fn falls_back_to_natural_prose_clause_skipping_code_fences() {
        let trace = "\
```rust
let x = 1;
```
The user asks \"现在的代码是什么样子的啊？\" — let's inspect the repo layout first.";
        let focus = settled_thinking_focus([trace], 40).unwrap();
        assert!(focus.starts_with("The user asks"));
        assert!(focus.chars().count() <= 40);
    }

    #[test]
    fn formats_compact_durations() {
        assert_eq!(format_compact_duration(400), "1s");
        assert_eq!(format_compact_duration(2_400), "2s");
        assert_eq!(format_compact_duration(74_000), "1m 14s");
        assert_eq!(format_compact_duration(120_000), "2m");
    }

    #[test]
    fn summarizes_live_and_settled_work_groups_with_focus_and_facets() {
        use std::collections::BTreeMap;
        use crate::chat::file_target::FileTarget;
        use crate::chat::folding::GroupKind;
        use crate::chat::{ToolCall, ToolLog};

        let edit_tool = |path: &str, status: ToolStatus, added: usize, removed: usize| Row::Tool {
            name: "edit".into(),
            detail: path.into(),
            call: ToolCall::default(),
            file: FileTarget::from_mention(path),
            status,
            output: String::new(),
            images: Vec::new(),
            expanded: None,
            view: None,
            log: Box::new(ToolLog::default()),
            links: Vec::new(),
            diff_stats: Some(DiffStats { added, removed }),
            codemode_details: None,
            assistant_speed: None,
        };
        let bash_tool = |cmd: &str, status: ToolStatus| Row::Tool {
            name: "bash".into(),
            detail: cmd.into(),
            call: ToolCall::default(),
            file: None,
            status,
            output: String::new(),
            images: Vec::new(),
            expanded: None,
            view: None,
            log: Box::new(ToolLog::default()),
            links: Vec::new(),
            diff_stats: None,
            codemode_details: None,
            assistant_speed: None,
        };

        let rows = vec![
            Row::Assistant {
                at: Some(1_000),
                text: String::new(),
                thinking: vec!["**Fixing keyboard navigation**\nLet's update App.tsx.".into()],
                streaming: false,
                error: None,
                thought_overrides: BTreeMap::new(),
                speed: None,
                phase: None,
                has_sibling_tool_call: true,
                stop_reason: None,
                split_prelude: false,
            },
            edit_tool("src/App.tsx", ToolStatus::Done, 12, 4),
            bash_tool("npm test", ToolStatus::Running),
        ];
        let ws = Path::new("/repo/pie-demo");

        let live_group = WorkGroup {
            anchor: 0,
            members: vec![0, 1, 2],
            kind: GroupKind::Worked(3),
            live: true,
            failed_count: 0,
            duration_ms: 0,
            started_at: Some(1_000),
            settled_at: None,
            trailing_thought_row: None,
            turn_summary: false,
            thinking_only: false,
            step_count: 3,
        };
        let live_summary = summarize_work_group(&rows, &live_group, ws, true);
        assert_eq!(live_summary.icon, FocusIcon::Command);
        assert!(live_summary.title.contains("npm test"));
        assert_eq!(
            live_summary.diff_stats,
            Some(DiffStats {
                added: 12,
                removed: 4
            })
        );
        assert_eq!(live_summary.diff_paths, vec![PathBuf::from("/repo/pie-demo/src/App.tsx")]);

        let settled_group = WorkGroup {
            live: false,
            settled_at: Some(3_400),
            ..live_group
        };
        let settled_summary = summarize_work_group(&rows, &settled_group, ws, true);
        assert_eq!(settled_summary.title, "Fixing keyboard navigation");
        assert!(settled_summary.subtitle.is_some());
        assert_eq!(settled_summary.icon, FocusIcon::Edit);

        let turn_title = turn_fold_summary_title(false, Some(99_000), 5);
        assert!(turn_title.contains("1m 39s") || turn_title.contains("1分钟 39秒"));
    }
}
