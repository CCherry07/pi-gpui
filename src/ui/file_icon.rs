//! Material Icon Theme file-type icons (MIT licensed,
//! Copyright (c) 2025 Material Extensions,
//! https://github.com/material-extensions/vscode-material-icon-theme),
//! vendored as vector SVGs under `assets/file_icons/` and lazily rasterized
//! via GPUI's built-in `SvgRenderer` into a Retina `RenderImage` cache.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use gpui::{App, ImageSource, ObjectFit, Pixels, RenderImage, Window, img, prelude::*};

use super::icon::{Icon, IconName, IconSize};
use super::theme::{ActiveTheme as _, Color};
use crate::settings::Settings;

pub const FALLBACK_ICON: &str = "file";
const TARGET_RASTER_PX: f32 = 48.0;

thread_local! {
    static FILE_ICON_CACHE: RefCell<HashMap<(&'static str, bool), Option<Arc<RenderImage>>>> =
        RefCell::new(HashMap::with_capacity(64));
}

/// Strips optional leading `@`, matching surrounding quotes, and trailing
/// `:line`, `:line-end`, `:line:col`, `:L42–48`, or `#L42` suffixes.
pub fn strip_location_and_mention(raw: &str) -> (&str, Option<u32>) {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix('@') {
        s = rest;
    }
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s = &s[1..s.len() - 1];
    }
    let (s, line_hash) = strip_hash_line_suffix(s);
    let (s, line_colon_l) = strip_colon_l_suffix(s);
    let (s, line_colon_num) = strip_colon_numeric_suffix(s);
    (s, line_colon_num.or(line_colon_l).or(line_hash))
}

fn strip_hash_line_suffix(s: &str) -> (&str, Option<u32>) {
    let Some((head, tail)) = s.rsplit_once('#') else {
        return (s, None);
    };
    if head.is_empty() {
        return (s, None);
    }
    let Some(rest) = tail.strip_prefix('L').or_else(|| tail.strip_prefix('l')) else {
        return (s, None);
    };
    if let Some(line) = parse_line_range_start(rest) {
        (head, Some(line))
    } else {
        (s, None)
    }
}

fn strip_colon_l_suffix(s: &str) -> (&str, Option<u32>) {
    let Some((head, tail)) = s.rsplit_once(':') else {
        return (s, None);
    };
    if head.is_empty() {
        return (s, None);
    }
    let Some(rest) = tail.strip_prefix('L').or_else(|| tail.strip_prefix('l')) else {
        return (s, None);
    };
    if let Some(line) = parse_line_range_start(rest) {
        (head, Some(line))
    } else {
        (s, None)
    }
}

fn strip_colon_numeric_suffix(mut s: &str) -> (&str, Option<u32>) {
    let mut line = None;
    for _ in 0..2 {
        let Some((head, tail)) = s.rsplit_once(':') else {
            break;
        };
        if head.is_empty() || tail.is_empty() {
            break;
        }
        let (first, last) = tail.split_once('-').unwrap_or((tail, tail));
        if last.parse::<u32>().is_ok()
            && let Ok(parsed) = first.parse::<u32>()
        {
            s = head;
            line = Some(parsed);
        } else {
            break;
        }
    }
    (s, line)
}

fn parse_line_range_start(rest: &str) -> Option<u32> {
    if rest.is_empty() {
        return None;
    }
    let split = rest
        .split_once('-')
        .or_else(|| rest.split_once('–'))
        .or_else(|| rest.split_once('—'));
    match split {
        Some((start, end)) => {
            let end_digits = end
                .strip_prefix('L')
                .or_else(|| end.strip_prefix('l'))
                .unwrap_or(end);
            if end_digits.is_empty() || !end_digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            start.parse::<u32>().ok().filter(|n| *n > 0)
        }
        None => rest.parse::<u32>().ok().filter(|n| *n > 0),
    }
}

/// Resolves a file path or filename to a Material Icon Theme asset stem
/// (1:1 parity with `Pie/PiCode/Models/FileIconResolver.swift`, plus `.ftl` -> `i18n`).
pub fn icon_name_for_path(raw: &str) -> &'static str {
    let (cleaned, _) = strip_location_and_mention(raw);
    if cleaned.is_empty() {
        return FALLBACK_ICON;
    }
    let normalized = if cleaned.contains('\\') {
        std::borrow::Cow::Owned(cleaned.replace('\\', "/"))
    } else {
        std::borrow::Cow::Borrowed(cleaned)
    };
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return FALLBACK_ICON;
    }
    let file_name = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if file_name.is_empty() {
        return FALLBACK_ICON;
    }
    let lower_name = file_name.to_ascii_lowercase();

    // 1. Path-scoped rules
    if lower_name.ends_with(".yml") || lower_name.ends_with(".yaml") {
        let lower_path = trimmed.to_ascii_lowercase();
        if lower_path.contains("/.github/workflows/")
            || lower_path.starts_with(".github/workflows/")
        {
            return "github-actions-workflow";
        }
    }

    // 2. Exact filename matches
    if let Some(exact) = exact_file_name_icon(&lower_name) {
        return exact;
    }

    // 3. Prefix / pattern filename matches
    if let Some(pattern) = prefix_pattern_icon(&lower_name) {
        return pattern;
    }

    // 4. Compound suffix matches (checked before single extension)
    if let Some(dot_idx) = lower_name.rfind('.')
        && dot_idx > 0
    {
        if lower_name[..dot_idx].contains('.') {
            for &(suffix, icon) in COMPOUND_SUFFIXES {
                if lower_name.ends_with(suffix) {
                    return icon;
                }
            }
        }
        // 5. Single extension matches
        let ext = &lower_name[dot_idx + 1..];
        if !ext.is_empty()
            && let Some(icon) = extension_icon(ext)
        {
            return icon;
        }
    }

    FALLBACK_ICON
}

pub fn icon_name_for_file_path(path: &Path) -> &'static str {
    icon_name_for_path(&path.to_string_lossy())
}

/// Parses an inline file reference such as `src/chat.rs:420`, `Cargo.toml`, or
/// `AppState.swift:L42–48`, returning `(path, optional_line)` when it satisfies
/// the strict anti-false-positive heuristic.
pub fn parse_inline_file_ref(raw: &str) -> Option<(&str, Option<u32>)> {
    parse_inline_file_ref_inner(raw, false)
}

/// Like [`parse_inline_file_ref`], but permits ASCII spaces inside explicit link
/// destinations (such as `file:///Users/a/my%20file.rs#L10` after percent-decoding).
pub fn parse_file_link_ref(raw: &str) -> Option<(&str, Option<u32>)> {
    parse_inline_file_ref_inner(raw, true)
}

fn parse_inline_file_ref_inner(raw: &str, allow_spaces: bool) -> Option<(&str, Option<u32>)> {
    let token = raw.trim();
    if token.is_empty()
        || token.len() > 240
        || token.contains("://")
        || token.starts_with('-')
        || token.contains("::")
        || token.chars().any(|c| {
            let bad_ws = if allow_spaces {
                c.is_whitespace() && c != ' '
            } else {
                c.is_whitespace()
            };
            bad_ws
                || matches!(
                    c,
                    '(' | ')' | '{' | '}' | '[' | ']' | '<' | '>' | ';' | ',' | '\'' | '"' | '*' | '?'
                )
        })
    {
        return None;
    }
    let (path_part, line) = strip_location_and_mention(token);
    if path_part.is_empty()
        || path_part.ends_with('/')
        || path_part.starts_with("//")
        || has_non_drive_colon(path_part)
        || is_ipv4(path_part)
        || is_semver(path_part)
    {
        return None;
    }
    let has_slash = path_part.contains('/');
    let basename = path_part.rsplit('/').next().unwrap_or(path_part);
    if basename.is_empty() {
        return None;
    }
    let lower_name = basename.to_ascii_lowercase();
    let qualified = has_slash || line.is_some();

    if is_unambiguous_exact_filename(basename, &lower_name, qualified)
        || is_unambiguous_prefix_filename(basename, &lower_name, qualified)
    {
        return Some((path_part, line));
    }

    let dot_idx = lower_name.rfind('.')?;
    if dot_idx == 0 || dot_idx + 1 >= lower_name.len() {
        return None;
    }
    if lower_name[..dot_idx].contains('.')
        && COMPOUND_SUFFIXES
            .iter()
            .any(|(suffix, _)| lower_name.ends_with(suffix))
    {
        return Some((path_part, line));
    }
    let ext = &lower_name[dot_idx + 1..];

    if has_slash || line.is_some() {
        if extension_icon(ext).is_some() {
            return Some((path_part, line));
        }
        if line.is_some() && ext.len() <= 12 && ext.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Some((path_part, line));
        }
        return None;
    }

    // Bare single-segment filename without `/` or `:line`: require curated
    // unambiguous extension allowlist to reject `console.log`, `process.env`,
    // `bounds.h`, `color.a`, `self.key`, etc.
    if is_unambiguous_bare_extension(ext) {
        return Some((path_part, line));
    }
    None
}

pub fn looks_like_file_ref(token: &str) -> bool {
    parse_inline_file_ref(token).is_some()
}

/// Whether an `@path` or `@"path with spaces"` token should display a file icon.
/// Excludes emails, trailing `/` directories, decorators (`@MainActor`, `@State`),
/// handles (`@alice`), and single-slash npm scoped packages (`@types/node`).
pub fn is_file_mention(token: &str) -> bool {
    let Some(after_at) = token.trim().strip_prefix('@') else {
        return false;
    };
    if after_at.is_empty() {
        return false;
    }
    let quoted = after_at.len() >= 2 && after_at.starts_with('"') && after_at.ends_with('"');
    let inner = if quoted {
        &after_at[1..after_at.len() - 1]
    } else {
        after_at
    };
    if inner.is_empty() || inner.ends_with('/') {
        return false;
    }
    if quoted {
        return true;
    }
    if looks_like_file_ref(inner) {
        return true;
    }
    // Nested repo paths with >= 2 `/` separators (e.g. `@scripts/ci/deploy`)
    // work even when extensionless, while `@types/node` has only 1 `/`.
    inner.matches('/').count() >= 2
        && !inner.contains("://")
        && !inner.starts_with("//")
        && inner.chars().all(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '(' | ')' | '{' | '}' | '[' | ']' | '<' | '>' | ';' | ',' | '\'' | '"'
                )
        })
}

/// Extracts an underlying file path from a context source label (e.g.,
/// `"AppState.swift:L42–48"` -> `Some("AppState.swift")`, `"Terminal"` -> `None`).
pub fn extract_file_path_from_label(label: &str) -> Option<&str> {
    parse_inline_file_ref(label).map(|(path, _)| path)
}

fn is_ipv4(s: &str) -> bool {
    let mut count = 0;
    for part in s.split('.') {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    count == 4
}

fn is_semver(s: &str) -> bool {
    let rest = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    let mut parts = rest.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(second) = parts.next() else {
        return false;
    };
    if first.is_empty()
        || second.is_empty()
        || !first.bytes().all(|b| b.is_ascii_digit())
        || !second.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn has_non_drive_colon(path: &str) -> bool {
    let bytes = path.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b':' {
            let is_windows_drive = idx == 1
                && bytes[0].is_ascii_alphabetic()
                && bytes.get(2).is_some_and(|&c| c == b'/' || c == b'\\');
            if !is_windows_drive {
                return true;
            }
        }
    }
    false
}

fn has_delimited_suffix(lower_name: &str, prefix: &str) -> bool {
    let Some(rest) = lower_name.strip_prefix(prefix) else {
        return false;
    };
    let Some(first) = rest.as_bytes().first() else {
        return false;
    };
    matches!(first, b'.' | b'-' | b'_') && rest.len() > 1
}

fn is_unambiguous_exact_filename(basename: &str, lower_name: &str, qualified: bool) -> bool {
    if exact_file_name_icon(lower_name).is_none() {
        return false;
    }
    match lower_name {
        "build" | "workspace" | "copying" => qualified,
        "readme" | "license" | "licence" | "changelog" => {
            qualified || matches!(basename, "README" | "LICENSE" | "LICENCE" | "CHANGELOG")
        }
        _ => true,
    }
}

fn is_unambiguous_prefix_filename(basename: &str, lower_name: &str, qualified: bool) -> bool {
    if lower_name == ".env" || lower_name.starts_with(".env.") {
        return true;
    }
    if lower_name.ends_with(".env") {
        return qualified;
    }
    if lower_name == "dockerfile"
        || lower_name == "containerfile"
        || has_delimited_suffix(lower_name, "dockerfile")
        || has_delimited_suffix(lower_name, "containerfile")
    {
        return true;
    }
    if (lower_name.starts_with("docker-compose") || lower_name.starts_with("compose."))
        && (lower_name.ends_with(".yml") || lower_name.ends_with(".yaml"))
    {
        return true;
    }
    if (lower_name.starts_with("tsconfig.") && lower_name.ends_with(".json"))
        || (lower_name.starts_with("eslint.config.") && lower_name.len() > "eslint.config.".len())
        || lower_name.starts_with(".eslintrc")
        || (lower_name.starts_with("prettier.config.")
            && lower_name.len() > "prettier.config.".len())
        || lower_name.starts_with(".prettierrc")
        || (lower_name.starts_with("vite.config.") && lower_name.len() > "vite.config.".len())
        || (lower_name.starts_with("webpack.config.")
            && lower_name.len() > "webpack.config.".len())
        || (lower_name.starts_with("next.config.") && lower_name.len() > "next.config.".len())
        || (lower_name.starts_with("nuxt.config.") && lower_name.len() > "nuxt.config.".len())
        || (lower_name.starts_with("tailwind.config.")
            && lower_name.len() > "tailwind.config.".len())
        || lower_name == "history.md"
    {
        return true;
    }
    if lower_name == "copying" {
        return qualified;
    }
    for prefix in ["license", "licence", "readme", "changelog"] {
        if lower_name == prefix {
            return qualified
                || matches!(basename, "LICENSE" | "LICENCE" | "README" | "CHANGELOG");
        }
        if has_delimited_suffix(lower_name, prefix) {
            return true;
        }
    }
    false
}

fn prefix_pattern_icon(lower_name: &str) -> Option<&'static str> {
    if lower_name == ".env" || lower_name.starts_with(".env.") || lower_name.ends_with(".env") {
        return Some("tune");
    }
    if (lower_name.starts_with("dockerfile")
        || lower_name.starts_with("containerfile")
        || lower_name.starts_with("docker-compose")
        || lower_name.starts_with("compose."))
        && (lower_name.starts_with("dockerfile")
            || lower_name.starts_with("containerfile")
            || lower_name.ends_with(".yml")
            || lower_name.ends_with(".yaml"))
    {
        return Some("docker");
    }
    if lower_name.starts_with("tsconfig.") && lower_name.ends_with(".json") {
        return Some("tsconfig");
    }
    if lower_name.starts_with("eslint.config.") || lower_name.starts_with(".eslintrc") {
        return Some("eslint");
    }
    if lower_name.starts_with("prettier.config.") || lower_name.starts_with(".prettierrc") {
        return Some("prettier");
    }
    if lower_name.starts_with("vite.config.") {
        return Some("vite");
    }
    if lower_name.starts_with("webpack.config.") {
        return Some("webpack");
    }
    if lower_name.starts_with("next.config.") {
        return Some("next");
    }
    if lower_name.starts_with("nuxt.config.") {
        return Some("nuxt");
    }
    if lower_name.starts_with("tailwind.config.") {
        return Some("tailwindcss");
    }
    if lower_name.starts_with("license")
        || lower_name.starts_with("licence")
        || lower_name == "copying"
    {
        return Some("license");
    }
    if lower_name.starts_with("readme") {
        return Some("readme");
    }
    if lower_name.starts_with("changelog") || lower_name == "history.md" {
        return Some("changelog");
    }
    None
}

fn exact_file_name_icon(lower_name: &str) -> Option<&'static str> {
    Some(match lower_name {
        // AI agent context files
        "agents.md" => "agent",
        "claude.md" => "claude",
        "gemini.md" => "gemini-ai",
        ".cursorrules" | ".cursorignore" => "cursor",

        // Docs
        "readme" | "readme.md" | "readme.txt" => "readme",
        "changelog.md" | "changes.md" => "changelog",
        "license" | "license.md" | "license.txt" => "license",

        // Rust / Cargo
        "cargo.toml" => "toml",
        "cargo.lock" => "lock",
        "rust-toolchain"
        | "rust-toolchain.toml"
        | "rustfmt.toml"
        | ".rustfmt.toml"
        | "clippy.toml" => "rust",

        // Swift / Apple
        "package.swift" => "swift",
        "package.resolved" => "lock",

        // JS / TS / Package managers
        "package.json" | "package-lock.json" | ".nvmrc" | ".node-version" => "nodejs",
        ".npmrc" | ".npmignore" => "npm",
        "pnpm-lock.yaml" | "pnpm-workspace.yaml" | ".pnpmfile.cjs" => "pnpm",
        "yarn.lock" | ".yarnrc" | ".yarnrc.yml" => "yarn",
        "bun.lock" | "bun.lockb" | "bunfig.toml" => "bun",
        "tsconfig.json" | "jsconfig.json" => "tsconfig",
        ".eslintignore" => "eslint",
        ".prettierignore" => "prettier",

        // Go
        "go.mod" | "go.sum" | "go.work" => "go-mod",

        // Build / Infra / Git
        "dockerfile" | "containerfile" | ".dockerignore" => "docker",
        "makefile" | "gnumakefile" | "justfile" => "makefile",
        "cmakelists.txt" => "cmake",
        "build" | "build.bazel" | "workspace" | "workspace.bazel" | "module.bazel" => "bazel",
        "pom.xml" => "maven",
        "build.gradle"
        | "build.gradle.kts"
        | "settings.gradle"
        | "settings.gradle.kts"
        | "gradlew" => "gradle",
        "flake.nix" => "nix",
        "flake.lock"
        | "gemfile.lock"
        | "podfile.lock"
        | "poetry.lock"
        | "uv.lock"
        | "pipfile.lock" => "lock",
        "gemfile" | "podfile" => "ruby",
        "pipfile" | "requirements.txt" => "python",
        "pyproject.toml" => "toml",
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitkeep" => "git",
        ".editorconfig" => "editorconfig",
        "favicon.ico" => "favicon",
        _ => return None,
    })
}

const COMPOUND_SUFFIXES: &[(&str, &str)] = &[
    (".d.ts", "typescript-def"),
    (".d.mts", "typescript-def"),
    (".d.cts", "typescript-def"),
    (".test.tsx", "test-jsx"),
    (".spec.tsx", "test-jsx"),
    (".test.jsx", "test-jsx"),
    (".spec.jsx", "test-jsx"),
    (".test.ts", "test-ts"),
    (".spec.ts", "test-ts"),
    (".test.mts", "test-ts"),
    (".test.js", "test-js"),
    (".spec.js", "test-js"),
    (".test.mjs", "test-js"),
    (".test.cjs", "test-js"),
    (".stories.tsx", "storybook"),
    (".stories.ts", "storybook"),
    (".stories.jsx", "storybook"),
    (".stories.js", "storybook"),
    (".js.map", "javascript-map"),
    (".mjs.map", "javascript-map"),
    (".cjs.map", "javascript-map"),
    (".tar.gz", "zip"),
    (".tar.bz2", "zip"),
    (".tar.xz", "zip"),
];

fn extension_icon(ext: &str) -> Option<&'static str> {
    Some(match ext {
        // Swift / Apple
        "swift" => "swift",
        "xcstrings" | "strings" | "stringsdict" | "ftl" => "i18n",
        "pbxproj" | "xcconfig" => "settings",
        "entitlements" | "plist" | "xib" | "storyboard" | "xcscheme" => "xml",

        // Rust / Systems
        "rs" => "rust",
        "c" | "m" => "c",
        "h" => "h",
        "cc" | "cpp" | "cxx" | "mm" => "cpp",
        "hh" | "hpp" | "hxx" => "hpp",
        "zig" => "zig",
        "cmake" => "cmake",
        "mk" => "makefile",

        // JS / TS / Web
        "ts" | "mts" | "cts" => "typescript",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "react",
        "tsx" => "react_ts",
        "vue" => "vue",
        "svelte" => "svelte",
        "astro" => "astro",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "sass",
        "less" => "less",

        // Backend / Scripting / Mobile
        "py" | "pyi" | "pyw" | "ipynb" => "python",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "gradle" => "gradle",
        "cs" => "csharp",
        "rb" | "rake" | "gemspec" => "ruby",
        "php" => "php",
        "lua" => "lua",
        "dart" => "dart",
        "ex" | "exs" => "elixir",
        "scala" | "sbt" => "scala",
        "r" => "r",
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" => "console",
        "nix" => "nix",
        "bzl" | "bazel" => "bazel",

        // Data / Config / Schemas / Infra
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" | "xsd" | "xsl" => "xml",
        "ini" | "cfg" | "conf" | "config" | "properties" => "settings",
        "env" => "tune",
        "sql" | "sqlite" | "sqlite3" | "db" => "database",
        "graphql" | "gql" => "graphql",
        "proto" => "proto",
        "prisma" => "prisma",
        "http" | "rest" => "http",
        "tf" | "tfvars" | "hcl" => "terraform",
        "dockerfile" => "docker",
        "lock" => "lock",

        // Docs & Text
        "md" | "mdx" | "markdown" => "markdown",
        "txt" | "rtf" | "rst" | "adoc" => "document",
        "csv" | "tsv" | "xls" | "xlsx" => "table",

        // Media / Fonts / Archives / Binary
        "pdf" => "pdf",
        "svg" => "svg",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "ico" | "icns" | "bmp" | "tiff"
        | "avif" => "image",
        "mp4" | "mov" | "mkv" | "webm" | "avi" => "video",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" => "audio",
        "ttf" | "otf" | "woff" | "woff2" => "font",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "dmg" => "zip",
        "wasm" | "wat" => "webassembly",
        "bin" | "node" | "dylib" | "so" | "dll" | "o" | "a" => "hex",
        "log" => "log",
        "diff" | "patch" => "diff",
        "key" | "pem" | "pub" => "key",
        "crt" | "cer" | "p12" => "certificate",
        _ => return None,
    })
}

/// Curated unambiguous extensions safe to match on bare single-segment filenames
/// without `/` or `:line` (excludes ambiguous property/single-letter names such
/// as `log`, `env`, `key`, `lock`, `config`, `node`, `db`, `diff`, `patch`,
/// `rest`, `pub`, `cmd`, `c`, `h`, `m`, `r`, `o`, `a`, `bin`, `http`, `bat`,
/// `so`, `dll`, `dmg`).
fn is_unambiguous_bare_extension(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "swift"
            | "ts"
            | "tsx"
            | "mts"
            | "cts"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "vue"
            | "svelte"
            | "astro"
            | "py"
            | "pyi"
            | "pyw"
            | "ipynb"
            | "go"
            | "java"
            | "kt"
            | "kts"
            | "cs"
            | "rb"
            | "rake"
            | "gemspec"
            | "php"
            | "lua"
            | "dart"
            | "ex"
            | "exs"
            | "scala"
            | "sbt"
            | "cpp"
            | "cxx"
            | "cc"
            | "hpp"
            | "hxx"
            | "hh"
            | "mm"
            | "zig"
            | "cmake"
            | "mk"
            | "gradle"
            | "sh"
            | "bash"
            | "zsh"
            | "fish"
            | "ps1"
            | "nix"
            | "bzl"
            | "bazel"
            | "toml"
            | "yaml"
            | "yml"
            | "json"
            | "jsonc"
            | "json5"
            | "jsonl"
            | "ndjson"
            | "xml"
            | "xsd"
            | "xsl"
            | "plist"
            | "xcstrings"
            | "strings"
            | "stringsdict"
            | "pbxproj"
            | "xcconfig"
            | "entitlements"
            | "xib"
            | "storyboard"
            | "xcscheme"
            | "ftl"
            | "ini"
            | "cfg"
            | "conf"
            | "properties"
            | "sql"
            | "sqlite"
            | "sqlite3"
            | "graphql"
            | "gql"
            | "proto"
            | "prisma"
            | "tf"
            | "tfvars"
            | "hcl"
            | "dockerfile"
            | "md"
            | "mdx"
            | "markdown"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "sass"
            | "less"
            | "txt"
            | "rtf"
            | "rst"
            | "adoc"
            | "csv"
            | "tsv"
            | "xls"
            | "xlsx"
            | "pdf"
            | "svg"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "heic"
            | "ico"
            | "icns"
            | "bmp"
            | "tiff"
            | "avif"
            | "mp4"
            | "mov"
            | "mkv"
            | "webm"
            | "avi"
            | "mp3"
            | "wav"
            | "flac"
            | "aac"
            | "m4a"
            | "ogg"
            | "ttf"
            | "otf"
            | "woff"
            | "woff2"
            | "zip"
            | "tar"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "7z"
            | "rar"
            | "wasm"
            | "wat"
            | "pem"
            | "crt"
            | "cer"
            | "p12"
    )
}

pub fn svg_bytes(stem: &str, is_dark: bool) -> &'static [u8] {
    if !is_dark {
        match stem {
            "bun" => return include_bytes!("../../assets/file_icons/bun_light.svg"),
            "cursor" => return include_bytes!("../../assets/file_icons/cursor_light.svg"),
            "next" => return include_bytes!("../../assets/file_icons/next_light.svg"),
            "pnpm" => return include_bytes!("../../assets/file_icons/pnpm_light.svg"),
            "toml" => return include_bytes!("../../assets/file_icons/toml_light.svg"),
            _ => {}
        }
    }
    match stem {
        "agent" => include_bytes!("../../assets/file_icons/agent.svg"),
        "astro" => include_bytes!("../../assets/file_icons/astro.svg"),
        "audio" => include_bytes!("../../assets/file_icons/audio.svg"),
        "bazel" => include_bytes!("../../assets/file_icons/bazel.svg"),
        "bun" => include_bytes!("../../assets/file_icons/bun.svg"),
        "c" => include_bytes!("../../assets/file_icons/c.svg"),
        "certificate" => include_bytes!("../../assets/file_icons/certificate.svg"),
        "changelog" => include_bytes!("../../assets/file_icons/changelog.svg"),
        "claude" => include_bytes!("../../assets/file_icons/claude.svg"),
        "cmake" => include_bytes!("../../assets/file_icons/cmake.svg"),
        "console" => include_bytes!("../../assets/file_icons/console.svg"),
        "cpp" => include_bytes!("../../assets/file_icons/cpp.svg"),
        "csharp" => include_bytes!("../../assets/file_icons/csharp.svg"),
        "css" => include_bytes!("../../assets/file_icons/css.svg"),
        "cursor" => include_bytes!("../../assets/file_icons/cursor.svg"),
        "dart" => include_bytes!("../../assets/file_icons/dart.svg"),
        "database" => include_bytes!("../../assets/file_icons/database.svg"),
        "diff" => include_bytes!("../../assets/file_icons/diff.svg"),
        "docker" => include_bytes!("../../assets/file_icons/docker.svg"),
        "document" => include_bytes!("../../assets/file_icons/document.svg"),
        "editorconfig" => include_bytes!("../../assets/file_icons/editorconfig.svg"),
        "elixir" => include_bytes!("../../assets/file_icons/elixir.svg"),
        "eslint" => include_bytes!("../../assets/file_icons/eslint.svg"),
        "favicon" => include_bytes!("../../assets/file_icons/favicon.svg"),
        "file" => include_bytes!("../../assets/file_icons/file.svg"),
        "font" => include_bytes!("../../assets/file_icons/font.svg"),
        "gemini-ai" => include_bytes!("../../assets/file_icons/gemini-ai.svg"),
        "git" => include_bytes!("../../assets/file_icons/git.svg"),
        "github-actions-workflow" => {
            include_bytes!("../../assets/file_icons/github-actions-workflow.svg")
        }
        "go-mod" => include_bytes!("../../assets/file_icons/go-mod.svg"),
        "go" => include_bytes!("../../assets/file_icons/go.svg"),
        "gradle" => include_bytes!("../../assets/file_icons/gradle.svg"),
        "graphql" => include_bytes!("../../assets/file_icons/graphql.svg"),
        "h" => include_bytes!("../../assets/file_icons/h.svg"),
        "hex" => include_bytes!("../../assets/file_icons/hex.svg"),
        "hpp" => include_bytes!("../../assets/file_icons/hpp.svg"),
        "html" => include_bytes!("../../assets/file_icons/html.svg"),
        "http" => include_bytes!("../../assets/file_icons/http.svg"),
        "i18n" => include_bytes!("../../assets/file_icons/i18n.svg"),
        "image" => include_bytes!("../../assets/file_icons/image.svg"),
        "java" => include_bytes!("../../assets/file_icons/java.svg"),
        "javascript-map" => include_bytes!("../../assets/file_icons/javascript-map.svg"),
        "javascript" => include_bytes!("../../assets/file_icons/javascript.svg"),
        "json" => include_bytes!("../../assets/file_icons/json.svg"),
        "key" => include_bytes!("../../assets/file_icons/key.svg"),
        "kotlin" => include_bytes!("../../assets/file_icons/kotlin.svg"),
        "less" => include_bytes!("../../assets/file_icons/less.svg"),
        "license" => include_bytes!("../../assets/file_icons/license.svg"),
        "lock" => include_bytes!("../../assets/file_icons/lock.svg"),
        "log" => include_bytes!("../../assets/file_icons/log.svg"),
        "lua" => include_bytes!("../../assets/file_icons/lua.svg"),
        "makefile" => include_bytes!("../../assets/file_icons/makefile.svg"),
        "markdown" => include_bytes!("../../assets/file_icons/markdown.svg"),
        "maven" => include_bytes!("../../assets/file_icons/maven.svg"),
        "next" => include_bytes!("../../assets/file_icons/next.svg"),
        "nix" => include_bytes!("../../assets/file_icons/nix.svg"),
        "nodejs" => include_bytes!("../../assets/file_icons/nodejs.svg"),
        "npm" => include_bytes!("../../assets/file_icons/npm.svg"),
        "nuxt" => include_bytes!("../../assets/file_icons/nuxt.svg"),
        "pdf" => include_bytes!("../../assets/file_icons/pdf.svg"),
        "php" => include_bytes!("../../assets/file_icons/php.svg"),
        "pnpm" => include_bytes!("../../assets/file_icons/pnpm.svg"),
        "prettier" => include_bytes!("../../assets/file_icons/prettier.svg"),
        "prisma" => include_bytes!("../../assets/file_icons/prisma.svg"),
        "proto" => include_bytes!("../../assets/file_icons/proto.svg"),
        "python" => include_bytes!("../../assets/file_icons/python.svg"),
        "r" => include_bytes!("../../assets/file_icons/r.svg"),
        "react" => include_bytes!("../../assets/file_icons/react.svg"),
        "react_ts" => include_bytes!("../../assets/file_icons/react_ts.svg"),
        "readme" => include_bytes!("../../assets/file_icons/readme.svg"),
        "ruby" => include_bytes!("../../assets/file_icons/ruby.svg"),
        "rust" => include_bytes!("../../assets/file_icons/rust.svg"),
        "sass" => include_bytes!("../../assets/file_icons/sass.svg"),
        "scala" => include_bytes!("../../assets/file_icons/scala.svg"),
        "settings" => include_bytes!("../../assets/file_icons/settings.svg"),
        "storybook" => include_bytes!("../../assets/file_icons/storybook.svg"),
        "svelte" => include_bytes!("../../assets/file_icons/svelte.svg"),
        "svg" => include_bytes!("../../assets/file_icons/svg.svg"),
        "swift" => include_bytes!("../../assets/file_icons/swift.svg"),
        "table" => include_bytes!("../../assets/file_icons/table.svg"),
        "tailwindcss" => include_bytes!("../../assets/file_icons/tailwindcss.svg"),
        "terraform" => include_bytes!("../../assets/file_icons/terraform.svg"),
        "test-js" => include_bytes!("../../assets/file_icons/test-js.svg"),
        "test-jsx" => include_bytes!("../../assets/file_icons/test-jsx.svg"),
        "test-ts" => include_bytes!("../../assets/file_icons/test-ts.svg"),
        "toml" => include_bytes!("../../assets/file_icons/toml.svg"),
        "tsconfig" => include_bytes!("../../assets/file_icons/tsconfig.svg"),
        "tune" => include_bytes!("../../assets/file_icons/tune.svg"),
        "typescript-def" => include_bytes!("../../assets/file_icons/typescript-def.svg"),
        "typescript" => include_bytes!("../../assets/file_icons/typescript.svg"),
        "video" => include_bytes!("../../assets/file_icons/video.svg"),
        "vite" => include_bytes!("../../assets/file_icons/vite.svg"),
        "vue" => include_bytes!("../../assets/file_icons/vue.svg"),
        "webassembly" => include_bytes!("../../assets/file_icons/webassembly.svg"),
        "webpack" => include_bytes!("../../assets/file_icons/webpack.svg"),
        "xml" => include_bytes!("../../assets/file_icons/xml.svg"),
        "yaml" => include_bytes!("../../assets/file_icons/yaml.svg"),
        "yarn" => include_bytes!("../../assets/file_icons/yarn.svg"),
        "zig" => include_bytes!("../../assets/file_icons/zig.svg"),
        "zip" => include_bytes!("../../assets/file_icons/zip.svg"),
        _ => include_bytes!("../../assets/file_icons/file.svg"),
    }
}

pub fn all_referenced_icon_names() -> Vec<&'static str> {
    let mut set: BTreeSet<&'static str> = BTreeSet::new();
    for stem in [
        "agent",
        "astro",
        "audio",
        "bazel",
        "bun",
        "c",
        "certificate",
        "changelog",
        "claude",
        "cmake",
        "console",
        "cpp",
        "csharp",
        "css",
        "cursor",
        "dart",
        "database",
        "diff",
        "docker",
        "document",
        "editorconfig",
        "elixir",
        "eslint",
        "favicon",
        "file",
        "font",
        "gemini-ai",
        "git",
        "github-actions-workflow",
        "go-mod",
        "go",
        "gradle",
        "graphql",
        "h",
        "hex",
        "hpp",
        "html",
        "http",
        "i18n",
        "image",
        "java",
        "javascript-map",
        "javascript",
        "json",
        "key",
        "kotlin",
        "less",
        "license",
        "lock",
        "log",
        "lua",
        "makefile",
        "markdown",
        "maven",
        "next",
        "nix",
        "nodejs",
        "npm",
        "nuxt",
        "pdf",
        "php",
        "pnpm",
        "prettier",
        "prisma",
        "proto",
        "python",
        "r",
        "react",
        "react_ts",
        "readme",
        "ruby",
        "rust",
        "sass",
        "scala",
        "settings",
        "storybook",
        "svelte",
        "svg",
        "swift",
        "table",
        "tailwindcss",
        "terraform",
        "test-js",
        "test-jsx",
        "test-ts",
        "toml",
        "tsconfig",
        "tune",
        "typescript-def",
        "typescript",
        "video",
        "vite",
        "vue",
        "webassembly",
        "webpack",
        "xml",
        "yaml",
        "yarn",
        "zig",
        "zip",
    ] {
        set.insert(stem);
    }
    set.into_iter().collect()
}

pub fn render_image_for_stem(
    stem: &'static str,
    is_dark: bool,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    FILE_ICON_CACHE.with(|cache| {
        if let Some(hit) = cache.borrow().get(&(stem, is_dark)) {
            return hit.clone();
        }
        let bytes = svg_bytes(stem, is_dark);
        let scale = usvg::Tree::from_data(bytes, &usvg::Options::default(), &usvg::Resolvers::default())
            .ok()
            .map(|tree| {
                let size = tree.size();
                let max_side = size.width().max(size.height()).max(1.0);
                (TARGET_RASTER_PX / max_side).clamp(1.0, 4.0)
            })
            .unwrap_or(2.0);
        let rendered = cx.svg_renderer().render_single_frame(bytes, scale).ok();
        cache.borrow_mut().insert((stem, is_dark), rendered.clone());
        rendered
    })
}

pub fn render_image_for_path(path: &str, cx: &App) -> Option<Arc<RenderImage>> {
    render_image_for_stem(icon_name_for_path(path), cx.theme().is_dark(), cx)
}

#[derive(IntoElement)]
pub struct FileTypeIcon {
    stem: &'static str,
    size: IconSize,
    custom_px: Option<Pixels>,
}

impl FileTypeIcon {
    pub fn from_path(path: impl AsRef<str>) -> Self {
        Self::from_stem(icon_name_for_path(path.as_ref()))
    }

    pub fn from_path_buf(path: &Path) -> Self {
        Self::from_stem(icon_name_for_file_path(path))
    }

    pub fn from_stem(stem: &'static str) -> Self {
        Self {
            stem,
            size: IconSize::Small,
            custom_px: None,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self.custom_px = None;
        self
    }

    pub fn px(mut self, px: Pixels) -> Self {
        self.custom_px = Some(px);
        self
    }
}

impl RenderOnce for FileTypeIcon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size_px = self
            .custom_px
            .unwrap_or_else(|| self.size.pixels(Settings::get(cx)));
        if let Some(frame) = render_image_for_stem(self.stem, cx.theme().is_dark(), cx) {
            img(ImageSource::Render(frame))
                .flex_none()
                .size(size_px)
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            Icon::new(IconName::File)
                .size(self.size)
                .color(Color::Muted)
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_material_file_icons_with_pie_parity() {
        assert_eq!(icon_name_for_path("PiCode/App/AppState.swift"), "swift");
        assert_eq!(icon_name_for_path("crates/pi-rpc/src/rpc.rs"), "rust");
        assert_eq!(icon_name_for_path("Cargo.toml"), "toml");
        assert_eq!(icon_name_for_path("Cargo.lock"), "lock");
        assert_eq!(icon_name_for_path("src/index.ts"), "typescript");
        assert_eq!(icon_name_for_path("src/types.d.ts"), "typescript-def");
        assert_eq!(icon_name_for_path("src/Button.tsx"), "react_ts");
        assert_eq!(icon_name_for_path("src/Button.test.tsx"), "test-jsx");
        assert_eq!(icon_name_for_path("src/App.test.ts"), "test-ts");
        assert_eq!(icon_name_for_path("src/App.vue"), "vue");
        assert_eq!(icon_name_for_path("package.json"), "nodejs");
        assert_eq!(icon_name_for_path("tsconfig.build.json"), "tsconfig");
        assert_eq!(icon_name_for_path("AGENTS.md"), "agent");
        assert_eq!(icon_name_for_path("CLAUDE.md"), "claude");
        assert_eq!(icon_name_for_path("README.md"), "readme");
        assert_eq!(icon_name_for_path("assets/languages/en.ftl"), "i18n");
        assert_eq!(icon_name_for_path("PiCode/Localizable.xcstrings"), "i18n");
        assert_eq!(
            icon_name_for_path(".github/workflows/ci.yml"),
            "github-actions-workflow"
        );
        assert_eq!(icon_name_for_path(".env.local"), "tune");
        assert_eq!(icon_name_for_path("Dockerfile.prod"), "docker");
        assert_eq!(icon_name_for_path("pi-napi.darwin-arm64.node"), "hex");
        assert_eq!(icon_name_for_path("scripts/build.sh"), "console");
        assert_eq!(icon_name_for_path("src/chat.rs:420"), "rust");
        assert_eq!(icon_name_for_path("AppState.swift:L42–48"), "swift");
        assert_eq!(icon_name_for_path("@\"docs/my notes.md\""), "markdown");
        assert_eq!(icon_name_for_path("unknown.foobarxyz"), "file");
        assert_eq!(icon_name_for_path(""), "file");
    }

    #[test]
    fn dual_appearance_icons_select_light_and_dark_variants() {
        for stem in ["cursor", "pnpm", "bun", "toml", "next"] {
            let dark = svg_bytes(stem, true);
            let light = svg_bytes(stem, false);
            assert_ne!(dark, light, "{stem} must differ between light and dark");
            assert!(
                usvg::Tree::from_data(dark, &usvg::Options::default(), &usvg::Resolvers::default())
                    .is_ok()
            );
            assert!(
                usvg::Tree::from_data(
                    light,
                    &usvg::Options::default(),
                    &usvg::Resolvers::default()
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn every_referenced_stem_embeds_valid_svg() {
        for stem in all_referenced_icon_names() {
            for is_dark in [true, false] {
                let bytes = svg_bytes(stem, is_dark);
                assert!(!bytes.is_empty(), "empty svg for {stem}");
                let tree = usvg::Tree::from_data(
                    bytes,
                    &usvg::Options::default(),
                    &usvg::Resolvers::default(),
                );
                assert!(tree.is_ok(), "invalid svg for {stem} (dark={is_dark})");
            }
        }
    }

    #[test]
    fn file_ref_and_mention_heuristics_reject_false_positives() {
        for yes in [
            "src/chat.rs:420",
            "Cargo.toml",
            "AppState.swift",
            "en.ftl",
            ".github/workflows/ci.yml",
            "logs/app.log",
            "foo.h:12",
            "Dockerfile",
            "Makefile",
            "src/Button.test.tsx",
        ] {
            assert!(looks_like_file_ref(yes), "should accept {yes}");
        }
        for no in [
            "console.log",
            "process.env",
            "self.key",
            "self.lock",
            "bounds.h",
            "color.a",
            "app.config",
            "ast.node",
            "item.diff",
            "light/dark",
            "read/write",
            "true/false",
            "v0.3.2",
            "127.0.0.1",
            "foo.bar()",
            "std::fmt",
            "https://example.com",
            "--foo=bar.rs",
            "src/",
        ] {
            assert!(!looks_like_file_ref(no), "should reject {no}");
        }
        for yes_m in [
            "@src/chat.rs",
            "@Cargo.toml",
            "@\"docs/my notes.md\"",
            "@scripts/ci/deploy",
        ] {
            assert!(is_file_mention(yes_m), "should accept mention {yes_m}");
        }
        for no_m in [
            "@MainActor",
            "@State",
            "@Sendable",
            "@Override",
            "@dataclass",
            "@alice",
            "@types/node",
            "@src/",
            "user@example.com",
        ] {
            assert!(!is_file_mention(no_m), "should reject mention {no_m}");
        }
        assert_eq!(
            extract_file_path_from_label("AppState.swift:L42–48"),
            Some("AppState.swift")
        );
        assert_eq!(
            extract_file_path_from_label("src/chat.rs:10-40"),
            Some("src/chat.rs")
        );
        assert_eq!(extract_file_path_from_label("Terminal"), None);
        assert_eq!(extract_file_path_from_label("bash"), None);
    }

    #[test]
    fn rejects_common_english_words_as_bare_file_refs() {
        for no in [
            "build",
            "Build",
            "workspace",
            "Workspace",
            "license",
            "License",
            "licence",
            "licensed",
            "licenses",
            "readme",
            "Readme",
            "readmes",
            "copying",
            "Copying",
            "changelog",
            "changelogs",
            "dockerfiles",
            "containerfiles",
        ] {
            assert!(!looks_like_file_ref(no), "should reject bare word {no}");
        }
        for yes in [
            "README",
            "LICENSE",
            "CHANGELOG",
            "README.md",
            "LICENSE-MIT",
            "Dockerfile.prod",
            "app/BUILD",
            "BUILD:12",
            "WORKSPACE:1",
            "docs/readme",
            "COPYING:1",
        ] {
            assert!(looks_like_file_ref(yes), "should accept {yes}");
        }
        // Structured file surfaces still resolve exact extensionless names:
        assert_eq!(icon_name_for_path("BUILD"), "bazel");
        assert_eq!(icon_name_for_path("WORKSPACE"), "bazel");
        assert_eq!(icon_name_for_path("COPYING"), "license");
    }
}
