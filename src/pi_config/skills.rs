//! Multi-source `SKILL.md` scanner, YAML frontmatter parser, `enableSkillCommands`
//! setting, and skill creation / import / symlink-safe trash helpers.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::pi_config::lock::{patch_json_file, read_json_object};
use crate::pi_config::settings_file;
use crate::trust::{self, TrustState};

const MAX_SCAN_DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkillScope {
    Global,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillDirectoryEntry {
    pub label: String,
    pub scope: SkillScope,
    pub path: PathBuf,
    pub exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub disable_model_invocation: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillEntry {
    pub name: String,
    pub slash_command: String,
    pub description: String,
    pub scope: SkillScope,
    pub source_label: String,
    pub path: PathBuf,
    pub delete_path: PathBuf,
    pub manual_only: bool,
    pub untrusted: bool,
    pub shadowed: bool,
    pub deletable: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSkillDraft {
    pub name: String,
    pub scope: SkillScope,
    pub description: String,
    pub manual_only: bool,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillsSnapshot {
    pub enable_skill_commands: bool,
    pub project_trust: TrustState,
    pub skills: Vec<SkillEntry>,
    pub directories: Vec<SkillDirectoryEntry>,
}

pub fn slugify_skill_name(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let mut out = trimmed.to_string();
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') {
            out.pop();
        }
    }
    out
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        let inner = &trimmed[1..trimmed.len() - 1];
        if trimmed.starts_with('"') {
            inner
                .replace("\\\"", "\"")
                .replace("\\n", "\n")
                .replace("\\\\", "\\")
        } else {
            inner.replace("''", "'")
        }
    } else {
        trimmed.to_string()
    }
}

pub fn parse_skill_frontmatter(markdown: &str) -> ParsedFrontmatter {
    let mut result = ParsedFrontmatter::default();
    let clean = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
    let normalized = clean.replace("\r\n", "\n");
    let Some(rest) = normalized.strip_prefix("---\n") else {
        result
            .diagnostics
            .push("Missing YAML frontmatter block".to_string());
        return result;
    };

    let mut fm_lines = Vec::new();
    let mut closed = false;
    for line in rest.lines() {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        fm_lines.push(line);
    }
    if !closed {
        result
            .diagnostics
            .push("Unterminated YAML frontmatter block".to_string());
        return result;
    }

    let mut idx = 0;
    while idx < fm_lines.len() {
        let line = fm_lines[idx];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            idx += 1;
            continue;
        }
        if let Some((key_raw, val_raw)) = line.split_once(':') {
            let key = key_raw.trim();
            let mut value = val_raw.trim().to_string();
            if matches!(value.as_str(), "|" | ">" | "|-" | ">-") {
                let mut block = Vec::new();
                idx += 1;
                while idx < fm_lines.len() {
                    let next = fm_lines[idx];
                    if next.starts_with(' ') || next.starts_with('\t') {
                        block.push(next.trim());
                        idx += 1;
                    } else if next.trim().is_empty() {
                        block.push("");
                        idx += 1;
                    } else {
                        break;
                    }
                }
                value = block.join(" ").trim().to_string();
            } else {
                idx += 1;
                value = unquote_yaml_scalar(&value);
            }

            match key {
                "name" if !value.is_empty() => result.name = Some(value),
                "description" if !value.is_empty() => result.description = Some(value),
                "disable-model-invocation" => {
                    result.disable_model_invocation = matches!(
                        value.to_ascii_lowercase().as_str(),
                        "true" | "yes" | "1"
                    );
                }
                _ => {}
            }
        } else {
            idx += 1;
        }
    }

    if result.description.is_none() {
        result
            .diagnostics
            .push("Missing description in YAML frontmatter".to_string());
    }
    if let Some(name) = &result.name
        && !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        result.diagnostics.push(format!(
            "Skill name \"{name}\" should use lowercase letters, digits, '-' or '_'"
        ));
    }

    result
}

struct RootSpec {
    label: &'static str,
    scope: SkillScope,
    path: PathBuf,
    allow_root_md: bool,
}

fn managed_roots(agent_dir: &Path, project: Option<&Path>) -> Vec<RootSpec> {
    let mut roots = Vec::new();
    let global_pi = agent_dir.join("skills");
    roots.push(RootSpec {
        label: "Global (.pi/skills)",
        scope: SkillScope::Global,
        path: global_pi.clone(),
        allow_root_md: true,
    });
    if let Some(home) = crate::sessions::home_directory() {
        let user_agents = home.join(".agents").join("skills");
        if user_agents != global_pi {
            roots.push(RootSpec {
                label: "Global (~/.agents/skills)",
                scope: SkillScope::Global,
                path: user_agents,
                allow_root_md: false,
            });
        }
    }
    if let Some(project_dir) = project {
        roots.push(RootSpec {
            label: "Project (.pi/skills)",
            scope: SkillScope::Project,
            path: project_dir.join(".pi").join("skills"),
            allow_root_md: true,
        });
        roots.push(RootSpec {
            label: "Project (.agents/skills)",
            scope: SkillScope::Project,
            path: project_dir.join(".agents").join("skills"),
            allow_root_md: false,
        });
    }
    roots
}

fn path_has_symlink_component(root: &Path, target: &Path) -> bool {
    let Ok(relative) = target.strip_prefix(root) else {
        return true;
    };
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
    false
}

fn is_safely_deletable(root: &Path, delete_path: &Path) -> bool {
    if delete_path == root || !delete_path.starts_with(root) {
        return false;
    }
    if path_has_symlink_component(root, delete_path) {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(delete_path) else {
        return false;
    };
    !meta.file_type().is_symlink() && !meta.permissions().readonly()
}

fn read_skill_entry(
    file_path: &Path,
    delete_path: &Path,
    root: &RootSpec,
    untrusted: bool,
) -> Option<SkillEntry> {
    let content = fs::read_to_string(file_path).ok()?;
    let fm = parse_skill_frontmatter(&content);
    let fallback_name = if file_path
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("SKILL.md"))
    {
        file_path
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "skill".to_string())
    } else {
        file_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "skill".to_string())
    };
    let name = fm.name.unwrap_or(fallback_name);
    let slash_command = format!("/skill:{name}");
    let description = fm.description.unwrap_or_default();
    let deletable = is_safely_deletable(&root.path, delete_path);

    Some(SkillEntry {
        name,
        slash_command,
        description,
        scope: root.scope,
        source_label: root.label.to_string(),
        path: file_path.to_path_buf(),
        delete_path: delete_path.to_path_buf(),
        manual_only: fm.disable_model_invocation,
        untrusted,
        shadowed: false,
        deletable,
        diagnostics: fm.diagnostics,
    })
}

fn scan_root(
    dir: &Path,
    depth: usize,
    root: &RootSpec,
    untrusted: bool,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<SkillEntry>,
) {
    if depth > MAX_SCAN_DEPTH || !dir.is_dir() {
        return;
    }
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited.insert(canonical) {
        return;
    }

    if depth >= 1 {
        let skill_md = dir.join("SKILL.md");
        if skill_md.is_file() {
            if let Some(entry) = read_skill_entry(&skill_md, dir, root, untrusted) {
                out.push(entry);
            }
            return;
        }
    }

    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read_dir.flatten().map(|e| e.path()).collect();
    entries.sort();

    for path in entries {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if matches!(file_name, ".git" | "node_modules") || file_name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            scan_root(&path, depth + 1, root, untrusted, visited, out);
        } else if depth == 0 && path.is_file() {
            let is_skill_md = file_name.eq_ignore_ascii_case("SKILL.md");
            let is_md = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
            if (root.allow_root_md && is_md) || (!root.allow_root_md && is_skill_md) {
                if let Some(entry) = read_skill_entry(&path, &path, root, untrusted) {
                    out.push(entry);
                }
            }
        }
    }
}

pub fn load_skills(agent_dir: &Path, project: Option<&Path>) -> Result<SkillsSnapshot, String> {
    let settings = read_json_object(&settings_file(agent_dir))?;
    let enable_skill_commands = settings
        .get("enableSkillCommands")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let project_trust = project
        .map(|dir| trust::evaluate(dir, Some(agent_dir), None))
        .unwrap_or(TrustState::NotRequired);
    let project_untrusted = matches!(project_trust, TrustState::Asked | TrustState::Untrusted);

    let roots = managed_roots(agent_dir, project);
    let directories = roots
        .iter()
        .map(|root| SkillDirectoryEntry {
            label: root.label.to_string(),
            scope: root.scope,
            path: root.path.clone(),
            exists: root.path.is_dir(),
        })
        .collect();

    let mut skills = Vec::new();
    // Scan in precedence order: trusted project skills first, then global skills, then untrusted project skills.
    let mut ordered_roots: Vec<&RootSpec> = Vec::with_capacity(roots.len());
    if !project_untrusted {
        ordered_roots.extend(roots.iter().filter(|r| r.scope == SkillScope::Project));
    }
    ordered_roots.extend(roots.iter().filter(|r| r.scope == SkillScope::Global));
    if project_untrusted {
        ordered_roots.extend(roots.iter().filter(|r| r.scope == SkillScope::Project));
    }

    let mut visited = HashSet::new();
    for root in ordered_roots {
        let untrusted = root.scope == SkillScope::Project && project_untrusted;
        scan_root(&root.path, 0, root, untrusted, &mut visited, &mut skills);
    }

    let mut seen_names = HashSet::new();
    for skill in &mut skills {
        if !seen_names.insert(skill.name.clone()) {
            skill.shadowed = true;
        }
    }

    Ok(SkillsSnapshot {
        enable_skill_commands,
        project_trust,
        skills,
        directories,
    })
}

pub fn set_enable_skill_commands(agent_dir: &Path, enabled: bool) -> Result<bool, String> {
    patch_json_file(&settings_file(agent_dir), |map| {
        if enabled {
            map.remove("enableSkillCommands");
        } else {
            map.insert("enableSkillCommands".into(), Value::Bool(false));
        }
        Ok(())
    })?;
    Ok(enabled)
}

fn ensure_project_writable(agent_dir: &Path, project: &Path) -> Result<(), String> {
    let trust_state = trust::evaluate(project, Some(agent_dir), None);
    let saved = trust::saved_decision(project, Some(agent_dir));
    if matches!(trust_state, TrustState::Asked | TrustState::Untrusted)
        || matches!(saved, Some((_, false)))
    {
        return Err(format!(
            "project {} must be trusted before modifying project skills",
            project.display()
        ));
    }
    Ok(())
}

fn target_skill_root(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: SkillScope,
) -> Result<PathBuf, String> {
    match scope {
        SkillScope::Global => Ok(agent_dir.join("skills")),
        SkillScope::Project => {
            let dir =
                project.ok_or_else(|| "no active project selected for project skill".to_string())?;
            ensure_project_writable(agent_dir, dir)?;
            Ok(dir.join(".pi").join("skills"))
        }
    }
}

fn yaml_scalar(value: &str) -> String {
    let trimmed = value.trim().replace('\n', " ");
    if trimmed.contains(':')
        || trimmed.contains('#')
        || trimmed.contains('"')
        || trimmed.contains('\'')
        || trimmed.starts_with(['-', '[', '{', '*', '&', '!', '|', '>', '%', '@', '`'])
    {
        let escaped = trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        trimmed
    }
}

pub fn create_skill(
    agent_dir: &Path,
    project: Option<&Path>,
    draft: &NewSkillDraft,
) -> Result<PathBuf, String> {
    let slug = slugify_skill_name(&draft.name);
    if slug.is_empty() {
        return Err("skill name must contain at least one letter or digit".to_string());
    }
    let root = target_skill_root(agent_dir, project, draft.scope)?;
    let skill_dir = root.join(&slug);
    let skill_file = skill_dir.join("SKILL.md");
    if skill_file.exists() {
        return Err(format!("skill \"{slug}\" already exists at {}", skill_file.display()));
    }

    fs::create_dir_all(&skill_dir)
        .map_err(|error| format!("create skill directory {}: {error}", skill_dir.display()))?;

    let mut content = format!("---\nname: {slug}\n");
    let desc = draft.description.trim();
    if !desc.is_empty() {
        content.push_str(&format!("description: {}\n", yaml_scalar(desc)));
    }
    if draft.manual_only {
        content.push_str("disable-model-invocation: true\n");
    }
    content.push_str("---\n\n");
    if draft.body.trim().is_empty() {
        content.push_str(&format!("# {slug}\n\nDescribe when and how to apply this skill.\n"));
    } else {
        content.push_str(&draft.body);
        if !content.ends_with('\n') {
            content.push('\n');
        }
    }

    fs::write(&skill_file, content)
        .map_err(|error| format!("write {}: {error}", skill_file.display()))?;
    Ok(skill_file)
}

fn copy_dir_without_symlinks(src: &Path, dst: &Path, depth: usize) -> Result<(), String> {
    if depth > 6 {
        return Err("imported skill directory exceeds maximum nesting depth".to_string());
    }
    fs::create_dir_all(dst)
        .map_err(|error| format!("create {}: {error}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|error| format!("read {}: {error}", src.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(name_str.as_ref(), ".git" | "node_modules") {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path()).map_err(|error| error.to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(&name);
        if meta.is_dir() {
            copy_dir_without_symlinks(&entry.path(), &target, depth + 1)?;
        } else if meta.is_file() {
            fs::copy(entry.path(), &target)
                .map_err(|error| format!("copy {}: {error}", target.display()))?;
        }
    }
    Ok(())
}

pub fn import_skill(
    agent_dir: &Path,
    project: Option<&Path>,
    scope: SkillScope,
    source_path: &Path,
) -> Result<PathBuf, String> {
    let root = target_skill_root(agent_dir, project, scope)?;
    if source_path.is_file() {
        let content = fs::read_to_string(source_path)
            .map_err(|error| format!("read {}: {error}", source_path.display()))?;
        let fm = parse_skill_frontmatter(&content);
        let raw_name = fm.name.unwrap_or_else(|| {
            source_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "imported-skill".to_string())
        });
        let slug = slugify_skill_name(&raw_name);
        if slug.is_empty() {
            return Err("could not derive a valid skill name from file".to_string());
        }
        let dest_dir = root.join(&slug);
        let dest_file = dest_dir.join("SKILL.md");
        if dest_file.exists() {
            return Err(format!("skill \"{slug}\" already exists"));
        }
        fs::create_dir_all(&dest_dir)
            .map_err(|error| format!("create {}: {error}", dest_dir.display()))?;
        fs::write(&dest_file, content)
            .map_err(|error| format!("write {}: {error}", dest_file.display()))?;
        Ok(dest_file)
    } else if source_path.is_dir() {
        let skill_md = source_path.join("SKILL.md");
        if !skill_md.is_file() {
            return Err(format!(
                "selected folder {} does not contain a SKILL.md file",
                source_path.display()
            ));
        }
        let content = fs::read_to_string(&skill_md)
            .map_err(|error| format!("read {}: {error}", skill_md.display()))?;
        let fm = parse_skill_frontmatter(&content);
        let raw_name = fm.name.unwrap_or_else(|| {
            source_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "imported-skill".to_string())
        });
        let slug = slugify_skill_name(&raw_name);
        if slug.is_empty() {
            return Err("could not derive a valid skill name from folder".to_string());
        }
        let dest_dir = root.join(&slug);
        if dest_dir.exists() {
            return Err(format!("skill \"{slug}\" already exists"));
        }
        copy_dir_without_symlinks(source_path, &dest_dir, 0)?;
        Ok(dest_dir.join("SKILL.md"))
    } else {
        Err(format!("skill source not found: {}", source_path.display()))
    }
}

pub fn trash_skill(
    agent_dir: &Path,
    project: Option<&Path>,
    skill: &SkillEntry,
) -> Result<(), String> {
    if skill.scope == SkillScope::Project {
        let dir = project
            .ok_or_else(|| "no active project selected for project skill deletion".to_string())?;
        ensure_project_writable(agent_dir, dir)?;
    }
    let roots = managed_roots(agent_dir, project);
    let Some(matching_root) = roots
        .iter()
        .find(|root| skill.delete_path.starts_with(&root.path) && skill.delete_path != root.path)
    else {
        return Err(format!(
            "refusing to trash path outside managed skill directories: {}",
            skill.delete_path.display()
        ));
    };
    if !is_safely_deletable(&matching_root.path, &skill.delete_path) {
        return Err(format!(
            "refusing to trash symlink or read-only skill path: {}",
            skill.delete_path.display()
        ));
    }
    crate::platform::move_to_trash(&skill.delete_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pi-code-skills-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_frontmatter_slugifies_names_and_flags_diagnostics() {
        assert_eq!(slugify_skill_name("My Deploy Helper!"), "my-deploy-helper");
        assert_eq!(slugify_skill_name("  ---Foo__Bar 2---  "), "foo-bar-2");

        let valid = "---\nname: release-helper\ndescription: Automates releases\ndisable-model-invocation: true\n---\n\n# Steps\n";
        let fm = parse_skill_frontmatter(valid);
        assert_eq!(fm.name.as_deref(), Some("release-helper"));
        assert_eq!(fm.description.as_deref(), Some("Automates releases"));
        assert!(fm.disable_model_invocation);
        assert!(fm.diagnostics.is_empty());

        let missing = "# No frontmatter here\nJust text.\n";
        let fm_missing = parse_skill_frontmatter(missing);
        assert!(!fm_missing.diagnostics.is_empty());

        let no_desc = "---\nname: bare-skill\n---\nBody\n";
        let fm_no_desc = parse_skill_frontmatter(no_desc);
        assert!(!fm_no_desc.diagnostics.is_empty());
    }

    #[test]
    fn discovers_pi_and_agents_roots_with_root_md_rule_shadowing_and_untrusted() {
        let root = temp_dir("discover");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        fs::create_dir_all(agent_dir.join("skills")).unwrap();
        fs::create_dir_all(project.join(".pi/skills")).unwrap();
        fs::create_dir_all(project.join(".agents/skills/deploy")).unwrap();

        // Direct .md at <agent_dir>/skills root IS loaded
        fs::write(
            agent_dir.join("skills/quick.md"),
            "---\nname: quick\ndescription: Global quick skill\n---\nHello\n",
        )
        .unwrap();
        // Global deploy skill (will be shadowed or conflict with project)
        fs::create_dir_all(agent_dir.join("skills/deploy")).unwrap();
        fs::write(
            agent_dir.join("skills/deploy/SKILL.md"),
            "---\nname: deploy\ndescription: Global deploy\n---\nGlobal\n",
        )
        .unwrap();

        // Direct non-SKILL.md at <project>/.agents/skills root MUST be skipped
        fs::write(
            project.join(".agents/skills/README.md"),
            "---\nname: readme\ndescription: Should be skipped\n---\nReadme\n",
        )
        .unwrap();
        // Subdirectory SKILL.md under <project>/.agents/skills IS loaded
        fs::write(
            project.join(".agents/skills/deploy/SKILL.md"),
            "---\nname: deploy\ndescription: Project deploy\n---\nProject\n",
        )
        .unwrap();

        // Untrusted project: project skill still visible in UI list, flagged untrusted
        let untrusted = load_skills(&agent_dir, Some(&project)).unwrap();
        assert_eq!(untrusted.project_trust, TrustState::Asked);
        assert!(untrusted.skills.iter().any(|s| s.name == "quick"));
        assert!(
            !untrusted.skills.iter().any(|s| s.name == "readme"),
            ".agents/skills root non-SKILL.md must be skipped"
        );
        let proj_deploy = untrusted
            .skills
            .iter()
            .find(|s| s.name == "deploy" && s.scope == SkillScope::Project)
            .expect("project deploy discovered");
        assert!(proj_deploy.untrusted);

        // Trusted project: shadowing marked
        trust::set_decision(&project, &agent_dir, Some(true)).unwrap();
        let trusted = load_skills(&agent_dir, Some(&project)).unwrap();
        assert_eq!(trusted.project_trust, TrustState::Trusted);
        let deploys: Vec<_> = trusted
            .skills
            .iter()
            .filter(|s| s.name == "deploy")
            .collect();
        assert_eq!(deploys.len(), 2);
        assert!(
            deploys.iter().any(|s| s.shadowed),
            "duplicate skill name across roots must flag shadowed"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_imports_rejects_untrusted_project_and_refuses_trashing_symlinks() {
        let root = temp_dir("lifecycle");
        let agent_dir = root.join("agent");
        let project = root.join("project");
        let external = root.join("external");
        fs::create_dir_all(&agent_dir).unwrap();
        fs::create_dir_all(project.join(".pi")).unwrap();
        fs::create_dir_all(&external).unwrap();

        // Untrusted project with .pi/settings.json rejects create/import
        fs::write(project.join(".pi/settings.json"), "{}\n").unwrap();
        let draft = NewSkillDraft {
            name: "My New Skill".into(),
            scope: SkillScope::Project,
            description: "Does things".into(),
            manual_only: true,
            body: "# Instructions\n".into(),
        };
        assert!(create_skill(&agent_dir, Some(&project), &draft).is_err());

        // Global create works and writes frontmatter
        let global_draft = NewSkillDraft {
            scope: SkillScope::Global,
            ..draft.clone()
        };
        let created = create_skill(&agent_dir, Some(&project), &global_draft).unwrap();
        assert!(created.ends_with("my-new-skill/SKILL.md"));
        let content = fs::read_to_string(&created).unwrap();
        assert!(content.contains("name: my-new-skill"));
        assert!(content.contains("disable-model-invocation: true"));

        // Import single .md file into Global skills
        let src_md = external.join("Lint Helper.md");
        fs::write(
            &src_md,
            "---\nname: lint-helper\ndescription: Runs clippy\n---\nRun cargo clippy\n",
        )
        .unwrap();
        let imported = import_skill(&agent_dir, Some(&project), SkillScope::Global, &src_md).unwrap();
        assert!(imported.ends_with("lint-helper/SKILL.md"));
        assert!(imported.exists());

        // Toggle enableSkillCommands
        assert!(set_enable_skill_commands(&agent_dir, false).unwrap() == false);
        assert!(!load_skills(&agent_dir, Some(&project)).unwrap().enable_skill_commands);

        // Refuses trashing path outside managed skill roots
        let outside_file = external.join("important.md");
        fs::write(&outside_file, "keep me").unwrap();
        let fake_outside = SkillEntry {
            name: "evil".into(),
            slash_command: "/skill:evil".into(),
            description: String::new(),
            scope: SkillScope::Global,
            source_label: "Global".into(),
            path: outside_file.clone(),
            delete_path: outside_file.clone(),
            manual_only: false,
            untrusted: false,
            shadowed: false,
            deletable: true,
            diagnostics: Vec::new(),
        };
        assert!(trash_skill(&agent_dir, Some(&project), &fake_outside).is_err());
        assert!(outside_file.exists());

        // Symlinked skill directory must be marked deletable=false and rejected by trash_skill
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let linked_src = external.join("linked-skill");
            fs::create_dir_all(&linked_src).unwrap();
            fs::write(
                linked_src.join("SKILL.md"),
                "---\nname: linked-skill\ndescription: Linked\n---\nHi\n",
            )
            .unwrap();
            let link_dest = agent_dir.join("skills/linked-skill");
            symlink(&linked_src, &link_dest).unwrap();

            let snap = load_skills(&agent_dir, Some(&project)).unwrap();
            let linked = snap
                .skills
                .iter()
                .find(|s| s.name == "linked-skill")
                .expect("symlinked skill discovered");
            assert!(!linked.deletable, "symlinked skill must not be deletable");
            assert!(trash_skill(&agent_dir, Some(&project), linked).is_err());
            assert!(linked_src.exists());
        }

        let _ = fs::remove_dir_all(&root);
    }
}
