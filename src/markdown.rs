//! Markdown for assistant answers, styled after Zed's agent panel
//! (`MarkdownStyle::themed(MarkdownFont::Agent)` and the default renderer in
//! Zed's `markdown` crate). The source is parsed once per change into a small
//! tree; every text block renders as one selectable text element.

mod clipboard;

use std::borrow::Cow;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Entity, FontWeight, GlobalElementId, Hsla,
    LayoutId, MouseButton, Pixels, ScrollHandle, SharedString, TextRun, Window, anchored, deferred,
    div, px,
};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::selectable::{INLINE_ICON_SPACER, SelectableText, SelectionGroup, SpanStyle, TextSelection};
use crate::settings::Settings;
use crate::ui::file_icon;
use crate::ui::prelude::*;

/// Text plus styled byte ranges (sorted, not overlapping).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub spans: Vec<(Range<usize>, SpanStyle)>,
}

/// GitHub-Flavored Markdown semantic alert type (`> [!NOTE]`, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl AlertKind {
    pub fn parse_marker(line: &str) -> Option<Self> {
        match line.trim().to_ascii_uppercase().as_str() {
            "[!NOTE]" => Some(Self::Note),
            "[!TIP]" => Some(Self::Tip),
            "[!IMPORTANT]" => Some(Self::Important),
            "[!WARNING]" => Some(Self::Warning),
            "[!CAUTION]" => Some(Self::Caution),
            _ => None,
        }
    }

    pub fn marker(self) -> &'static str {
        match self {
            Self::Note => "[!NOTE]",
            Self::Tip => "[!TIP]",
            Self::Important => "[!IMPORTANT]",
            Self::Warning => "[!WARNING]",
            Self::Caution => "[!CAUTION]",
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Note => t!("md-alert-note"),
            Self::Tip => t!("md-alert-tip"),
            Self::Important => t!("md-alert-important"),
            Self::Warning => t!("md-alert-warning"),
            Self::Caution => t!("md-alert-caution"),
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Note => IconName::Info,
            Self::Tip => IconName::Sparkle,
            Self::Important => IconName::Info,
            Self::Warning => IconName::Warning,
            Self::Caution => IconName::Warning,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// `tight`: text of a tight list item, which has no paragraph around it.
    Paragraph {
        inline: Inline,
        tight: bool,
    },
    Heading {
        level: u8,
        inline: Inline,
    },
    Code {
        language: Option<String>,
        text: String,
    },
    /// Display math block (`$$...$$`).
    Math(String),
    Rule,
    Quote(Vec<Node>),
    /// GitHub-Flavored Markdown alert callout (`> [!NOTE] ...`).
    Alert {
        kind: AlertKind,
        children: Vec<Node>,
    },
    /// `start` is the first number of an ordered list.
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    /// Rows of cells; the first row is the header when `header` is set.
    Table {
        rows: Vec<Vec<Inline>>,
        header: bool,
    },
    /// A paragraph that holds only an image: `inline` is its alt text as a
    /// link to `source`. `local` is set by [`resolve_images`] for a picture
    /// that can be shown; otherwise the paragraph renders as text.
    Image {
        inline: Inline,
        source: String,
        local: Option<PathBuf>,
    },
}

struct ImageCandidate {
    path: String,
    alt: String,
    closed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// `Some` for task list items: whether the box is checked.
    pub task: Option<bool>,
    pub children: Vec<Node>,
}

const PARSER_OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_MATH);

/// Lightweight O(N) streaming markdown auto-closer (`remend`-style): appends
/// missing closing delimiters for unfinished code fences, inline code, math,
/// emphasis, strikethrough, and links so live streaming never flickers.
pub fn close_incomplete_markdown(source: &str) -> Cow<'_, str> {
    if source.is_empty() {
        return Cow::Borrowed(source);
    }

    // Track whether we are inside a fenced code block (``` or ~~~).
    let mut open_fence: Option<(char, usize)> = None;
    for line in source.lines() {
        let trimmed = line.trim_start();
        if let Some((fence_ch, fence_len)) = open_fence {
            let count = trimmed.chars().take_while(|&c| c == fence_ch).count();
            if count >= fence_len && trimmed[count * fence_ch.len_utf8()..].trim().is_empty() {
                open_fence = None;
            }
        } else {
            let first = trimmed.chars().next();
            if matches!(first, Some('`' | '~')) {
                let ch = first.unwrap();
                let count = trimmed.chars().take_while(|&c| c == ch).count();
                if count >= 3 {
                    let info = &trimmed[count..];
                    if ch == '~' || !info.contains('`') {
                        open_fence = Some((ch, count));
                    }
                }
            }
        }
    }

    if let Some((fence_ch, fence_len)) = open_fence {
        let mut out = String::with_capacity(source.len() + fence_len + 2);
        out.push_str(source);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        for _ in 0..fence_len {
            out.push(fence_ch);
        }
        return Cow::Owned(out);
    }

    // Scan only the tail paragraph (after the last blank line) for inline markers.
    let tail_start = source.rfind("\n\n").map_or(0, |i| i + 2);
    let tail = &source[tail_start..];
    let bytes = tail.as_bytes();
    let mut i = 0;
    let mut in_code = false;
    let mut code_ticks = 0usize;
    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut display_math = false;
    let mut inline_math = false;

    while i < bytes.len() {
        if bytes[i] == b'\\' && !in_code && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            let mut ticks = 0;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            if !in_code {
                in_code = true;
                code_ticks = ticks;
            } else if ticks == code_ticks {
                in_code = false;
                code_ticks = 0;
            }
            i += ticks;
            continue;
        }
        if in_code {
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'$' && bytes[i + 1] == b'$' {
            display_math = !display_math;
            i += 2;
            continue;
        }
        if bytes[i] == b'$' && !display_math {
            inline_math = !inline_math;
            i += 1;
            continue;
        }
        if display_math || inline_math {
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'*' {
            bold = !bold;
            i += 2;
            continue;
        }
        if bytes[i] == b'*' {
            let prev_space = i == 0 || bytes[i - 1].is_ascii_whitespace();
            let next_space = i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace();
            // Ignore bullet list markers (`* item`).
            if !(prev_space && next_space) {
                italic = !italic;
            }
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            strike = !strike;
            i += 2;
            continue;
        }
        i += 1;
    }

    let unclosed_link_paren = !in_code
        && tail
            .rfind("](")
            .is_some_and(|open| !tail[open + 2..].contains(')'));

    if !in_code && !bold && !italic && !strike && !display_math && !inline_math && !unclosed_link_paren
    {
        return Cow::Borrowed(source);
    }

    let mut out = String::with_capacity(source.len() + 12);
    out.push_str(source);
    if in_code {
        for _ in 0..code_ticks {
            out.push('`');
        }
    }
    if display_math {
        out.push_str("$$");
    } else if inline_math {
        out.push('$');
    }
    if unclosed_link_paren {
        out.push(')');
    }
    if strike {
        out.push_str("~~");
    }
    if italic {
        out.push('*');
    }
    if bold {
        out.push_str("**");
    }
    Cow::Owned(out)
}

/// Detects local workspace file references inside inline code spans such as
/// `src/chat.rs:420` or `Cargo.toml` so clicking them opens the file.
pub(crate) fn looks_like_file_ref(code: &str) -> bool {
    file_icon::looks_like_file_ref(code)
}

/// Resolves a Markdown link destination (e.g. `src/chat.rs#L42`, `Cargo.toml`,
/// `file:///.../App.swift#L10`, `picode://file?path=App.swift&line=10`) into
/// an in-app `(mention_target, icon_stem)` when it refers to a local file.
fn resolve_local_file_link(dest: &str) -> Option<(SharedString, &'static str)> {
    let trimmed = dest.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
    {
        return None;
    }
    if lower.starts_with("picode://file") {
        let query = trimmed.split_once('?')?.1;
        let mut path = None;
        let mut line = None;
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "path" {
                    path = Some(percent_decode_simple(v));
                } else if k == "line" {
                    line = v.parse::<u32>().ok().filter(|n| *n > 0);
                }
            }
        }
        let path = path.filter(|p| !p.trim().is_empty())?;
        let stem = file_icon::icon_name_for_path(&path);
        let target = match line {
            Some(l) => format!("{path}:{l}"),
            None => path,
        };
        return Some((target.into(), stem));
    }
    let (candidate, allow_spaces) = if lower.starts_with("file://") {
        let raw = &trimmed["file://".len()..];
        let raw = if raw.starts_with("localhost/") {
            &raw["localhost".len()..]
        } else {
            raw
        };
        let decoded = percent_decode_simple(raw);
        (normalize_hash_line_to_colon(&decoded), true)
    } else if trimmed.contains("://")
        || [
            "mailto:",
            "javascript:",
            "vbscript:",
            "data:",
            "blob:",
            "tel:",
            "about:",
            "urn:",
            "news:",
            "irc:",
            "magnet:",
            "sms:",
        ]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return None;
    } else {
        let had_encoded_space = lower.contains("%20");
        let decoded = percent_decode_simple(trimmed);
        (
            normalize_hash_line_to_colon(&decoded),
            had_encoded_space && !trimmed.contains(char::is_whitespace),
        )
    };
    let (path_part, line) = if allow_spaces {
        file_icon::parse_file_link_ref(&candidate)?
    } else {
        file_icon::parse_inline_file_ref(&candidate)?
    };
    let stem = file_icon::icon_name_for_path(path_part);
    let target = match line {
        Some(l) => format!("{path_part}:{l}"),
        None => path_part.to_string(),
    };
    Some((target.into(), stem))
}

fn normalize_hash_line_to_colon(raw: &str) -> String {
    if let Some((head, tail)) = raw.rsplit_once('#')
        && let Some(rest) = tail.strip_prefix('L').or_else(|| tail.strip_prefix('l'))
    {
        let start = rest
            .split_once('-')
            .or_else(|| rest.split_once('–'))
            .map_or(rest, |(a, _)| a);
        if let Ok(line) = start.parse::<u32>()
            && line > 0
            && !head.is_empty()
        {
            return format!("{head}:{line}");
        }
    }
    raw.to_string()
}

fn percent_decode_simple(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = text
                .get(i + 1..i + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// Scans plain prose text for bounded `@file` mentions and bare file paths
/// (`src/chat.rs:42`, `Cargo.toml`), returning `(byte_range, target, icon_stem)`.
pub(crate) fn find_inline_file_refs_in_prose(text: &str) -> Vec<(Range<usize>, String, &'static str)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = text[i..].chars().next().unwrap();
        let prev_ok = if i == 0 {
            true
        } else {
            text[..i]
                .chars()
                .next_back()
                .is_some_and(is_file_ref_boundary_before)
        };
        if !prev_ok || is_file_ref_whitespace_or_delim(ch) {
            i += ch.len_utf8();
            continue;
        }

        // Handle quoted `@"path with spaces"` mentions first.
        if text[i..].starts_with("@\"")
            && let Some(close_rel) = text[i + 2..].find('"')
        {
            let end = i + 2 + close_rel + 1;
            let token = &text[i..end];
            if file_icon::is_file_mention(token) {
                let inner = &token[2..token.len() - 1];
                let stem = file_icon::icon_name_for_path(inner);
                out.push((i..end, token.to_string(), stem));
                i = end;
                continue;
            }
        }

        // Scan up to next whitespace or CJK/bracket terminator.
        let start = i;
        let mut end = start;
        while end < bytes.len() {
            let c = text[end..].chars().next().unwrap();
            if is_file_ref_stop_char(c) {
                break;
            }
            end += c.len_utf8();
        }
        if end > start {
            let mut trimmed_end = end;
            while trimmed_end > start {
                let last = text[start..trimmed_end].chars().next_back().unwrap();
                let strip = match last {
                    '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '`' => true,
                    ')' => !text[start..trimmed_end - 1].contains('('),
                    ']' => !text[start..trimmed_end - 1].contains('['),
                    '}' => !text[start..trimmed_end - 1].contains('{'),
                    '>' => !text[start..trimmed_end - 1].contains('<'),
                    _ => false,
                };
                if strip {
                    trimmed_end -= last.len_utf8();
                } else {
                    break;
                }
            }
            let cand = &text[start..trimmed_end];
            if !cand.is_empty() && !cand.contains("://") {
                if cand.starts_with('@') {
                    if file_icon::is_file_mention(cand) {
                        let stem = file_icon::icon_name_for_path(cand);
                        out.push((start..trimmed_end, cand.to_string(), stem));
                    }
                } else if !cand.contains('@')
                    && let Some((path_part, line)) = file_icon::parse_inline_file_ref(cand)
                {
                    let stem = file_icon::icon_name_for_path(path_part);
                    let target = match line {
                        Some(l) => format!("{path_part}:{l}"),
                        None => path_part.to_string(),
                    };
                    out.push((start..trimmed_end, target, stem));
                }
            }
        }
        i = end.max(start + ch.len_utf8());
    }
    out
}

fn is_file_ref_boundary_before(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '(' | '['
                | '{'
                | '<'
                | '（'
                | '「'
                | '『'
                | '【'
                | '《'
                | '〈'
                | '、'
                | '，'
                | '。'
                | '：'
                | '；'
                | '！'
                | '？'
                | '“'
                | '‘'
                | '·'
                | ','
                | ';'
                | ':'
        )
}

fn is_file_ref_whitespace_or_delim(c: char) -> bool {
    c.is_whitespace() || matches!(c, '(' | '[' | '{' | '<' | '（' | '「' | '『' | '【' | '《' | '〈')
}

fn is_file_ref_stop_char(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '（' | '）'
                | '「'
                | '」'
                | '『'
                | '』'
                | '【'
                | '】'
                | '《'
                | '》'
                | '〈'
                | '〉'
                | '、'
                | '，'
                | '。'
                | '：'
                | '；'
                | '！'
                | '？'
                | '“'
                | '”'
                | '‘'
                | '’'
        )
}

/// A parsed message and the plain text of its blocks, one line break after
/// each, which a selection across the blocks indexes into.
#[derive(Clone)]
pub struct Document {
    nodes: Rc<[Node]>,
    pub text: SharedString,
}

impl Document {
    pub fn new(source: &str) -> Self {
        let (nodes, text) = build(source, true);
        Self {
            nodes: nodes.into(),
            text: text.into(),
        }
    }

    pub fn new_streaming(source: &str) -> Self {
        let closed = close_incomplete_markdown(source);
        Self::new(closed.as_ref())
    }
}

/// Parses standalone Markdown (e.g. Inspector `.md` file preview) without
/// chat-specific file-ref pill rewriting.
pub fn parse(source: &str) -> Vec<Node> {
    build(source, false).0
}

fn build(source: &str, file_refs: bool) -> (Vec<Node>, String) {
    let mut builder = Builder {
        stack: vec![Frame::Root(Vec::new())],
        file_refs,
        ..Builder::default()
    };
    for event in Parser::new_ext(source, PARSER_OPTIONS) {
        builder.event(event);
    }
    builder.finish()
}

/// Sets `local` on every standalone image that `resolve` finds a picture for.
pub fn resolve_images(nodes: &mut [Node], resolve: &mut impl FnMut(&str) -> Option<PathBuf>) {
    for node in nodes {
        match node {
            Node::Image { source, local, .. } => *local = resolve(source),
            Node::Quote(children) | Node::Alert { children, .. } => {
                resolve_images(children, resolve)
            }
            Node::List { items, .. } => {
                for item in items {
                    resolve_images(&mut item.children, resolve);
                }
            }
            _ => {}
        }
    }
}

enum Frame {
    Root(Vec<Node>),
    Quote(Option<AlertKind>, Vec<Node>),
    List(Option<u64>, Vec<Item>),
    Item(Item),
}

enum Open {
    Paragraph { tight: bool },
    Heading(u8),
    Code(Option<String>),
}

struct LinkFrame {
    start: usize,
    dest: SharedString,
    local_file: Option<(SharedString, &'static str)>,
    icon_emitted: bool,
}

#[derive(Default)]
struct Builder {
    stack: Vec<Frame>,
    inline: Inline,
    open: Option<Open>,
    bold: usize,
    italic: usize,
    strike: usize,
    links: Vec<LinkFrame>,
    text: String,
    table: Option<(Vec<Vec<Inline>>, bool)>,
    image: Option<ImageCandidate>,
    file_refs: bool,
}

impl Builder {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.push_text(&text, false),
            Event::Code(text) => self.push_code_span(&text),
            Event::InlineMath(text) => self.push_text(&text, true),
            Event::DisplayMath(text) => {
                if !self.inline.text.is_empty() {
                    self.flush();
                } else {
                    self.open = None;
                }
                let math = text.trim().to_string();
                if !math.is_empty() {
                    self.push_node(Node::Math(math));
                }
            }
            Event::Html(text) | Event::InlineHtml(text) => self.push_text(&text, false),
            Event::FootnoteReference(name) => self.push_text(&format!("[{name}]"), false),
            // Like Zed's agent panel: a single newline in an answer is a line break.
            Event::SoftBreak | Event::HardBreak => self.push_text("\n", false),
            Event::Rule => {
                self.flush();
                self.push_node(Node::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item(item)) = self.stack.last_mut() {
                    item.task = Some(checked);
                }
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                self.flush();
                self.image = None;
                self.open = Some(Open::Paragraph { tight: false });
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.open = Some(Open::Heading(heading_level(level)));
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(str::to_string)
                        .filter(|language| !language.is_empty()),
                    CodeBlockKind::Indented => None,
                };
                self.open = Some(Open::Code(language));
            }
            Tag::HtmlBlock => {
                self.flush();
                self.open = Some(Open::Code(None));
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.stack.push(Frame::Quote(None, Vec::new()));
            }
            Tag::List(start) => {
                self.flush();
                self.stack.push(Frame::List(start, Vec::new()));
            }
            Tag::Item => {
                self.flush();
                self.stack.push(Frame::Item(Item::default()));
            }
            Tag::Table(_) => {
                self.flush();
                self.table = Some((Vec::new(), false));
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some((rows, _)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            Tag::TableCell => self.inline = Inline::default(),
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                let dest: SharedString = dest_url.to_string().into();
                let local_file = self
                    .file_refs
                    .then(|| resolve_local_file_link(dest.as_ref()))
                    .flatten();
                self.links.push(LinkFrame {
                    start: self.inline.text.len(),
                    dest,
                    local_file,
                    icon_emitted: false,
                });
            }
            Tag::Image { dest_url, .. } => {
                if matches!(self.open, Some(Open::Paragraph { .. }))
                    && self.inline.text.is_empty()
                    && self.inline.spans.is_empty()
                    && self.image.is_none()
                    && self.links.is_empty()
                    && self.bold == 0
                    && self.italic == 0
                    && self.strike == 0
                {
                    self.image = Some(ImageCandidate {
                        path: dest_url.to_string(),
                        alt: String::new(),
                        closed: false,
                    });
                }
                self.links.push(LinkFrame {
                    start: self.inline.text.len(),
                    dest: dest_url.to_string().into(),
                    local_file: None,
                    icon_emitted: false,
                });
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::HtmlBlock => {
                self.flush()
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                if let Some(Frame::Quote(alert, children)) = self.stack.pop() {
                    match alert {
                        Some(kind) => self.push_node(Node::Alert { kind, children }),
                        None => self.push_node(Node::Quote(children)),
                    }
                }
            }
            TagEnd::List(_) => {
                self.flush();
                if let Some(Frame::List(start, items)) = self.stack.pop() {
                    self.push_node(Node::List { start, items });
                }
            }
            TagEnd::Item => {
                self.flush();
                if let Some(Frame::Item(item)) = self.stack.pop()
                    && let Some(Frame::List(_, items)) = self.stack.last_mut()
                {
                    items.push(item);
                }
            }
            TagEnd::TableHead => {
                if let Some((_, header)) = &mut self.table {
                    *header = true;
                }
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some((rows, _)) = &mut self.table
                    && let Some(row) = rows.last_mut()
                {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                if let Some((rows, header)) = self.table.take() {
                    self.push_node(Node::Table { rows, header });
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => {
                if let Some(image) = self.image.as_mut()
                    && !image.closed
                {
                    image.alt = self.inline.text.clone();
                    image.closed = true;
                }
                self.links.pop();
            }
            _ => {}
        }
    }

    fn push_styled_slice(&mut self, text: &str, style: SpanStyle) {
        let start = self.inline.text.len();
        self.inline.text.push_str(text);
        let end = self.inline.text.len();
        if style == SpanStyle::default() {
            return;
        }
        match self.inline.spans.last_mut() {
            Some((range, last))
                if range.end == start
                    && *last == style
                    && style.file_icon.is_none() =>
            {
                range.end = end;
            }
            _ => self.inline.spans.push((start..end, style)),
        }
    }

    fn push_code_span(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.image.as_ref().is_some_and(|image| image.closed) {
            self.image = None;
        }
        if self.open.is_none() && self.table.is_none() {
            self.open = Some(Open::Paragraph { tight: true });
        }
        if matches!(self.open, Some(Open::Code(_))) {
            self.push_styled_slice(text, SpanStyle::default());
            return;
        }
        if let Some(frame) = self.links.last_mut() {
            if let Some((target, stem)) = frame.local_file.clone() {
                let emit_icon = !frame.icon_emitted;
                frame.icon_emitted = true;
                let style = SpanStyle {
                    bold: self.bold > 0,
                    italic: self.italic > 0,
                    code: true,
                    strike: self.strike > 0,
                    color: None,
                    background: None,
                    link: None,
                    mention: Some(target),
                    file_icon: emit_icon.then_some(stem),
                };
                if emit_icon {
                    let mut buf = String::with_capacity(INLINE_ICON_SPACER.len() + text.len());
                    buf.push_str(INLINE_ICON_SPACER);
                    buf.push_str(text);
                    self.push_styled_slice(&buf, style);
                } else {
                    self.push_styled_slice(text, style);
                }
                return;
            }
            let link = Some((frame.start, frame.dest.clone()));
            let style = SpanStyle {
                bold: self.bold > 0,
                italic: self.italic > 0,
                code: true,
                strike: self.strike > 0,
                color: None,
                background: None,
                link,
                mention: None,
                file_icon: None,
            };
            self.push_styled_slice(text, style);
            return;
        }
        if self.file_refs && looks_like_file_ref(text) {
            let trimmed = text.trim();
            let stem = file_icon::icon_name_for_path(trimmed);
            let style = SpanStyle {
                bold: self.bold > 0,
                italic: self.italic > 0,
                code: true,
                strike: self.strike > 0,
                color: None,
                background: None,
                link: None,
                mention: Some(SharedString::from(trimmed.to_string())),
                file_icon: Some(stem),
            };
            let mut buf = String::with_capacity(INLINE_ICON_SPACER.len() + text.len());
            buf.push_str(INLINE_ICON_SPACER);
            buf.push_str(text);
            self.push_styled_slice(&buf, style);
            return;
        }
        let style = SpanStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            code: true,
            strike: self.strike > 0,
            color: None,
            background: None,
            link: None,
            mention: None,
            file_icon: None,
        };
        self.push_styled_slice(text, style);
    }

    fn push_text(&mut self, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        if self.image.as_ref().is_some_and(|image| image.closed) {
            self.image = None;
        }
        if self.open.is_none() && self.table.is_none() {
            // Tight list items have text without a paragraph around it.
            self.open = Some(Open::Paragraph { tight: true });
        }
        if matches!(self.open, Some(Open::Code(_))) {
            self.push_styled_slice(text, SpanStyle::default());
            return;
        }
        if let Some(frame) = self.links.last_mut() {
            if let Some((target, stem)) = frame.local_file.clone() {
                let emit_icon = !frame.icon_emitted;
                frame.icon_emitted = true;
                let style = SpanStyle {
                    bold: self.bold > 0,
                    italic: self.italic > 0,
                    code: true,
                    strike: self.strike > 0,
                    color: None,
                    background: None,
                    link: None,
                    mention: Some(target),
                    file_icon: emit_icon.then_some(stem),
                };
                if emit_icon {
                    let mut buf = String::with_capacity(INLINE_ICON_SPACER.len() + text.len());
                    buf.push_str(INLINE_ICON_SPACER);
                    buf.push_str(text);
                    self.push_styled_slice(&buf, style);
                } else {
                    self.push_styled_slice(text, style);
                }
                return;
            }
            let link = Some((frame.start, frame.dest.clone()));
            let style = SpanStyle {
                bold: self.bold > 0,
                italic: self.italic > 0,
                code,
                strike: self.strike > 0,
                color: None,
                background: None,
                link,
                mention: None,
                file_icon: None,
            };
            self.push_styled_slice(text, style);
            return;
        }

        if self.file_refs && !code {
            let refs = find_inline_file_refs_in_prose(text);
            if !refs.is_empty() {
                let base_style = SpanStyle {
                    bold: self.bold > 0,
                    italic: self.italic > 0,
                    code: false,
                    strike: self.strike > 0,
                    color: None,
                    background: None,
                    link: None,
                    mention: None,
                    file_icon: None,
                };
                let mut cursor = 0;
                for (range, target, stem) in refs {
                    if range.start > cursor {
                        self.push_styled_slice(&text[cursor..range.start], base_style.clone());
                    }
                    let token = &text[range.clone()];
                    let pill_style = SpanStyle {
                        bold: self.bold > 0,
                        italic: self.italic > 0,
                        code: true,
                        strike: self.strike > 0,
                        color: None,
                        background: None,
                        link: None,
                        mention: Some(target.into()),
                        file_icon: Some(stem),
                    };
                    let mut buf = String::with_capacity(INLINE_ICON_SPACER.len() + token.len());
                    buf.push_str(INLINE_ICON_SPACER);
                    buf.push_str(token);
                    self.push_styled_slice(&buf, pill_style);
                    cursor = range.end;
                }
                if cursor < text.len() {
                    self.push_styled_slice(&text[cursor..], base_style);
                }
                return;
            }
        }

        let style = SpanStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            code,
            strike: self.strike > 0,
            color: None,
            background: None,
            link: None,
            mention: None,
            file_icon: None,
        };
        self.push_styled_slice(text, style);
    }

    /// Ends the open text block, if any.
    fn flush(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let mut inline = std::mem::take(&mut self.inline);
        let image = self.image.take();
        // Detect GitHub Alert markers (`> [!NOTE]`) on the opening paragraph of a blockquote.
        if matches!(open, Open::Paragraph { .. })
            && let Some(Frame::Quote(alert @ None, children)) = self.stack.last_mut()
            && children.is_empty()
        {
            let first_line_end = inline.text.find('\n').unwrap_or(inline.text.len());
            if let Some(kind) = AlertKind::parse_marker(&inline.text[..first_line_end]) {
                *alert = Some(kind);
                let cut = if first_line_end < inline.text.len() {
                    first_line_end + 1
                } else {
                    inline.text.len()
                };
                inline.text.drain(..cut);
                inline.spans = inline
                    .spans
                    .into_iter()
                    .filter_map(|(r, s)| {
                        let start = r.start.saturating_sub(cut);
                        let end = r.end.saturating_sub(cut);
                        (start < end).then_some((start..end, s))
                    })
                    .collect();
                if inline.text.trim().is_empty() {
                    return;
                }
            }
        }
        let node = match open {
            Open::Paragraph { tight } => match image {
                Some(image) if image.closed && inline.text == image.alt => Node::Image {
                    inline,
                    source: image.path,
                    local: None,
                },
                _ => Node::Paragraph { inline, tight },
            },
            Open::Heading(level) => Node::Heading { level, inline },
            Open::Code(language) => Node::Code {
                language,
                text: inline.text.trim_end_matches('\n').to_string(),
            },
        };
        self.push_node(node);
    }

    fn push_node(&mut self, node: Node) {
        // One separator per selectable element, in the order it will render.
        match &node {
            Node::Paragraph { inline, .. }
            | Node::Heading { inline, .. }
            | Node::Image { inline, .. } => {
                self.text.push_str(&inline.text);
                self.text.push('\n');
            }
            Node::Code { text, .. } | Node::Math(text) => {
                self.text.push_str(text);
                self.text.push('\n');
            }
            Node::Table { rows, .. } => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
                for row in rows {
                    for column in 0..columns {
                        if let Some(cell) = row.get(column) {
                            self.text.push_str(&cell.text);
                        }
                        self.text.push('\n');
                    }
                }
            }
            Node::Rule | Node::Quote(_) | Node::Alert { .. } | Node::List { .. } => {}
        }
        match self.stack.last_mut() {
            Some(Frame::Root(children) | Frame::Quote(_, children)) => children.push(node),
            Some(Frame::Item(item)) => item.children.push(node),
            // Lists hold items only; anything else is malformed and dropped.
            Some(Frame::List(..)) | None => {}
        }
    }

    /// Closes whatever is still open: a streaming answer often ends mid-block.
    fn finish(mut self) -> (Vec<Node>, String) {
        self.flush();
        if let Some((rows, header)) = self.table.take() {
            self.push_node(Node::Table { rows, header });
        }
        while self.stack.len() > 1 {
            match self.stack.pop() {
                Some(Frame::Quote(alert, children)) => match alert {
                    Some(kind) => self.push_node(Node::Alert { kind, children }),
                    None => self.push_node(Node::Quote(children)),
                },
                Some(Frame::List(start, items)) => self.push_node(Node::List { start, items }),
                Some(Frame::Item(item)) => {
                    if let Some(Frame::List(_, items)) = self.stack.last_mut() {
                        items.push(item);
                    }
                }
                _ => {}
            }
        }
        let nodes = match self.stack.pop() {
            Some(Frame::Root(children)) => children,
            _ => Vec::new(),
        };
        (nodes, self.text)
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

// Spacing tuned for calm editorial reading (aligned with Pie's transcript markdown).
const PARAGRAPH_SPACING: f32 = 10.;

/// Renders parsed markdown. `key` must be unique and stable per message: it
/// identifies text blocks for selection and element ids.
pub fn render(
    key: &str,
    document: Document,
    selection: &Entity<TextSelection>,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let Document { nodes, text } = document;
    let group = Rc::new(SelectionGroup::new(key, text));
    let renderer = Renderer::new(selection, Some(group.clone()), cx);
    let last = nodes.len().saturating_sub(1);
    let body = v_flex()
        .w_full()
        .text_size(px(renderer.sizes.body))
        .line_height(px(renderer.sizes.body_line))
        .children(nodes.iter().enumerate().map(|(index, node)| {
            // The message row has its own spacing: drop the outer margins.
            let edge = Edges {
                first: index == 0,
                last: index == last,
            };
            renderer.node(&format!("{key}:{index}"), node, edge, window)
        }));
    let selection = selection.clone();
    let state = selection.read(cx);
    let menu = state.markdown_menu().and_then(|position| {
        let range = state.markdown_range(&group)?;
        let colors = &cx.theme().colors;
        let dismiss = selection.clone();
        let copy = selection.clone();
        // Looks like the other context menus in the app.
        let item = h_flex()
            .id("copy-markdown")
            .h(ui_px(28., cx))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|style| style.bg(colors.element_hover))
            .child(
                Icon::new(IconName::Copy)
                    .size(IconSize::XSmall)
                    .color(Color::Default),
            )
            .child(Label::new(t!("chat-copy-as-markdown")).size(LabelSize::Small))
            .on_click(move |_, _, cx| {
                if let Some(markdown) = clipboard::selected_markdown(&nodes, range.clone()) {
                    crate::platform::write_clipboard(cx, markdown);
                }
                copy.update(cx, |selection, cx| {
                    selection.dismiss_markdown_menu(cx);
                });
            });
        Some(
            deferred(
                anchored().position(position).child(
                    v_flex()
                        .id("markdown-selection-menu")
                        .p(px(4.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.elevated_surface_background)
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down_out(move |_, _, cx| {
                            dismiss.update(cx, |selection, cx| {
                                selection.dismiss_markdown_menu(cx);
                            });
                        })
                        .child(item),
                ),
            )
            .with_priority(1),
        )
    });
    body.on_mouse_down(MouseButton::Right, move |event, _, cx| {
        if let Some(range) = selection.read(cx).markdown_range(&group)
            && let Some(offset) = group.offset_for_position(event.position)
            && (range.start..=range.end).contains(&offset)
        {
            selection.update(cx, |selection, cx| {
                selection.show_markdown_menu(event.position, cx)
            });
            cx.stop_propagation();
        }
    })
    .children(menu)
    .into_any_element()
}

/// Renders reasoning (`Thought`) Markdown in calm, compact muted typography
/// while preserving clickable inline file-icon pills and drag-selection.
pub fn render_thought(
    key: &str,
    document: Document,
    selection: &Entity<TextSelection>,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let Document { nodes, text } = document;
    let group = Rc::new(SelectionGroup::new(key, text));
    let renderer = Renderer::new_thought(selection, Some(group), cx);
    let last = nodes.len().saturating_sub(1);
    v_flex()
        .w_full()
        .text_size(px(renderer.sizes.body))
        .line_height(px(renderer.sizes.body_line))
        .text_color(cx.theme().colors.text_placeholder)
        .children(nodes.iter().enumerate().map(|(index, node)| {
            let edge = Edges {
                first: index == 0,
                last: index == last,
            };
            renderer.node(&format!("{key}:{index}"), node, edge, window)
        }))
        .into_any_element()
}

/// Renders `nodes[index]` alone, as a row of a virtualized document, with the
/// same element ids and margins it has in [`render`].
pub fn render_node(
    key: &str,
    nodes: &[Node],
    index: usize,
    selection: &Entity<TextSelection>,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let Some(node) = nodes.get(index) else {
        return div().into_any_element();
    };
    // A row of a virtualized document: selection stays within one block.
    let renderer = Renderer::new(selection, None, cx);
    let edge = Edges {
        first: index == 0,
        last: index + 1 == nodes.len(),
    };
    div()
        .w_full()
        .text_size(px(renderer.sizes.body))
        .line_height(px(renderer.sizes.body_line))
        .child(renderer.node(&format!("{key}:{index}"), node, edge, window))
        .into_any_element()
}

#[derive(Clone, Copy, Default)]
struct Edges {
    first: bool,
    last: bool,
}

/// Font sizes and line heights of rendered markdown, in pixels: the "Message
/// size" and "Code size" settings and nothing else. The interface scale
/// (`ui_font_scale`) has no part in them, so the text is given to
/// `SelectableText` as exact sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TextSizes {
    body: f32,
    body_line: f32,
    code: f32,
    code_line: f32,
}

impl TextSizes {
    fn new(settings: &Settings) -> Self {
        Self {
            body: settings.agent_font_size,
            body_line: settings.agent_line_height(),
            code: settings.buffer_font_size,
            code_line: settings.buffer_line_height(),
        }
    }

    /// Font size and line height of a heading of `level` 1 to 6, with clear
    /// editorial hierarchy across H1–H3 and calm body-scale subheadings.
    fn heading(&self, level: u8) -> (f32, f32) {
        let factor = [1.30, 1.16, 1.06, 1., 0.95, 0.9][usize::from(level.max(1) - 1).min(5)];
        let size = self.body * factor;
        (size, self.body_line.max((size * 1.35).round()))
    }

    /// Slightly calmer table cell text size matching Pie's `--notice-size`.
    fn table_cell(&self) -> (f32, f32) {
        let size = (self.body - 1.).max(11.5);
        (size, (size * 1.48).round())
    }
}

struct Renderer<'a> {
    selection: &'a Entity<TextSelection>,
    /// Lets a selection span the blocks of one message.
    group: Option<Rc<SelectionGroup>>,
    cx: &'a App,
    sizes: TextSizes,
    code_font: SharedString,
    thought: bool,
}

impl<'a> Renderer<'a> {
    fn new(
        selection: &'a Entity<TextSelection>,
        group: Option<Rc<SelectionGroup>>,
        cx: &'a App,
    ) -> Self {
        let settings = Settings::get(cx);
        Self {
            selection,
            group,
            cx,
            sizes: TextSizes::new(settings),
            code_font: settings.buffer_font_family.clone(),
            thought: false,
        }
    }

    fn new_thought(
        selection: &'a Entity<TextSelection>,
        group: Option<Rc<SelectionGroup>>,
        cx: &'a App,
    ) -> Self {
        let settings = Settings::get(cx);
        let body = (settings.agent_font_size - 1.5).max(11.5);
        let body_line = (body * 1.48).round();
        let code = (body - 0.5).max(10.5);
        let code_line = (code * 1.45).round();
        Self {
            selection,
            group,
            cx,
            sizes: TextSizes {
                body,
                body_line,
                code,
                code_line,
            },
            code_font: settings.buffer_font_family.clone(),
            thought: true,
        }
    }
}

impl Renderer<'_> {
    fn text(&self, key: String, inline: &Inline) -> SelectableText {
        let mut el = SelectableText::new(key, inline.text.clone(), self.selection)
            .spans(inline.spans.clone())
            .text_size(px(self.sizes.body), px(self.sizes.body_line));
        if self.thought {
            el = el.color(Color::Placeholder);
        }
        el
    }

    fn in_group(&self, text: SelectableText) -> SelectableText {
        match &self.group {
            Some(group) => text.in_group(group),
            None => text,
        }
    }

    fn children(&self, key: &str, nodes: &[Node], window: &mut Window) -> Vec<AnyElement> {
        nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                self.node(&format!("{key}.{index}"), node, Edges::default(), window)
            })
            .collect()
    }

    fn node(&self, key: &str, node: &Node, edges: Edges, window: &mut Window) -> AnyElement {
        let colors = &self.cx.theme().colors;
        let top = |margin: f32| if edges.first { px(0.) } else { px(margin) };
        let bottom = |margin: f32| if edges.last { px(0.) } else { px(margin) };
        let paragraph_gap = if self.thought { 4. } else { PARAGRAPH_SPACING };
        match node {
            Node::Paragraph { inline, tight } => div()
                .when(!tight, |this| this.mb(bottom(paragraph_gap)))
                .child(self.in_group(self.text(key.to_string(), inline)))
                .into_any_element(),
            Node::Heading { level, inline } => {
                let (size, line_height) = self.sizes.heading(*level);
                let (mt, mb, weight) = match *level {
                    1 => (14., 6., FontWeight::BOLD),
                    2 => (14., 6., FontWeight::SEMIBOLD),
                    _ => (10., 4., FontWeight::SEMIBOLD),
                };
                div()
                    .mt(top(mt))
                    .mb(bottom(mb))
                    .text_color(colors.markdown.heading)
                    .child(
                        self.in_group(self.text(key.to_string(), inline))
                            .weight(weight)
                            .text_size(px(size), px(line_height)),
                    )
                    .into_any_element()
            }
            Node::Code { language, text } => self.code_block(key, text, language.as_deref(), edges),
            Node::Math(text) => self.math_block(key, text, edges),
            Node::Rule => div()
                .mt(top(14.))
                .mb(bottom(14.))
                .h(px(1.))
                .bg(colors.markdown.hr)
                .into_any_element(),
            Node::Quote(children) => div()
                .pl(px(12.))
                .py(px(2.))
                .mt(top(8.))
                .mb(bottom(PARAGRAPH_SPACING))
                .border_l(px(2.5))
                .border_color(colors.markdown.quote_border)
                .text_color(colors.markdown.quote)
                .children(self.children(key, children, window))
                .into_any_element(),
            Node::Alert { kind, children } => self.alert_block(key, *kind, children, edges, window),
            Node::List { start, items } => {
                let last_item = items.len().saturating_sub(1);
                div()
                    .pl(px(6.))
                    .mb(bottom(PARAGRAPH_SPACING))
                    .children(items.iter().enumerate().map(|(index, item)| {
                        let item_key = format!("{key}.{index}");
                        let bullet = match (item.task, start) {
                            (Some(checked), _) => self.checkbox(checked),
                            (None, Some(start)) => div()
                                .text_color(colors.markdown.list_bullet)
                                .child(format!("{}.", start + index as u64))
                                .into_any_element(),
                            (None, None) => div()
                                .text_color(colors.markdown.list_bullet)
                                .child("•")
                                .into_any_element(),
                        };
                        h_flex()
                            .items_start()
                            .gap(px(8.))
                            .when(index < last_item, |this| this.mb(px(4.)))
                            .child(bullet)
                            .child(div().flex_1().min_w(px(0.)).children(self.children(
                                &item_key,
                                &item.children,
                                window,
                            )))
                    }))
                    .into_any_element()
            }
            Node::Table { rows, header } => self.table(key, rows, *header, edges, window),
            Node::Image { inline, local, .. } => match local {
                Some(local) => div()
                    .mt(top(PARAGRAPH_SPACING))
                    .mb(bottom(PARAGRAPH_SPACING))
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        gpui::img(local.clone())
                            .max_w_full()
                            .max_h(px(480.))
                            .object_fit(gpui::ObjectFit::Contain)
                            .rounded(px(6.)),
                    )
                    .into_any_element(),
                // Not a picture shown here: the alt text links to it, as in
                // answers.
                None => div()
                    .mb(bottom(PARAGRAPH_SPACING))
                    .child(self.in_group(self.text(key.to_string(), inline)))
                    .into_any_element(),
            },
        }
    }

    fn alert_block(
        &self,
        key: &str,
        kind: AlertKind,
        children: &[Node],
        edges: Edges,
        window: &mut Window,
    ) -> AnyElement {
        let colors = &self.cx.theme().colors;
        let dark = self.cx.theme().is_dark();
        let (tint, bg) = match kind {
            AlertKind::Note => (colors.info, colors.info.opacity(0.08)),
            AlertKind::Tip => (
                colors.success,
                colors.success.opacity(if dark { 0.15 } else { 0.11 }),
            ),
            AlertKind::Important => (colors.syntax.property, colors.syntax.property.opacity(0.09)),
            AlertKind::Warning => (colors.warning, colors.warning.opacity(0.10)),
            AlertKind::Caution => (colors.error, colors.error_background),
        };
        v_flex()
            .w_full()
            .mt(if edges.first { px(0.) } else { px(10.) })
            .mb(if edges.last { px(0.) } else { px(10.) })
            .px(px(12.))
            .py(px(8.))
            .gap(px(4.))
            .rounded(px(6.))
            .border_l(px(3.))
            .border_color(tint)
            .bg(bg)
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(
                        gpui::svg()
                            .path(kind.icon().path())
                            .flex_none()
                            .size(ui_px(12., self.cx))
                            .text_color(tint),
                    )
                    .child(
                        div()
                            .text_size(ui_px(12., self.cx))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tint)
                            .child(kind.title()),
                    ),
            )
            .children(self.children(key, children, window))
            .into_any_element()
    }

    fn math_block(&self, key: &str, text: &str, edges: Edges) -> AnyElement {
        let colors = &self.cx.theme().colors;
        v_flex()
            .w_full()
            .items_center()
            .mt(if edges.first { px(0.) } else { px(8.) })
            .mb(if edges.last { px(0.) } else { px(12.) })
            .px(px(14.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.code_block_background)
            .child(
                self.in_group(SelectableText::new(
                    key.to_string(),
                    text.to_string(),
                    self.selection,
                ))
                .text_size(px(self.sizes.code), px(self.sizes.code_line))
                .font_family(self.code_font.clone()),
            )
            .into_any_element()
    }

    /// Code block card with language header bar, horizontal scrolling, and
    /// copy button with brief `Copied` confirmation.
    fn code_block(
        &self,
        key: &str,
        text: &str,
        language: Option<&str>,
        edges: Edges,
    ) -> AnyElement {
        let colors = &self.cx.theme().colors;
        let spans: Vec<(Range<usize>, SpanStyle)> = if crate::highlight::is_diff_language(language)
        {
            crate::highlight::highlight_diff(text, colors)
                .iter()
                .map(|(range, color, background)| {
                    (
                        range.clone(),
                        SpanStyle {
                            color: Some(*color),
                            background: *background,
                            ..SpanStyle::default()
                        },
                    )
                })
                .collect()
        } else {
            crate::highlight::highlight(text, language, &colors.syntax)
                .map(|highlights| {
                    highlights
                        .iter()
                        .map(|(range, color)| {
                            (
                                range.clone(),
                                SpanStyle {
                                    color: Some(*color),
                                    ..SpanStyle::default()
                                },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let code = text.to_string();
        let copy_key: SharedString = format!("{key}:copy").into();
        let copied = self.selection.read(self.cx).is_code_copied(&copy_key);
        let selection_for_copy = self.selection.clone();
        let lang_label = language
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| l.to_ascii_lowercase())
            .unwrap_or_else(|| t!("md-code-label"));
        let is_mermaid = language.is_some_and(|l| l.eq_ignore_ascii_case("mermaid"));

        let mut scroller = div()
            .id(ElementId::Name(format!("{key}:scroll").into()))
            .flex()
            .overflow_x_scroll()
            .px(px(12.))
            .py(px(10.))
            .child(
                self.in_group(SelectableText::new(
                    key.to_string(),
                    text.to_string(),
                    self.selection,
                ))
                .spans(spans)
                .text_size(px(self.sizes.code), px(self.sizes.code_line))
                .font_family(self.code_font.clone())
                .no_wrap(),
            );
        // Vertical wheel scrolling must keep moving the transcript.
        scroller.style().restrict_scroll_to_axis = Some(true);

        v_flex()
            .w_full()
            .mt(if edges.first { px(0.) } else { px(10.) })
            .mb(if edges.last { px(0.) } else { px(10.) })
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.code_block_background)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(28., self.cx))
                    .px(px(12.))
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .bg(colors.markdown.code_header_bg)
                    .when(is_mermaid, |this| {
                        this.child(
                            Icon::new(IconName::Sparkle)
                                .size(IconSize::XSmall)
                                .color(Color::Accent),
                        )
                    })
                    .child(
                        Label::new(lang_label)
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder)
                            .monospace(),
                    )
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .id(ElementId::Name(copy_key.clone()))
                            .gap(px(4.))
                            .h(ui_px(20., self.cx))
                            .px(px(6.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.ghost_element_hover))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(move |_, _, cx| {
                                crate::platform::write_clipboard(cx, code.clone());
                                let key_mark = copy_key.clone();
                                selection_for_copy.update(cx, |sel, cx| {
                                    sel.mark_code_copied(key_mark, cx);
                                });
                            })
                            .child(
                                Icon::new(if copied {
                                    IconName::Check
                                } else {
                                    IconName::Copy
                                })
                                .size(IconSize::XSmall)
                                .color(if copied {
                                    Color::Success
                                } else {
                                    Color::Muted
                                }),
                            )
                            .child(
                                Label::new(if copied {
                                    t!("md-copied")
                                } else {
                                    t!("ctx-copy")
                                })
                                .size(LabelSize::XSmall)
                                .color(if copied {
                                    Color::Success
                                } else {
                                    Color::Muted
                                }),
                            ),
                    ),
            )
            .child(scroller)
            .into_any_element()
    }

    /// Pie-style task list checkbox: 14 px rounded box, accent-filled with a
    /// crisp white check when checked.
    fn checkbox(&self, checked: bool) -> AnyElement {
        let colors = &self.cx.theme().colors;
        div()
            .h(px(self.sizes.body_line))
            .flex()
            .items_center()
            .child(
                div()
                    .size(px(14.))
                    .m(px(2.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.5))
                    .border_1()
                    .border_color(if checked { colors.info } else { colors.border })
                    .when(checked, |this| {
                        this.bg(colors.info).child(
                            gpui::svg()
                                .path(IconName::Check.path())
                                .flex_none()
                                .size(px(10.))
                                .text_color(gpui::white()),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Pie-style GFM table: 9px rounded card, subtle tinted header, horizontal
    /// row dividers only (no vertical gridlines), generous cell padding, and
    /// full-width layout with graceful horizontal scrolling for wide tables.
    fn table(
        &self,
        key: &str,
        rows: &[Vec<Inline>],
        header: bool,
        edges: Edges,
        window: &mut Window,
    ) -> AnyElement {
        let colors = &self.cx.theme().colors;
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let (cell_size, cell_line) = self.sizes.table_cell();
        let cell_text = |row_index: usize, column: usize, cell: &Inline| {
            self.text(format!("{key}.{row_index}.{column}"), cell)
                .text_size(px(cell_size), px(cell_line))
                .wrap_when_wider()
                .when(header && row_index == 0, |this| {
                    this.weight(FontWeight::SEMIBOLD)
                })
        };
        // Per column: the width of its widest cell, and its longest word.
        let mut natural = vec![px(0.); columns];
        let mut longest_word = vec![""; columns];
        for (row_index, row) in rows.iter().enumerate() {
            for (column, cell) in row.iter().enumerate() {
                natural[column] = natural[column]
                    .max(cell_text(row_index, column, cell).natural_width(window, self.cx));
                for word in cell.text.split_whitespace() {
                    if word.len() > longest_word[column].len() {
                        longest_word[column] = word;
                    }
                }
            }
        }
        // Horizontal padding plus a small rounding margin so fitting cells stay unwrapped.
        let chrome = px(CELL_PADDING * 2. + 2.);
        let widths: Vec<(Pixels, Pixels)> = (0..columns)
            .map(|column| {
                let word = text_width(longest_word[column], None, cell_size, window).max(
                    text_width(
                        longest_word[column],
                        Some(&self.code_font),
                        cell_size,
                        window,
                    ),
                );
                let natural = natural[column].ceil();
                (
                    natural + chrome,
                    narrowest_column(natural, word, cell_size) + chrome,
                )
            })
            .collect();
        let narrowest_table = widths
            .iter()
            .fold(px(2.), |limit, (_, narrowest)| limit + *narrowest);
        let outer_border = colors.border;
        let row_border = colors.border_variant;
        let header_background = colors.markdown.code_header_bg;

        let table = v_flex()
            .flex_1()
            .min_w(narrowest_table)
            .border_1()
            .border_color(outer_border)
            .rounded(px(9.))
            .bg(colors.editor_background)
            .overflow_hidden()
            .children(rows.iter().enumerate().map(|(row_index, row)| {
                let is_header = header && row_index == 0;
                let mut row_element = h_flex().w_full();
                row_element.style().align_items = Some(gpui::AlignItems::Stretch);
                row_element
                    .when(is_header, |this| this.bg(header_background))
                    .when(row_index > 0, |this| {
                        this.border_t_1().border_color(row_border)
                    })
                    .children((0..columns).map(|column| {
                        let cell = row.get(column).cloned().unwrap_or_default();
                        let (natural, narrowest) = widths[column];
                        v_flex()
                            .flex_1()
                            .flex_basis(natural)
                            .min_w(narrowest)
                            .px(px(CELL_PADDING))
                            .py(px(CELL_PADDING_Y))
                            .child(self.in_group(cell_text(row_index, column, &cell)))
                    }))
            }));

        div()
            .mt(if edges.first { px(0.) } else { px(10.) })
            .mb(if edges.last { px(0.) } else { px(10.) })
            .child(HorizontalScroll::new(
                ElementId::Name(format!("{key}:table").into()),
                table,
                colors.text.opacity(0.3),
            ))
            .into_any_element()
    }
}

const CELL_PADDING: f32 = 11.;
const CELL_PADDING_Y: f32 = 7.;

/// How narrow a table column may get before the table scrolls instead: its
/// longest word still fits, within limits that keep a column readable and a
/// long path or URL from holding the whole table wide.
fn narrowest_column(natural: Pixels, longest_word: Pixels, font_size: f32) -> Pixels {
    let floor = px(font_size * 5.);
    let cap = px(font_size * 16.);
    natural.min(longest_word.min(cap).max(floor))
}

/// A box that scrolls its content sideways and shows a thumb under it while
/// the content is wider than the box, so cut-off content is never a guess.
struct HorizontalScroll {
    id: ElementId,
    content: Option<AnyElement>,
    thumb: Hsla,
}

impl HorizontalScroll {
    fn new(id: ElementId, content: impl IntoElement, thumb: Hsla) -> Self {
        Self {
            id,
            content: Some(content.into_any_element()),
            thumb,
        }
    }
}

impl Element for HorizontalScroll {
    type RequestLayoutState = (AnyElement, ScrollHandle);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let handle = match id {
            Some(id) => window.with_element_state::<ScrollHandle, _>(id, |handle, _| {
                let handle = handle.unwrap_or_default();
                (handle.clone(), handle)
            }),
            None => ScrollHandle::new(),
        };
        let mut scroller = div()
            .id("scroller")
            .w_full()
            .flex()
            .overflow_x_scroll()
            .track_scroll(&handle)
            .children(self.content.take());
        // Vertical wheel scrolling must keep moving the transcript.
        scroller.style().restrict_scroll_to_axis = Some(true);
        let mut scroller = scroller.into_any_element();
        let layout_id = scroller.request_layout(window, cx);
        (layout_id, (scroller, handle))
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        (scroller, _): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        scroller.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (scroller, handle): &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        scroller.paint(window, cx);
        let hidden = handle.max_offset().x;
        if hidden < px(1.) {
            return;
        }
        // In the gap under the box, which every caller leaves.
        let visible = bounds.size.width;
        let thumb = (visible * (visible / (visible + hidden))).max(px(24.));
        let progress = (-handle.offset().x / hidden).clamp(0., 1.);
        window.paint_quad(
            gpui::fill(
                Bounds::new(
                    gpui::point(
                        bounds.left() + (visible - thumb) * progress,
                        bounds.bottom() + px(2.),
                    ),
                    gpui::size(thumb, px(3.)),
                ),
                self.thumb,
            )
            .corner_radii(px(1.5)),
        );
    }
}

/// Unwrapped width of the widest line of `text` in semibold, in the body
/// font or in `family`.
fn text_width(text: &str, family: Option<&SharedString>, size: f32, window: &mut Window) -> Pixels {
    let mut font = window.text_style().font();
    font.weight = FontWeight::SEMIBOLD;
    if let Some(family) = family {
        font.family = family.clone();
    }
    text.split('\n')
        .map(|line| {
            let run = TextRun {
                len: line.len(),
                font: font.clone(),
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(SharedString::from(line.to_string()), px(size), &[run], None)
                .width
        })
        .fold(px(0.), Pixels::max)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// "Message size" and "Code size" alone decide how big a message is: the
    /// interface scale changes none of its sizes.
    #[test]
    fn message_and_code_sizes_ignore_the_interface_scale() {
        let at = |scale: f32| {
            TextSizes::new(&Settings {
                ui_font_scale: scale,
                agent_font_size: 15.,
                buffer_font_size: 13.,
                ..Settings::default()
            })
        };
        let sizes = at(1.);
        assert_eq!(
            sizes,
            TextSizes {
                body: 15.,
                body_line: 23.,
                code: 13.,
                code_line: 21.,
            }
        );
        for scale in [0.8, 1.2, 2.] {
            assert_eq!(at(scale), sizes);
            for level in 1..=6 {
                assert_eq!(at(scale).heading(level), sizes.heading(level));
            }
        }
        // Headings are sized from the message text.
        assert_eq!(sizes.heading(1), (15. * 1.30, (15. * 1.30 * 1.35_f32).round()));
        assert_eq!(sizes.heading(4), (15., 23.));
    }

    fn text_of(node: &Node) -> &str {
        match node {
            Node::Paragraph { inline, .. } | Node::Heading { inline, .. } => &inline.text,
            Node::Code { text, .. } => text,
            _ => "",
        }
    }

    #[test]
    fn inline_styles_become_spans() {
        let nodes = parse("Use **bold**, *it*, `code` and [a link](https://x.dev).");
        let Node::Paragraph { inline, tight } = &nodes[0] else {
            panic!("expected a paragraph, got {:?}", nodes[0]);
        };
        assert!(!tight);
        assert_eq!(inline.text, "Use bold, it, code and a link.");
        let styled: Vec<&str> = inline
            .spans
            .iter()
            .map(|(range, _)| &inline.text[range.clone()])
            .collect();
        assert_eq!(styled, ["bold", "it", "code", "a link"]);
        assert!(inline.spans[0].1.bold);
        assert!(inline.spans[2].1.code);
        assert_eq!(
            inline.spans[3].1.link.as_ref().map(|(_, url)| url.as_ref()),
            Some("https://x.dev")
        );
    }

    #[test]
    fn document_offsets_follow_rendered_blocks() {
        let doc =
            Document::new("# Title\n\n> - one\n> - two\n\n```rs\ncode\n```\n\n|a|b|\n|-|-|\n|x||");
        assert_eq!(doc.text.as_ref(), "Title\none\ntwo\ncode\na\nb\nx\n\n");
        let doc = Document::new("![A cat](cat.png)\n\nText");
        assert_eq!(doc.text.as_ref(), "A cat\nText\n");
    }

    #[test]
    fn blocks_keep_structure() {
        let source = "# Title\n\nText\nmore.\n\n- one\n- [x] two\n  1. nested\n\n```rust\nfn main() {}\n```\n\n> quoted\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let nodes = parse(source);
        assert!(matches!(nodes[0], Node::Heading { level: 1, .. }));
        // Soft breaks are line breaks, as in Zed's agent panel.
        assert_eq!(text_of(&nodes[1]), "Text\nmore.");
        let Node::List { start: None, items } = &nodes[2] else {
            panic!("expected a bullet list, got {:?}", nodes[2]);
        };
        assert_eq!(items.len(), 2);
        assert!(matches!(
            &items[0].children[0],
            Node::Paragraph { tight: true, .. }
        ));
        assert_eq!(items[1].task, Some(true));
        assert!(matches!(
            &items[1].children[1],
            Node::List { start: Some(1), .. }
        ));
        assert_eq!(text_of(&nodes[3]), "fn main() {}");
        assert!(matches!(&nodes[4], Node::Quote(children) if text_of(&children[0]) == "quoted"));
        assert_eq!(nodes[5], Node::Rule);
        let Node::Table { rows, header } = &nodes[6] else {
            panic!("expected a table, got {:?}", nodes[6]);
        };
        assert!(header);
        assert_eq!(rows[1][1].text, "2");
    }

    #[test]
    fn table_columns_keep_their_longest_word_within_limits() {
        // Short content is never squeezed.
        assert_eq!(narrowest_column(px(40.), px(40.), 14.), px(40.));
        // A sentence may wrap down to its longest word, but not below 5 em.
        assert_eq!(narrowest_column(px(900.), px(120.), 14.), px(120.));
        assert_eq!(narrowest_column(px(900.), px(20.), 14.), px(70.));
        // A long URL does not hold its column wide.
        assert_eq!(narrowest_column(px(900.), px(600.), 14.), px(224.));
    }

    #[test]
    fn standalone_image_is_its_own_node() {
        let mut nodes = parse("![A cat](cat.png)\n\n> ![A dog](dog.png)");
        let Node::Image {
            inline,
            source,
            local,
        } = &nodes[0]
        else {
            panic!("expected an image, got {:?}", nodes[0]);
        };
        assert_eq!(inline.text, "A cat");
        assert_eq!(
            inline.spans[0]
                .1
                .link
                .as_ref()
                .map(|(_, link)| link.as_ref()),
            Some("cat.png")
        );
        assert_eq!(source, "cat.png");
        assert_eq!(*local, None);

        resolve_images(&mut nodes, &mut |source| {
            (source == "dog.png").then(|| PathBuf::from("/pictures/dog.png"))
        });
        assert!(matches!(&nodes[0], Node::Image { local: None, .. }));
        let Node::Quote(children) = &nodes[1] else {
            panic!("expected a quote, got {:?}", nodes[1]);
        };
        assert!(matches!(
            &children[0],
            Node::Image { local: Some(local), .. } if local == Path::new("/pictures/dog.png")
        ));
    }

    #[test]
    fn inline_image_stays_part_of_its_paragraph() {
        let nodes = parse("Look ![A cat](cat.png) here.");
        let Node::Paragraph { inline, .. } = &nodes[0] else {
            panic!("expected a paragraph, got {:?}", nodes[0]);
        };
        assert_eq!(inline.text, "Look A cat here.");
        assert_eq!(inline.spans.len(), 1);
        assert_eq!(
            inline.spans[0]
                .1
                .link
                .as_ref()
                .map(|(_, link)| link.as_ref()),
            Some("cat.png")
        );
        assert_eq!(&inline.text[inline.spans[0].0.clone()], "A cat");
    }

    #[test]
    fn unfinished_streaming_markdown_still_parses() {
        let nodes = parse("Intro\n\n- item\n  ```py\n  print(1)");
        let Node::List { items, .. } = &nodes[1] else {
            panic!("expected a list, got {:?}", nodes[1]);
        };
        assert_eq!(text_of(&items[0].children[1]), "print(1)");
    }

    #[test]
    fn streaming_closer_balances_fences_and_inline_delimiters() {
        assert_eq!(
            close_incomplete_markdown("```rs\nfn main() {").as_ref(),
            "```rs\nfn main() {\n```"
        );
        assert_eq!(
            close_incomplete_markdown("This is **bold and `code").as_ref(),
            "This is **bold and `code`**"
        );
        assert_eq!(
            close_incomplete_markdown("See [docs](https://example.com").as_ref(),
            "See [docs](https://example.com)"
        );
        assert_eq!(
            close_incomplete_markdown("Complete **bold** text.").as_ref(),
            "Complete **bold** text."
        );
    }

    #[test]
    fn parses_github_alerts_math_and_file_refs() {
        let doc =
            Document::new("> [!WARNING]\n> Watch out for `src/chat.rs:42`.\n\n$$a^2 + b^2 = c^2$$");
        match &doc.nodes[0] {
            Node::Alert { kind, children } => {
                assert_eq!(*kind, AlertKind::Warning);
                let Node::Paragraph { inline, .. } = &children[0] else {
                    panic!("expected paragraph in alert");
                };
                assert!(inline
                    .spans
                    .iter()
                    .any(|(_, s)| s.mention.as_ref().map(AsRef::as_ref) == Some("src/chat.rs:42")
                        && s.file_icon == Some("rust")));
            }
            other => panic!("expected Alert, got {other:?}"),
        }
        assert!(matches!(&doc.nodes[1], Node::Math(expr) if expr == "a^2 + b^2 = c^2"));
    }

    #[test]
    fn chat_document_adds_file_icons_to_code_prose_mentions_and_local_links() {
        use crate::selectable::INLINE_ICON_SPACER;
        let doc = Document::new(
            "Check `src/chat.rs:42`, Cargo.toml, @src/ui/icon.rs, [`App.swift`](App.swift), and [Doc.swift](https://example.com) and `console.log`.",
        );
        let Node::Paragraph { inline, .. } = &doc.nodes[0] else {
            panic!("expected paragraph");
        };
        let file_spans: Vec<(&str, &str)> = inline
            .spans
            .iter()
            .filter_map(|(r, s)| s.file_icon.map(|ic| (&inline.text[r.clone()], ic)))
            .collect();
        assert_eq!(file_spans.len(), 4, "got {file_spans:?}");
        assert!(
            file_spans
                .iter()
                .any(|(t, ic)| t.ends_with("src/chat.rs:42") && *ic == "rust")
        );
        assert!(
            file_spans
                .iter()
                .any(|(t, ic)| t.ends_with("Cargo.toml") && *ic == "toml")
        );
        assert!(
            file_spans
                .iter()
                .any(|(t, ic)| t.ends_with("@src/ui/icon.rs") && *ic == "rust")
        );
        // Nested inline code inside local link emits exactly ONE spacer/icon, not two:
        let swift = file_spans
            .iter()
            .find(|(_, ic)| *ic == "swift")
            .expect("expected swift local link");
        assert_eq!(swift.0.matches(INLINE_ICON_SPACER).count(), 1);
        // External link & console.log have no file_icon:
        assert!(
            !inline
                .spans
                .iter()
                .any(|(r, s)| s.file_icon.is_some() && inline.text[r.clone()].contains("Doc.swift"))
        );
        assert!(!inline.spans.iter().any(|(r, s)| {
            s.file_icon.is_some() && inline.text[r.clone()].contains("console.log")
        }));
    }

    #[test]
    fn standalone_parse_for_file_view_omits_file_icon_mentions() {
        use crate::selectable::INLINE_ICON_SPACER;
        let nodes = parse("Check `src/chat.rs:42` and Cargo.toml and [App.swift](App.swift)");
        let Node::Paragraph { inline, .. } = &nodes[0] else {
            panic!("expected paragraph");
        };
        assert!(!inline.text.contains(INLINE_ICON_SPACER));
        assert!(
            inline
                .spans
                .iter()
                .all(|(_, s)| s.file_icon.is_none() && s.mention.is_none())
        );
    }

    #[test]
    fn local_file_links_handle_encoded_spaces_and_block_dangerous_schemes() {
        let doc = Document::new(
            "Open [my file](file:///Users/a/my%20file.rs#L10) and [App](AppState.swift:42) but not [bad](javascript:foo.rs).",
        );
        let Node::Paragraph { inline, .. } = &doc.nodes[0] else {
            panic!("expected paragraph");
        };
        assert!(
            inline.spans.iter().any(|(_, s)| {
                s.file_icon == Some("rust")
                    && s.mention.as_deref() == Some("/Users/a/my file.rs:10")
            }),
            "expected decoded file:/// link with space, got {:?}",
            inline.spans
        );
        assert!(
            inline.spans.iter().any(|(_, s)| {
                s.file_icon == Some("swift")
                    && s.mention.as_deref() == Some("AppState.swift:42")
            }),
            "expected bare filename:line link, got {:?}",
            inline.spans
        );
        assert!(
            !inline.spans.iter().any(|(r, s)| {
                inline.text[r.clone()].contains("bad")
                    && (s.file_icon.is_some() || s.mention.is_some())
            }),
            "javascript: scheme must not become a file link"
        );
    }
}
