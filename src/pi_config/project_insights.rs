//! Project & multi-repo startup context analyzer (`AGENTS.md`, `CLAUDE.md`,
//! `SYSTEM.md`, `APPEND_SYSTEM.md`, Skills XML catalog, Sessions, and MCP).

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::pi::Launch;
use crate::pi_config::{git_env, mcp, skills};
use crate::trust::{self, TrustState};

pub const DEFAULT_REFERENCE_WINDOW_TOKENS: u64 = 200_000;
pub const INIT_CONTEXT_WARN_TOKENS: u64 = 12_000;

const CONTEXT_CANDIDATES: &[&str] = &[
    "AGENTS.override.md",
    "AGENTS.md",
    "AGENTS.MD",
    "CLAUDE.md",
    "CLAUDE.MD",
];

const MAX_INSPECTED_SESSIONS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextContributorKind {
    MemoryFile,
    SystemPrompt,
    SkillsCatalog,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextContributor {
    pub kind: ContextContributorKind,
    pub label: String,
    pub scope_label: String,
    pub path: Option<PathBuf>,
    pub bytes: u64,
    pub lines: usize,
    pub est_tokens: u64,
    pub active: bool,
    pub inactive_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoInsightSummary {
    pub root: PathBuf,
    pub label: String,
    pub branch: Option<String>,
    pub dirty_files: usize,
    pub init_tokens: u64,
    pub instruction_files: usize,
    pub project_skills: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionInsightRow {
    pub path: PathBuf,
    pub title: String,
    pub modified: SystemTime,
    pub size_bytes: u64,
    pub message_count: usize,
    pub is_worktree: bool,
}

#[derive(Clone, Debug)]
pub struct ProjectInsightsSnapshot {
    pub project_root: PathBuf,
    pub focused_root: PathBuf,
    pub project_trust: TrustState,
    pub init_tokens_total: u64,
    pub memory_tokens: u64,
    pub system_tokens: u64,
    pub skills_catalog_tokens: u64,
    pub reference_window_tokens: u64,
    pub init_context_warn: bool,
    pub contributors: Vec<ContextContributor>,
    pub repos: Vec<RepoInsightSummary>,
    pub sessions: Vec<SessionInsightRow>,
    pub total_session_bytes: u64,
    pub total_messages: usize,
    pub recent_7d_sessions: usize,
    pub worktree_sessions: usize,
    pub skills: Vec<skills::SkillEntry>,
    pub model_visible_skills: usize,
    pub mcp_servers: Vec<mcp::McpServerEntry>,
}

pub fn estimate_tokens_bytes_div_4(bytes: u64) -> u64 {
    bytes / 4
}

pub fn skill_catalog_bytes(skill: &skills::SkillEntry) -> u64 {
    let xml = format!(
        "  <skill>\n    <name>{}</name>\n    <description>{}</description>\n    <location>{}</location>\n  </skill>\n",
        skill.name,
        skill.description,
        skill.path.display()
    );
    xml.len() as u64
}

pub fn skill_catalog_tokens(skill: &skills::SkillEntry) -> u64 {
    estimate_tokens_bytes_div_4(skill_catalog_bytes(skill))
}

pub fn analyze(
    agent_dir: &Path,
    project_root: &Path,
    focused_subrepo: Option<&Path>,
    git_exec: &str,
    launches: &[Launch],
) -> ProjectInsightsSnapshot {
    let focused_root = focused_subrepo
        .map(Path::to_path_buf)
        .unwrap_or_else(|| project_root.to_path_buf());
    let project_trust = trust::evaluate(&focused_root, Some(agent_dir), None);

    let skills_snap = skills::load_skills(agent_dir, Some(&focused_root)).ok();
    let skill_entries = skills_snap.map(|s| s.skills).unwrap_or_default();

    let ctx = analyze_context(agent_dir, &focused_root, project_trust, &skill_entries);
    let repos = discover_repo_summaries(agent_dir, project_root, git_exec);
    let (sessions, total_session_bytes, total_messages, recent_7d_sessions, worktree_sessions) =
        inspect_sessions(&focused_root, launches);
    let mcp_servers = mcp::load_disk(agent_dir, Some(&focused_root)).servers;

    let init_tokens_total = ctx
        .memory_tokens
        .saturating_add(ctx.system_tokens)
        .saturating_add(ctx.skills_catalog_tokens);
    let init_context_warn = init_tokens_total > INIT_CONTEXT_WARN_TOKENS
        || init_tokens_total.saturating_mul(10) > DEFAULT_REFERENCE_WINDOW_TOKENS;

    ProjectInsightsSnapshot {
        project_root: project_root.to_path_buf(),
        focused_root,
        project_trust,
        init_tokens_total,
        memory_tokens: ctx.memory_tokens,
        system_tokens: ctx.system_tokens,
        skills_catalog_tokens: ctx.skills_catalog_tokens,
        reference_window_tokens: DEFAULT_REFERENCE_WINDOW_TOKENS,
        init_context_warn,
        contributors: ctx.contributors,
        repos,
        sessions,
        total_session_bytes,
        total_messages,
        recent_7d_sessions,
        worktree_sessions,
        skills: skill_entries,
        model_visible_skills: ctx.model_visible_skills,
        mcp_servers,
    }
}

struct ContextAnalysis {
    memory_tokens: u64,
    system_tokens: u64,
    skills_catalog_tokens: u64,
    model_visible_skills: usize,
    contributors: Vec<ContextContributor>,
}

fn analyze_context(
    agent_dir: &Path,
    root: &Path,
    project_trust: TrustState,
    skill_entries: &[skills::SkillEntry],
) -> ContextAnalysis {
    let mut contributors = Vec::new();
    let mut memory_tokens = 0_u64;
    let mut system_tokens = 0_u64;
    let mut seen_paths = HashSet::new();

    // 1. Global memory file (<agent_dir>/AGENTS.override.md | AGENTS.md | CLAUDE.md)
    if let Some((path, content)) = load_context_from_dir(agent_dir) {
        let canon = canonicalize(&path);
        seen_paths.insert(canon);
        let bytes = content.len() as u64;
        let lines = count_lines(&content);
        let est = estimate_tokens_bytes_div_4(bytes);
        memory_tokens = memory_tokens.saturating_add(est);
        contributors.push(ContextContributor {
            kind: ContextContributorKind::MemoryFile,
            label: file_name_string(&path),
            scope_label: "Global".to_string(),
            path: Some(path),
            bytes,
            lines,
            est_tokens: est,
            active: true,
            inactive_reason: None,
        });
    }

    // 2. Ancestor -> Project memory files (with nested linked worktree shadowing)
    let shadowed_context = find_shadowed_context_file(root);
    let mut ancestor_items = Vec::new();
    let mut current = Some(root);
    while let Some(dir) = current {
        if let Some((path, content)) = load_context_from_dir(dir) {
            let is_project_dir = paths_equal(&canonicalize(dir), &canonicalize(root));
            let scope_label = if is_project_dir {
                "Project".to_string()
            } else {
                "Ancestor".to_string()
            };
            let shadowed = shadowed_context.as_ref().is_some_and(|shadowed| {
                path.file_name()
                    .is_some_and(|name| paths_equal(&canonicalize(dir).join(name), shadowed))
            });
            ancestor_items.push((path, content, scope_label, shadowed));
        }
        current = dir.parent();
    }
    ancestor_items.reverse();

    let mut seen_shadowed = HashSet::new();
    for (path, content, scope_label, shadowed) in ancestor_items {
        let canon = canonicalize(&path);
        let bytes = content.len() as u64;
        let lines = count_lines(&content);
        let est = estimate_tokens_bytes_div_4(bytes);
        if shadowed {
            // Track shadowed main-repo instructions separately so a linked
            // worktree that symlinks `AGENTS.md -> main/AGENTS.md` still loads
            // its active copy cleanly (matching `pi-rs` `resources.rs:165`).
            if seen_shadowed.insert(path.clone()) {
                contributors.push(ContextContributor {
                    kind: ContextContributorKind::MemoryFile,
                    label: file_name_string(&path),
                    scope_label,
                    path: Some(path),
                    bytes,
                    lines,
                    est_tokens: est,
                    active: false,
                    inactive_reason: Some("Shadowed by nested linked worktree".to_string()),
                });
            }
        } else if seen_paths.insert(canon) {
            memory_tokens = memory_tokens.saturating_add(est);
            contributors.push(ContextContributor {
                kind: ContextContributorKind::MemoryFile,
                label: file_name_string(&path),
                scope_label,
                path: Some(path),
                bytes,
                lines,
                est_tokens: est,
                active: true,
                inactive_reason: None,
            });
        }
    }

    // 3. System prompts (SYSTEM.md and APPEND_SYSTEM.md) with trust gating
    let is_trusted = matches!(project_trust, TrustState::Trusted | TrustState::NotRequired);
    for prompt_name in ["SYSTEM.md", "APPEND_SYSTEM.md"] {
        let proj_path = root.join(".pi").join(prompt_name);
        let global_path = agent_dir.join(prompt_name);
        let proj_text = proj_path.is_file().then(|| read_text_bom_stripped(&proj_path)).flatten();
        let global_text = global_path
            .is_file()
            .then(|| read_text_bom_stripped(&global_path))
            .flatten();

        match (proj_text, global_text) {
            (Some(p_content), g_opt) => {
                let p_bytes = p_content.len() as u64;
                let p_lines = count_lines(&p_content);
                let p_est = estimate_tokens_bytes_div_4(p_bytes);
                if is_trusted {
                    system_tokens = system_tokens.saturating_add(p_est);
                    contributors.push(ContextContributor {
                        kind: ContextContributorKind::SystemPrompt,
                        label: format!(".pi/{prompt_name}"),
                        scope_label: "Project (.pi)".to_string(),
                        path: Some(proj_path.clone()),
                        bytes: p_bytes,
                        lines: p_lines,
                        est_tokens: p_est,
                        active: true,
                        inactive_reason: None,
                    });
                    if let Some(g_content) = g_opt
                        && !paths_equal(&canonicalize(&proj_path), &canonicalize(&global_path))
                    {
                        let g_bytes = g_content.len() as u64;
                        contributors.push(ContextContributor {
                            kind: ContextContributorKind::SystemPrompt,
                            label: prompt_name.to_string(),
                            scope_label: "Global".to_string(),
                            path: Some(global_path),
                            bytes: g_bytes,
                            lines: count_lines(&g_content),
                            est_tokens: estimate_tokens_bytes_div_4(g_bytes),
                            active: false,
                            inactive_reason: Some(format!(
                                "Overridden by project .pi/{prompt_name}"
                            )),
                        });
                    }
                } else {
                    contributors.push(ContextContributor {
                        kind: ContextContributorKind::SystemPrompt,
                        label: format!(".pi/{prompt_name}"),
                        scope_label: "Project (.pi)".to_string(),
                        path: Some(proj_path),
                        bytes: p_bytes,
                        lines: p_lines,
                        est_tokens: p_est,
                        active: false,
                        inactive_reason: Some(format!(
                            "Project not trusted — .pi/{prompt_name} skipped"
                        )),
                    });
                    if let Some(g_content) = g_opt {
                        let g_bytes = g_content.len() as u64;
                        let g_est = estimate_tokens_bytes_div_4(g_bytes);
                        system_tokens = system_tokens.saturating_add(g_est);
                        contributors.push(ContextContributor {
                            kind: ContextContributorKind::SystemPrompt,
                            label: prompt_name.to_string(),
                            scope_label: "Global".to_string(),
                            path: Some(global_path),
                            bytes: g_bytes,
                            lines: count_lines(&g_content),
                            est_tokens: g_est,
                            active: true,
                            inactive_reason: None,
                        });
                    }
                }
            }
            (None, Some(g_content)) => {
                let g_bytes = g_content.len() as u64;
                let g_est = estimate_tokens_bytes_div_4(g_bytes);
                system_tokens = system_tokens.saturating_add(g_est);
                contributors.push(ContextContributor {
                    kind: ContextContributorKind::SystemPrompt,
                    label: prompt_name.to_string(),
                    scope_label: "Global".to_string(),
                    path: Some(global_path),
                    bytes: g_bytes,
                    lines: count_lines(&g_content),
                    est_tokens: g_est,
                    active: true,
                    inactive_reason: None,
                });
            }
            (None, None) => {}
        }
    }

    // 4. Skills XML catalog cost (only model-visible, non-shadowed, trusted skills)
    let visible: Vec<&skills::SkillEntry> = skill_entries
        .iter()
        .filter(|s| !s.manual_only && !s.shadowed && !s.untrusted)
        .collect();
    let model_visible_skills = visible.len();
    let skills_catalog_tokens = if model_visible_skills > 0 {
        let mut total_bytes = "<available_skills>\n</available_skills>\n".len() as u64;
        let mut total_lines = 2_usize;
        for skill in &visible {
            total_bytes = total_bytes.saturating_add(skill_catalog_bytes(skill));
            total_lines += 5;
        }
        let est = estimate_tokens_bytes_div_4(total_bytes);
        contributors.push(ContextContributor {
            kind: ContextContributorKind::SkillsCatalog,
            label: format!("Skills XML Catalog ({model_visible_skills})"),
            scope_label: "Catalog".to_string(),
            path: None,
            bytes: total_bytes,
            lines: total_lines,
            est_tokens: est,
            active: true,
            inactive_reason: None,
        });
        est
    } else {
        0
    };

    ContextAnalysis {
        memory_tokens,
        system_tokens,
        skills_catalog_tokens,
        model_visible_skills,
        contributors,
    }
}

fn discover_repo_summaries(
    agent_dir: &Path,
    project_root: &Path,
    git_exec: &str,
) -> Vec<RepoInsightSummary> {
    let mut targets: Vec<(PathBuf, String, Option<String>)> = Vec::new();
    let root_dot_git = project_root.join(".git");
    if root_dot_git.exists() {
        let label = project_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| project_root.display().to_string());
        targets.push((
            project_root.to_path_buf(),
            label,
            read_head_branch(&root_dot_git),
        ));
    }
    for child in git_env::discover_child_repos(project_root, 2) {
        targets.push((child.path, child.relative_label, child.branch));
    }

    let git_bin = if git_exec.trim().is_empty() {
        "git"
    } else {
        git_exec.trim()
    };

    targets
        .into_iter()
        .map(|(root, label, branch)| {
            let dirty_files = count_dirty_files(git_bin, &root);
            let repo_trust = trust::evaluate(&root, Some(agent_dir), None);
            let repo_skills = skills::load_skills(agent_dir, Some(&root))
                .map(|s| s.skills)
                .unwrap_or_default();
            let project_skills = repo_skills
                .iter()
                .filter(|s| s.scope == skills::SkillScope::Project)
                .count();
            let ctx = analyze_context(agent_dir, &root, repo_trust, &repo_skills);
            let instruction_files = ctx
                .contributors
                .iter()
                .filter(|c| c.kind == ContextContributorKind::MemoryFile && c.active)
                .count();
            let init_tokens = ctx
                .memory_tokens
                .saturating_add(ctx.system_tokens)
                .saturating_add(ctx.skills_catalog_tokens);
            RepoInsightSummary {
                root,
                label,
                branch,
                dirty_files,
                init_tokens,
                instruction_files,
                project_skills,
            }
        })
        .collect()
}

fn count_dirty_files(git_bin: &str, repo: &Path) -> usize {
    let mut cmd = Command::new(git_bin);
    cmd.arg("-C").arg(repo).args(["status", "--porcelain"]);
    crate::platform::hide_console(&mut cmd);
    let Ok(output) = cmd.output() else {
        return 0;
    };
    if !output.status.success() {
        return 0;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
}

fn inspect_session_files(
    mut files: Vec<(PathBuf, SystemTime)>,
    workspace: &Path,
    max_sessions: usize,
) -> (Vec<SessionInsightRow>, u64, usize, usize, usize) {
    // Sort newest-first before filtering sidecars and capping so `read_dir`
    // order and sidecar files never displace recent primary sessions.
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let week = Duration::from_secs(7 * 86_400);
    let mut rows = Vec::new();
    let mut total_bytes = 0_u64;
    let mut total_messages = 0_usize;
    let mut recent_7d = 0_usize;
    let mut worktree_count = 0_usize;

    for (path, modified) in files {
        if rows.len() >= max_sessions {
            break;
        }
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let Some((message_count, is_worktree)) = scan_session_jsonl(&path, workspace) else {
            continue;
        };
        let title =
            pi_gpui_host::sessions::read_title(&path, workspace, &crate::attachments::display_text)
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| {
                    path.file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string())
                });

        total_bytes = total_bytes.saturating_add(size_bytes);
        total_messages = total_messages.saturating_add(message_count);
        if modified.elapsed().unwrap_or(Duration::MAX) <= week {
            recent_7d += 1;
        }
        if is_worktree {
            worktree_count += 1;
        }
        rows.push(SessionInsightRow {
            path,
            title,
            modified,
            size_bytes,
            message_count,
            is_worktree,
        });
    }

    (rows, total_bytes, total_messages, recent_7d, worktree_count)
}

fn inspect_sessions(
    workspace: &Path,
    launches: &[Launch],
) -> (Vec<SessionInsightRow>, u64, usize, usize, usize) {
    let dirs = pi_gpui_host::sessions::directories(workspace, launches);
    let files = pi_gpui_host::sessions::files_in(&dirs);
    inspect_session_files(files, workspace, MAX_INSPECTED_SESSIONS)
}

/// Returns `None` if the session file is a sidecar or unreadable, else
/// `Some((message_count, is_worktree))`.
fn scan_session_jsonl(path: &Path, workspace: &Path) -> Option<(usize, bool)> {
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut first_line = true;
    let mut message_count = 0_usize;
    let mut is_worktree = false;

    for line_res in reader.lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if first_line {
            first_line = false;
            let header: Value = serde_json::from_str(trimmed).ok()?;
            if pi_gpui_host::sessions::is_sidecar_header(&header) {
                return None;
            }
            if let Some(cwd) = header.get("cwd").and_then(Value::as_str) {
                if cwd.contains(".worktrees") || cwd.contains("/worktrees/") {
                    is_worktree = true;
                } else if !pi_gpui_host::sessions::same_directory(cwd, workspace) {
                    is_worktree = Path::new(cwd).join(".git").is_file();
                }
            }
            continue;
        }
        if trimmed.contains("\"message\"")
            && let Ok(val) = serde_json::from_str::<Value>(trimmed)
            && val.get("type").and_then(Value::as_str) == Some("message")
        {
            message_count += 1;
        }
    }

    Some((message_count, is_worktree))
}

fn load_context_from_dir(dir: &Path) -> Option<(PathBuf, String)> {
    CONTEXT_CANDIDATES.iter().copied().find_map(|name| {
        let path = dir.join(name);
        if !path.is_file() {
            return None;
        }
        read_text_bom_stripped(&path).map(|content| (path, content))
    })
}

fn read_text_bom_stripped(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

fn file_name_string(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn canonicalize(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn paths_equal(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

/// Exact port of `pi-rs/domains/coding/src/prompt/resources.rs::find_shadowed_context_file`.
fn find_shadowed_context_file(cwd: &Path) -> Option<PathBuf> {
    let (worktree_root, common_git_dir) = find_git_paths(cwd)?;
    let worktree_root = canonicalize(&worktree_root);
    let common_git_dir = canonicalize(&common_git_dir);
    let main_repo_root = common_git_dir.parent()?;
    let nested = worktree_root
        .ancestors()
        .skip(1)
        .any(|ancestor| paths_equal(ancestor, main_repo_root));
    if !nested || !paths_equal(&canonicalize(&main_repo_root.join(".git")), &common_git_dir) {
        return None;
    }
    let (context_path, _) = load_context_from_dir(&worktree_root)?;
    Some(main_repo_root.join(context_path.file_name()?))
}

fn find_git_paths(cwd: &Path) -> Option<(PathBuf, PathBuf)> {
    for directory in cwd.ancestors() {
        let dot_git = directory.join(".git");
        if dot_git.is_dir() {
            return dot_git
                .join("HEAD")
                .exists()
                .then(|| (directory.to_path_buf(), dot_git));
        }
        if dot_git.is_file() {
            let contents = fs::read_to_string(&dot_git).ok()?;
            let Some(git_dir) = contents.trim().strip_prefix("gitdir: ") else {
                continue;
            };
            let git_dir = directory.join(git_dir.trim());
            if !git_dir.join("HEAD").exists() {
                return None;
            }
            let common = git_dir.join("commondir");
            let common_git_dir = if common.exists() {
                git_dir.join(fs::read_to_string(common).ok()?.trim())
            } else {
                git_dir
            };
            return Some((directory.to_path_buf(), common_git_dir));
        }
    }
    None
}

fn read_head_branch(dot_git: &Path) -> Option<String> {
    let git_dir = if dot_git.is_dir() {
        dot_git.to_path_buf()
    } else {
        let pointer = fs::read_to_string(dot_git).ok()?;
        let rest = pointer.trim().strip_prefix("gitdir:")?.trim();
        let candidate = PathBuf::from(rest);
        if candidate.is_absolute() {
            candidate
        } else {
            dot_git.parent()?.join(candidate)
        }
    };
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_name) = trimmed.strip_prefix("ref: refs/heads/") {
        Some(ref_name.to_string())
    } else if let Some(ref_name) = trimmed.strip_prefix("ref: ") {
        Some(ref_name.to_string())
    } else if trimmed.len() >= 7 {
        Some(trimmed[..7].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-insights-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn estimates_startup_context_respects_agents_precedence_and_flags_untrusted_dot_pi() {
        let root = temp_dir("context");
        let agent_dir = root.join("agent");
        let parent = root.join("workspace");
        let project = parent.join("app");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi/skills/demo")).unwrap();

        // Global AGENTS.md (400 bytes -> 100 tokens)
        fs::write(agent_dir.join("AGENTS.md"), "g".repeat(400)).unwrap();
        // Ancestor CLAUDE.md (800 bytes -> 200 tokens)
        fs::write(parent.join("CLAUDE.md"), "a".repeat(800)).unwrap();
        // Project has BOTH AGENTS.override.md (1200 bytes -> 300 tokens) AND AGENTS.md (should be ignored)
        fs::write(project.join("AGENTS.override.md"), "o".repeat(1200)).unwrap();
        fs::write(project.join("AGENTS.md"), "x".repeat(4000)).unwrap();
        // Project .pi/SYSTEM.md (1600 bytes -> 400 tokens)
        fs::write(project.join(".pi/SYSTEM.md"), "s".repeat(1600)).unwrap();
        // Project skill
        fs::write(
            project.join(".pi/skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: Demo startup skill\n---\nBody\n",
        )
        .unwrap();

        let launch = Launch {
            agent_dir: Some(agent_dir.clone()),
            ..Launch::default()
        };

        // Untrusted: .pi/SYSTEM.md must be inactive with reason and excluded from total
        let untrusted = analyze(&agent_dir, &project, None, "git", std::slice::from_ref(&launch));
        assert_eq!(untrusted.project_trust, TrustState::Asked);
        assert_eq!(untrusted.memory_tokens, 100 + 200 + 300);
        assert_eq!(untrusted.system_tokens, 0);
        assert!(untrusted.contributors.iter().any(|c| {
            c.kind == ContextContributorKind::SystemPrompt
                && !c.active
                && c.inactive_reason.is_some()
        }));
        assert!(untrusted.contributors.iter().any(|c| {
            c.kind == ContextContributorKind::MemoryFile
                && c.label == "AGENTS.override.md"
                && c.active
        }));
        assert!(!untrusted.contributors.iter().any(|c| {
            c.path
                .as_deref()
                .is_some_and(|p| p == project.join("AGENTS.md"))
        }));
        assert!(!untrusted.init_context_warn);

        // Trust project -> .pi/SYSTEM.md + demo skill catalog become active
        crate::trust::set_decision(&project, &agent_dir, Some(true)).unwrap();
        let trusted = analyze(&agent_dir, &project, None, "git", std::slice::from_ref(&launch));
        assert_eq!(trusted.project_trust, TrustState::Trusted);
        assert_eq!(trusted.system_tokens, 400);
        assert!(trusted.skills_catalog_tokens > 0);
        assert!(trusted.model_visible_skills >= 1);
        assert_eq!(
            trusted.init_tokens_total,
            trusted.memory_tokens + trusted.system_tokens + trusted.skills_catalog_tokens
        );

        // Exceed 12_000 tokens -> init_context_warn becomes true
        fs::write(project.join("AGENTS.override.md"), "o".repeat(52_000)).unwrap();
        let large = analyze(&agent_dir, &project, None, "git", &[launch]);
        assert!(large.init_tokens_total > INIT_CONTEXT_WARN_TOKENS);
        assert!(large.init_context_warn);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_subrepos_and_skips_shadowed_main_context_in_nested_worktree() {
        let root = temp_dir("multirepo");
        let agent_dir = root.join("agent");
        let multi = root.join("monospace");
        let repo_a = multi.join("repo-a");
        let repo_b = multi.join("repo-b");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(repo_a.join(".git")).unwrap();
        fs::write(repo_a.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(repo_a.join("AGENTS.md"), "a".repeat(800)).unwrap();

        fs::create_dir_all(repo_b.join(".git")).unwrap();
        fs::write(repo_b.join(".git/HEAD"), "ref: refs/heads/develop\n").unwrap();

        // Nested linked worktree inside repo_a: repo_a/.worktrees/wt1
        let wt_gitdir = repo_a.join(".git/worktrees/wt1");
        fs::create_dir_all(&wt_gitdir).unwrap();
        fs::write(wt_gitdir.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        fs::write(wt_gitdir.join("commondir"), "../..\n").unwrap();
        let wt = repo_a.join(".worktrees/wt1");
        fs::create_dir_all(&wt).unwrap();
        fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", wt_gitdir.display()),
        )
        .unwrap();
        fs::write(wt.join("AGENTS.md"), "w".repeat(400)).unwrap();

        // Seed one session file for multi-repo folder
        let launch = Launch {
            agent_dir: Some(agent_dir.clone()),
            ..Launch::default()
        };
        let encoded = pi_gpui_host::sessions::encode_workspace(&multi);
        let session_dir = agent_dir.join("sessions").join(encoded);
        fs::create_dir_all(&session_dir).unwrap();
        let session_file = session_dir.join("2026-12-26_session.jsonl");
        let cwd_json = serde_json::to_string(&multi.display().to_string()).unwrap();
        let session_body = format!(
            "{{\"type\":\"session\",\"version\":3,\"id\":\"s1\",\"timestamp\":\"2026-12-26T00:00:00Z\",\"cwd\":{cwd_json}}}\n\
             {{\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-12-26T00:00:01Z\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"Inspect startup context\"}}]}}}}\n\
             {{\"type\":\"message\",\"id\":\"m2\",\"timestamp\":\"2026-12-26T00:00:02Z\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"Done\"}}]}}}}\n"
        );
        fs::write(&session_file, &session_body).unwrap();

        // 1. Multi-repo overview discovers repo-a and repo-b + session stats
        let multi_snap = analyze(&agent_dir, &multi, None, "git", std::slice::from_ref(&launch));
        assert_eq!(multi_snap.repos.len(), 2);
        assert_eq!(multi_snap.repos[0].label, "repo-a");
        assert_eq!(multi_snap.repos[0].branch.as_deref(), Some("main"));
        assert_eq!(multi_snap.repos[1].label, "repo-b");
        assert_eq!(multi_snap.repos[1].branch.as_deref(), Some("develop"));
        assert_eq!(multi_snap.sessions.len(), 1);
        assert_eq!(multi_snap.sessions[0].message_count, 2);
        assert_eq!(multi_snap.sessions[0].size_bytes, session_body.len() as u64);
        assert_eq!(multi_snap.recent_7d_sessions, 1);

        // 2. Nested linked worktree shadows main repo_a/AGENTS.md (only 100 tokens from wt, not 200+100)
        let wt_snap = analyze(&agent_dir, &wt, None, "git", &[launch]);
        assert_eq!(wt_snap.memory_tokens, 100);
        let active_memory: Vec<_> = wt_snap
            .contributors
            .iter()
            .filter(|c| c.kind == ContextContributorKind::MemoryFile && c.active)
            .collect();
        assert_eq!(active_memory.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_nested_worktree_agents_md_is_loaded_once_not_dropped() {
        let root = temp_dir("symlink-wt");
        let agent_dir = root.join("agent");
        let main_repo = root.join("repo");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(main_repo.join(".git/worktrees/wt1")).unwrap();
        fs::write(main_repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(main_repo.join("AGENTS.md"), "m".repeat(400)).unwrap();

        let wt_gitdir = main_repo.join(".git/worktrees/wt1");
        fs::write(wt_gitdir.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        fs::write(wt_gitdir.join("commondir"), "../..\n").unwrap();
        let wt = main_repo.join(".worktrees/wt1");
        fs::create_dir_all(&wt).unwrap();
        fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", wt_gitdir.display()),
        )
        .unwrap();
        std::os::unix::fs::symlink(main_repo.join("AGENTS.md"), wt.join("AGENTS.md")).unwrap();

        let launch = Launch {
            agent_dir: Some(agent_dir.clone()),
            ..Launch::default()
        };
        let snap = analyze(&agent_dir, &wt, None, "git", std::slice::from_ref(&launch));
        let active_memory: Vec<_> = snap
            .contributors
            .iter()
            .filter(|c| c.kind == ContextContributorKind::MemoryFile && c.active)
            .collect();
        assert_eq!(
            active_memory.len(),
            1,
            "symlinked worktree AGENTS.md must stay active once"
        );
        assert_eq!(snap.memory_tokens, 100);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn inspect_sessions_sorts_by_modified_descending_and_skips_sidecars_before_cap() {
        let root = temp_dir("sess-sort");
        let ws = root.join("proj");
        fs::create_dir_all(&ws).unwrap();
        let cwd_json = serde_json::to_string(&ws.display().to_string()).unwrap();

        let write_sess = |name: &str, text: &str, sidecar: bool| {
            let p = root.join(name);
            let header = if sidecar {
                format!("{{\"type\":\"session\",\"version\":3,\"id\":\"{name}\",\"timestamp\":\"2026-12-26T00:00:00Z\",\"cwd\":{cwd_json},\"sessionKind\":\"sidecar\"}}\n")
            } else {
                format!("{{\"type\":\"session\",\"version\":3,\"id\":\"{name}\",\"timestamp\":\"2026-12-26T00:00:00Z\",\"cwd\":{cwd_json}}}\n")
            };
            let body = format!(
                "{header}{{\"type\":\"message\",\"id\":\"m1\",\"timestamp\":\"2026-12-26T00:00:01Z\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}]}}}}\n"
            );
            fs::write(&p, body).unwrap();
            p
        };

        let sidecar_new = write_sess("sc.jsonl", "sidecar", true);
        let oldest = write_sess("old.jsonl", "oldest", false);
        let newest = write_sess("new.jsonl", "newest", false);
        let middle = write_sess("mid.jsonl", "middle", false);

        // Pass unsorted input with sidecar & oldest first, cap = 2
        let files = vec![
            (sidecar_new, UNIX_EPOCH + Duration::from_secs(500)),
            (oldest, UNIX_EPOCH + Duration::from_secs(100)),
            (middle, UNIX_EPOCH + Duration::from_secs(200)),
            (newest, UNIX_EPOCH + Duration::from_secs(400)),
        ];
        let (rows, _, _, _, _) = inspect_session_files(files, &ws, 2);
        let titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, vec!["newest", "middle"]);

        let _ = fs::remove_dir_all(&root);
    }
}
