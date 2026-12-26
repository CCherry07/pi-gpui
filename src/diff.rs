//! The Changes panel: `git diff` of the active session's project against
//! HEAD, untracked files included. Read-only; git is run directly with
//! separate arguments, never through a shell.

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, ElementId, Entity, EventEmitter, Focusable as _, FontWeight,
    HighlightStyle, Hsla, MouseButton, ScrollHandle, StyledText, Task, Window, div, px,
};

use crate::place;
use crate::remote_path;
use crate::sessions;
use crate::settings::Settings;
use crate::text_input::TextInput;
use crate::ui::prelude::*;
use crate::ui::{AnimationTicker, SyntaxColors};

/// Lines drawn per file; the rest is summarized. Keeps a huge generated
/// file from building thousands of elements.
const MAX_LINES_PER_FILE: usize = 1_500;

/// Options loaded from `Settings` for refreshing the Changes panel.
#[derive(Clone, Debug)]
pub struct DiffLoadOptions {
    pub git_executable: PathBuf,
    pub ignore_whitespace: bool,
    pub max_bytes: u64,
}

impl Default for DiffLoadOptions {
    fn default() -> Self {
        Self {
            git_executable: PathBuf::from("git"),
            ignore_whitespace: false,
            max_bytes: 512 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
}

impl FileStatus {
    fn letter(self) -> &'static str {
        match self {
            FileStatus::Modified => "M",
            FileStatus::Added => "A",
            FileStatus::Deleted => "D",
            FileStatus::Renamed => "R",
            FileStatus::Untracked => "U",
        }
    }

    pub fn color(self) -> Color {
        match self {
            FileStatus::Modified | FileStatus::Renamed => Color::Warning,
            FileStatus::Added | FileStatus::Untracked => Color::Success,
            FileStatus::Deleted => Color::Error,
        }
    }

    fn description(self) -> String {
        match self {
            FileStatus::Modified => t!("changes-modified"),
            FileStatus::Added => t!("changes-added"),
            FileStatus::Deleted => t!("changes-deleted"),
            FileStatus::Renamed => t!("changes-renamed"),
            FileStatus::Untracked => t!("changes-untracked"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Hunk,
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
}

impl DiffLine {
    pub fn display_line(&self) -> Option<u32> {
        match self.kind {
            LineKind::Removed => self.old_line,
            LineKind::Added | LineKind::Context => self.new_line.or(self.old_line),
            LineKind::Hunk => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewComment {
    pub id: u64,
    pub path: String,
    pub line_index: usize,
    pub line_num: Option<u32>,
    pub line_kind: LineKind,
    pub snippet: String,
    pub body: String,
}

#[derive(Clone, Debug)]
struct CommentDraft {
    path: String,
    line_index: usize,
    line_num: Option<u32>,
    line_kind: LineKind,
    snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffAnnotationItem {
    pub path: String,
    pub line: Option<u32>,
    pub quote: String,
    pub comment: String,
}

pub enum DiffEvent {
    SendReviewComments {
        items: Vec<DiffAnnotationItem>,
    },
    ShowAllChanges,
}

impl EventEmitter<DiffEvent> for DiffPanel {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub binary: bool,
    pub too_large: bool,
    pub additions: usize,
    pub deletions: usize,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug)]
pub struct Changes {
    pub root: PathBuf,
    pub files: Vec<FileDiff>,
}

enum State {
    /// No session is open, so there is no project to look at.
    NoProject,
    Loading,
    NotARepository,
    Failed(String),
    Loaded(Changes),
}

pub struct DiffPanel {
    workspace: Option<PathBuf>,
    path_filter: Option<Vec<PathBuf>>,
    turn_prompt: Option<String>,
    state: State,
    /// A refresh is in flight while the previous result stays on screen.
    refreshing: bool,
    expanded: HashSet<String>,
    scroll: ScrollHandle,
    comments: Vec<ReviewComment>,
    next_comment_id: u64,
    active_draft: Option<CommentDraft>,
    draft_input: Entity<TextInput>,
    _task: Task<()>,
    animation: AnimationTicker,
}

impl DiffPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let draft_input = cx.new(|cx| TextInput::single_line(t!("changes-comment-placeholder"), cx));
        Self {
            workspace: None,
            path_filter: None,
            turn_prompt: None,
            state: State::NoProject,
            refreshing: false,
            expanded: HashSet::new(),
            scroll: ScrollHandle::new(),
            comments: Vec::new(),
            next_comment_id: 1,
            active_draft: None,
            draft_input,
            _task: Task::ready(()),
            animation: AnimationTicker::default(),
        }
    }

    /// Creates a turn-scoped diff panel filtered to the files modified in one
    /// settled turn, expanding matched files automatically once loaded.
    pub fn new_turn_review(
        workspace: PathBuf,
        paths: Vec<PathBuf>,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self::new(cx);
        panel.path_filter = Some(paths);
        panel.turn_prompt = prompt;
        panel.set_workspace(Some(workspace), cx);
        panel.refresh(cx);
        panel
    }

    pub fn review_comment_count(&self) -> usize {
        self.comments.len()
    }

    fn is_single_file_diff(&self) -> Option<&Path> {
        match (&self.path_filter, &self.turn_prompt) {
            (Some(paths), None) if paths.len() == 1 => Some(paths[0].as_path()),
            _ => None,
        }
    }

    fn matches_filter(root: &Path, file_path: &str, filter: &[PathBuf]) -> bool {
        let abs = root.join(file_path);
        let rel_file = Path::new(file_path);
        filter.iter().any(|candidate| {
            if candidate.as_path() == rel_file || candidate == &abs {
                return true;
            }
            if let Ok(rel) = candidate.strip_prefix(root)
                && rel == rel_file
            {
                return true;
            }
            // Path-component fallback handles symlinked/relative subdir paths
            // without falsely matching suffixes like `my_todos.ts` vs `todos.ts`.
            rel_file.ends_with(candidate) || candidate.ends_with(rel_file)
        })
    }

    fn visible_files<'a>(&self, changes: &'a Changes) -> Vec<&'a FileDiff> {
        match &self.path_filter {
            Some(filter) => changes
                .files
                .iter()
                .filter(|file| Self::matches_filter(&changes.root, &file.path, filter))
                .collect(),
            None => changes.files.iter().collect(),
        }
    }

    /// Follows the active session's project. Returns true when it changed.
    pub fn set_workspace(&mut self, workspace: Option<PathBuf>, cx: &mut Context<Self>) -> bool {
        if self.workspace == workspace {
            return false;
        }
        self.workspace = workspace;
        self.expanded.clear();
        self.comments.clear();
        self.active_draft = None;
        self.state = if self.workspace.is_some() {
            State::Loading
        } else {
            State::NoProject
        };
        self._task = Task::ready(());
        self.refreshing = false;
        cx.notify();
        true
    }

    pub fn workspace(&self) -> Option<&Path> {
        self.workspace.as_deref()
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.clone() else {
            return;
        };
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let settings = Settings::get(cx);
        let options = DiffLoadOptions {
            git_executable: settings.resolved_git_executable(),
            ignore_whitespace: settings.diff_ignore_whitespace,
            max_bytes: settings.diff_max_bytes(),
        };
        let load =
            cx.background_spawn(async move { load_changes_with_options(&workspace, &options) });
        self._task = cx.spawn(async move |this, cx| {
            let result = load.await;
            this.update(cx, |this, cx| {
                this.refreshing = false;
                this.state = match result {
                    Ok(Some(changes)) => {
                        if let Some(filter) = &this.path_filter {
                            for file in &changes.files {
                                if Self::matches_filter(&changes.root, &file.path, filter) {
                                    this.expanded.insert(file.path.clone());
                                }
                            }
                        }
                        State::Loaded(changes)
                    }
                    Ok(None) => State::NotARepository,
                    Err(error) => {
                        eprintln!("pi-gpui: git diff failed: {error}");
                        State::Failed(error)
                    }
                };
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// "3 files  +12 −4" for the panel header.
    pub fn summary(&self) -> Option<String> {
        let State::Loaded(changes) = &self.state else {
            return None;
        };
        let visible = self.visible_files(changes);
        if visible.is_empty() {
            return None;
        }
        let additions: usize = visible.iter().map(|file| file.additions).sum();
        let deletions: usize = visible.iter().map(|file| file.deletions).sum();
        let files = t!("changes-files", count = visible.len());
        Some(format!("{files}  +{additions} −{deletions}"))
    }

    fn toggle_file(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_string());
        }
        cx.notify();
    }

    fn open_comment_draft(
        &mut self,
        draft: CommentDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_draft = Some(draft);
        self.draft_input.update(cx, |input, cx| input.clear(cx));
        let focus = self.draft_input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn commit_comment(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.active_draft.clone() else {
            return;
        };
        let body = self.draft_input.read(cx).text().trim().to_string();
        if body.is_empty() {
            self.active_draft = None;
            cx.notify();
            return;
        }
        let id = self.next_comment_id;
        self.next_comment_id += 1;
        self.comments.push(ReviewComment {
            id,
            path: draft.path,
            line_index: draft.line_index,
            line_num: draft.line_num,
            line_kind: draft.line_kind,
            snippet: draft.snippet,
            body,
        });
        self.active_draft = None;
        self.draft_input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn cancel_comment(&mut self, cx: &mut Context<Self>) {
        self.active_draft = None;
        self.draft_input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn remove_comment(&mut self, id: u64, cx: &mut Context<Self>) {
        self.comments.retain(|comment| comment.id != id);
        cx.notify();
    }

    fn clear_comments(&mut self, cx: &mut Context<Self>) {
        self.comments.clear();
        self.active_draft = None;
        cx.notify();
    }

    fn send_comments_to_chat(&mut self, cx: &mut Context<Self>) {
        if self.comments.is_empty() {
            return;
        }
        let items = self
            .comments
            .drain(..)
            .map(|c| DiffAnnotationItem {
                path: c.path,
                line: c.line_num,
                quote: c.snippet,
                comment: c.body,
            })
            .collect();
        self.active_draft = None;
        cx.emit(DiffEvent::SendReviewComments { items });
        cx.notify();
    }

    fn render_message(&self, message: String) -> AnyElement {
        use gpuicn::empty::{
            Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
        };
        Empty::new()
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(Icon::new(IconName::Diff).size(IconSize::Medium).color(Color::Muted)),
                    )
                    .description(EmptyDescription::new().child(message)),
            )
            .into_any_element()
    }

    fn render_file(&self, file: &FileDiff, root: &Path, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let expanded = self.expanded.contains(&file.path);
        let (directory, name) = match file.path.rsplit_once('/') {
            Some((directory, name)) => (format!("{directory}/"), name.to_string()),
            None => (String::new(), file.path.clone()),
        };
        let path = file.path.clone();
        let full_path = root.join(&file.path);
        let tooltip = match &file.old_path {
            Some(old_path) => t!("changes-renamed-from", path = old_path),
            None => format!(
                "{}: {}",
                file.status.description(),
                sessions::display_path(&full_path)
            ),
        };

        let header = h_flex()
            .id(ElementId::Name(format!("diff-file:{}", file.path).into()))
            .h(ui_px(28., cx))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|style| style.bg(colors.element_hover))
            .tooltip(Tooltip::text(tooltip))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_file(&path, cx)))
            .child(
                Icon::new(if expanded {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(IconSize::XSmall)
                .color(Color::Muted),
            )
            .child(
                // One scaled letter.
                div().flex_none().w(ui_px(12., cx)).child(
                    Label::new(file.status.letter())
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::MEDIUM)
                        .color(file.status.color()),
                ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(5.))
                    .overflow_hidden()
                    .child(FileTypeIcon::from_path(&file.path).size(IconSize::Small))
                    .child(
                        div()
                            .flex_none()
                            .child(Label::new(name).size(LabelSize::Small)),
                    )
                    .child(
                        div().min_w(px(0.)).child(
                            Label::new(directory)
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder)
                                .truncate(),
                        ),
                    ),
            )
            .when(file.additions > 0, |this| {
                this.child(
                    Label::new(format!("+{}", file.additions))
                        .size(LabelSize::XSmall)
                        .color(Color::Success),
                )
            })
            .when(file.deletions > 0, |this| {
                this.child(
                    Label::new(format!("−{}", file.deletions))
                        .size(LabelSize::XSmall)
                        .color(Color::Error),
                )
            });

        let body = expanded.then(|| self.render_file_lines(file, cx));
        v_flex().child(header).children(body).into_any_element()
    }

    fn render_file_lines(&self, file: &FileDiff, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let settings = Settings::get(cx);
        let font = settings.buffer_font_family.clone();
        let show_raw_headers = settings.diff_show_raw_headers;
        let wrap_lines = settings.diff_wrap_lines;
        let tab_spaces = " ".repeat(settings.editor_tab_width as usize);
        if file.too_large {
            return div()
                .px(px(28.))
                .py(px(4.))
                .child(
                    Label::new(t!("changes-file-too-large"))
                        .size(LabelSize::XSmall)
                        .color(Color::Placeholder),
                )
                .into_any_element();
        }
        if file.binary {
            return div()
                .px(px(28.))
                .py(px(4.))
                .child(
                    Label::new(t!("changes-binary-file"))
                        .size(LabelSize::XSmall)
                        .color(Color::Placeholder),
                )
                .into_any_element();
        }
        if file.lines.is_empty() {
            return div()
                .px(px(28.))
                .py(px(4.))
                .child(
                    Label::new(t!("changes-no-text-changes"))
                        .size(LabelSize::XSmall)
                        .color(Color::Placeholder),
                )
                .into_any_element();
        }
        let hidden = file.lines.len().saturating_sub(MAX_LINES_PER_FILE);
        let shown = &file.lines[..file.lines.len().min(MAX_LINES_PER_FILE)];
        let texts: Vec<String> = shown
            .iter()
            .map(|line| line.text.replace('\t', &tab_spaces))
            .collect();
        let highlights = line_highlights(&file.path, shown, &texts, &colors.syntax);
        let lines = shown
            .iter()
            .zip(texts)
            .zip(highlights)
            .enumerate()
            .filter_map(|(line_index, ((line, text), spans))| {
                if line.kind == LineKind::Hunk && !show_raw_headers {
                    if line_index == 0 {
                        return None;
                    }
                    return Some(
                        div()
                            .h(px(1.))
                            .my(px(2.))
                            .bg(colors.border_variant)
                            .into_any_element(),
                    );
                }
                let (sign, background, text_color) = match line.kind {
                    LineKind::Hunk => (
                        "",
                        Some(colors.info_background.opacity(0.5)),
                        colors.text_muted,
                    ),
                    LineKind::Context => (" ", None, colors.text_muted),
                    LineKind::Added => ("+", Some(colors.success.opacity(0.14)), colors.text),
                    LineKind::Removed => ("−", Some(colors.error.opacity(0.14)), colors.text),
                };
                let commentable = line.kind != LineKind::Hunk;
                let file_path = file.path.clone();
                let line_num = line.display_line();
                let line_kind = line.kind;
                let snippet = line.text.trim().to_string();
                let line_comments: Vec<ReviewComment> = self
                    .comments
                    .iter()
                    .filter(|c| c.path == file.path && c.line_index == line_index)
                    .cloned()
                    .collect();
                let draft_here = self
                    .active_draft
                    .as_ref()
                    .is_some_and(|d| d.path == file.path && d.line_index == line_index);

                Some(v_flex()
                    .child(
                        h_flex()
                            .id(ElementId::Name(
                                format!("diff-line:{}:{line_index}", file.path).into(),
                            ))
                            .items_start()
                            .when_some(background, |this, background| this.bg(background))
                            .when(commentable, |this| {
                                this.cursor_pointer()
                                    .hover(|style| style.bg(colors.ghost_element_hover))
                                    .tooltip(Tooltip::text(t!("changes-comment-line-tooltip")))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_comment_draft(
                                            CommentDraft {
                                                path: file_path.clone(),
                                                line_index,
                                                line_num,
                                                line_kind,
                                                snippet: snippet.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .w(ui_px(28., cx))
                                    .pr(px(4.))
                                    .text_right()
                                    .text_color(colors.text_placeholder)
                                    .child(
                                        line_num
                                            .map(|n| n.to_string())
                                            .unwrap_or_default(),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    // One character of the diff's scaled font.
                                    .w(ui_px(14., cx))
                                    .text_center()
                                    .text_color(colors.text_placeholder)
                                    .child(sign),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .pr(px(6.))
                                    .when(!wrap_lines, |this| this.whitespace_nowrap())
                                    .text_color(text_color)
                                    // Keeps empty lines one line tall.
                                    .child(if text.is_empty() {
                                        StyledText::new(" ")
                                    } else {
                                        StyledText::new(text).with_highlights(spans.into_iter().map(
                                            |(range, color)| {
                                                let style = HighlightStyle {
                                                    color: Some(color),
                                                    ..HighlightStyle::default()
                                                };
                                                (range, style)
                                            },
                                        ))
                                    }),
                            ),
                    )
                    .children(line_comments.into_iter().map(|comment| {
                        let comment_id = comment.id;
                        h_flex()
                            .mx(px(8.))
                            .my(px(3.))
                            .px(px(8.))
                            .py(px(5.))
                            .gap(px(6.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(colors.info.opacity(0.35))
                            .bg(colors.info_background)
                            .font_family(Settings::get(cx).ui_font_family.clone())
                            .child(
                                div().flex_1().min_w(px(0.)).child(
                                    Label::new(comment.body)
                                        .size(LabelSize::XSmall)
                                        .color(Color::Default),
                                ),
                            )
                            .child(
                                IconButton::new(
                                    ElementId::Name(format!("del-comment:{comment_id}").into()),
                                    IconName::Close,
                                )
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_comment(comment_id, cx)
                                })),
                            )
                    }))
                    .when(draft_here, |this| {
                        this.child(
                            v_flex()
                                .mx(px(8.))
                                .my(px(4.))
                                .p(px(6.))
                                .gap(px(6.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_focused)
                                .bg(colors.elevated_surface_background)
                                .font_family(Settings::get(cx).ui_font_family.clone())
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                                    this.commit_comment(cx)
                                }))
                                .child(
                                    div()
                                        .rounded(px(5.))
                                        .border_1()
                                        .border_color(colors.border)
                                        .bg(colors.panel_background)
                                        .child(self.draft_input.clone()),
                                )
                                .child(
                                    h_flex()
                                        .justify_end()
                                        .gap(px(4.))
                                        .child(
                                            Button::new(
                                                "diff-comment-cancel",
                                                t!("changes-comment-cancel"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.cancel_comment(cx)
                                            })),
                                        )
                                        .child(
                                            Button::new(
                                                "diff-comment-save",
                                                t!("changes-comment-save"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Tinted(TintColor::Accent))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.commit_comment(cx)
                                            })),
                                        ),
                                ),
                        )
                    })
                    .into_any_element())
            });
        v_flex()
            .mx(px(4.))
            .mb(px(6.))
            .py(px(2.))
            .rounded(px(4.))
            .overflow_hidden()
            .bg(colors.editor_background)
            .border_1()
            .border_color(colors.border_variant)
            .font_family(font)
            .text_size(ui_px(11.5, cx))
            .line_height(ui_px(17., cx))
            .children(lines)
            .when(hidden > 0, |this| {
                this.child(
                    div().px(px(16.)).py(px(4.)).child(
                        Label::new(t!("changes-more-lines", count = hidden))
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder),
                    ),
                )
            })
            .into_any_element()
    }
}

impl Render for DiffPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let loading = matches!(self.state, State::Loading);
        self.animation.set_active(loading || self.refreshing, cx);
        let colors = cx.theme().colors.clone();
        let content = match &self.state {
            State::NoProject => self.render_message(t!("changes-no-session")),
            State::Loading => h_flex()
                .flex_1()
                .justify_center()
                .gap(px(8.))
                .child(Spinner::new().size(IconSize::Small).color(Color::Muted))
                .child(LoadingLabel::new(t!("changes-reading-git-diff")).size(LabelSize::Small))
                .into_any_element(),
            State::NotARepository => self.render_message(t!("changes-not-a-repository")),
            State::Failed(error) => {
                self.render_message(t!("changes-git-diff-failed", error = error))
            }
            State::Loaded(changes) => {
                let visible = self.visible_files(changes);
                if visible.is_empty() {
                    let msg = if self.is_single_file_diff().is_some() {
                        t!("inspector-file-diff-empty")
                    } else if self.path_filter.is_some() {
                        t!("inspector-turn-review-empty")
                    } else {
                        t!("changes-none")
                    };
                    self.render_message(msg)
                } else {
                    let root = changes.root.clone();
                    let files: Vec<AnyElement> = visible
                        .into_iter()
                        .map(|file| self.render_file(file, &root, cx))
                        .collect();
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.))
                        .child(
                            div()
                                .id("diff-files")
                                .track_scroll(&self.scroll)
                                .size_full()
                                .overflow_y_scroll()
                                .px(px(6.))
                                .pb(px(10.))
                                .children(files),
                        )
                        .child(Scrollbar::new("diff-scrollbar", self.scroll.clone()))
                        .into_any_element()
                }
            }
        };
        let single_file = self.is_single_file_diff().map(|path| {
            let root = match &self.state {
                State::Loaded(changes) => Some(changes.root.as_path()),
                _ => self.workspace.as_deref(),
            };
            root.and_then(|r| path.strip_prefix(r).ok())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| sessions::display_path(path))
        });
        let turn_banner = self.path_filter.as_ref().map(|_| {
            let (badge_label, detail_label) = match (&single_file, &self.turn_prompt) {
                (Some(path), _) => (t!("inspector-file-diff-scope"), Some(path.clone())),
                (None, prompt) => (t!("inspector-turn-review-scope"), prompt.clone()),
            };
            h_flex()
                .flex_none()
                .h(ui_px(30., cx))
                .px(px(10.))
                .gap(px(8.))
                .border_b_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .child(
                    gpuicn::badge::Badge::new(badge_label)
                        .variant(gpuicn::badge::BadgeVariant::Secondary),
                )
                .when_some(detail_label, |this, detail| {
                    this.child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(detail)
                                .size(LabelSize::XSmall)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                    )
                })
                .when(
                    single_file.is_none() && self.turn_prompt.is_none(),
                    |this| this.child(div().flex_1()),
                )
                .child(
                    Button::new("turn-review-show-all", t!("inspector-turn-review-show-all"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(DiffEvent::ShowAllChanges);
                        })),
                )
        });
        let comment_count = self.comments.len();
        let toolbar = self.workspace.is_some().then(|| {
            h_flex()
                .flex_none()
                .h(ui_px(30., cx))
                .pl(px(12.))
                .pr(px(6.))
                .gap(px(6.))
                .border_b_1()
                .border_color(colors.border_variant)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(self.summary().unwrap_or_else(|| t!("changes-title")))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted)
                            .truncate(),
                    ),
                )
                .when(comment_count > 0, |this| {
                    this.child(
                        Button::new("diff-clear-comments", t!("changes-clear-comments"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(|this, _, _, cx| this.clear_comments(cx))),
                    )
                    .child(
                        Button::new(
                            "diff-send-comments",
                            t!("changes-send-comments", count = comment_count),
                        )
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .on_click(cx.listener(|this, _, _, cx| this.send_comments_to_chat(cx))),
                    )
                })
                .child(
                    IconButton::new("refresh-diff", IconName::Refresh)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .loading(self.refreshing)
                        .tooltip(Tooltip::text(t!("changes-refresh")))
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                )
        });
        v_flex()
            .size_full()
            .children(turn_banner)
            .children(toolbar)
            .child(content)
    }
}

/// `Ok(None)` when the folder is not inside a git work tree.
pub fn load_changes_with_options(
    workspace: &Path,
    options: &DiffLoadOptions,
) -> Result<Option<Changes>, String> {
    let git_bin = options.git_executable.as_path();
    let root = match git_with_executable(git_bin, workspace, &["rev-parse", "--show-toplevel"]) {
        Ok(output) => remote_path::beside(workspace, output.trim_end_matches(['\n', '\r'])),
        Err(GitError::Failed(_)) => return Ok(None),
        Err(GitError::Spawn(error)) => return Err(error),
    };
    let base = head_base_with(git_bin, &root).map_err(GitError::message)?;
    let mut diff_args = vec![
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--find-renames",
    ];
    if options.ignore_whitespace {
        diff_args.push("-w");
    }
    diff_args.push(&base);
    let diff = git_with_executable(git_bin, &root, &diff_args).map_err(GitError::message)?;
    let mut files = parse_diff(&diff);
    for file in &mut files {
        let approx_bytes: u64 = file.lines.iter().map(|line| line.text.len() as u64 + 1).sum();
        if approx_bytes > options.max_bytes {
            file.too_large = true;
            file.lines.clear();
        }
    }
    let untracked = git_with_executable(
        git_bin,
        &root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )
    .map_err(GitError::message)?;
    for path in untracked.split('\0').filter(|path| !path.is_empty()) {
        files.push(untracked_file(&root, path, options.max_bytes));
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(Some(Changes { root, files }))
}

/// What to diff against: HEAD, or the empty tree in a fresh repository.
fn head_base(root: &Path) -> Result<String, GitError> {
    head_base_with(Path::new("git"), root)
}

fn head_base_with(git_bin: &Path, root: &Path) -> Result<String, GitError> {
    match git_with_executable(git_bin, root, &["rev-parse", "--verify", "--quiet", "HEAD"]) {
        Ok(_) => Ok("HEAD".to_string()),
        Err(_) => Ok(
            git_with_executable(git_bin, root, &["hash-object", "-t", "tree", "/dev/null"])?
                .trim()
                .to_string(),
        ),
    }
}

/// A change of one kind since HEAD, as lines of the new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Changed,
    Deleted,
}

/// One hunk of a file's diff since HEAD. `first_line` is the 1-based new-file
/// line the hunk starts at; a deletion sits at the boundary before that line.
/// `lines` is the number of changed new lines, or deleted old lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeBlock {
    pub first_line: u32,
    pub lines: u32,
    pub kind: ChangeKind,
}

/// Reads the `@@ -old +new @@` hunk headers of a `-U0` diff.
pub fn parse_change_blocks(patch: &str) -> Vec<ChangeBlock> {
    let mut blocks = Vec::new();
    for line in patch.lines() {
        let Some(rest) = line.strip_prefix("@@ ") else {
            continue;
        };
        let Some((old, rest)) = rest.split_once(' ') else {
            continue;
        };
        let Some((new, _)) = rest.split_once(' ') else {
            continue;
        };
        let Some((_, old_len)) = parse_range(old.strip_prefix('-')) else {
            continue;
        };
        let Some((new_start, new_len)) = parse_range(new.strip_prefix('+')) else {
            continue;
        };
        let block = match (old_len, new_len) {
            (0, lines) => ChangeBlock {
                first_line: new_start,
                lines,
                kind: ChangeKind::Added,
            },
            (lines, 0) => ChangeBlock {
                first_line: new_start + 1,
                lines,
                kind: ChangeKind::Deleted,
            },
            (_, lines) => ChangeBlock {
                first_line: new_start,
                lines,
                kind: ChangeKind::Changed,
            },
        };
        blocks.push(block);
    }
    blocks
}

/// `5,3` as `(5, 3)`; a range without a count has one line, unless it starts at 0.
fn parse_range(range: Option<&str>) -> Option<(u32, u32)> {
    let range = range?;
    let (start, len) = match range.split_once(',') {
        Some((start, len)) => (start, Some(len)),
        None => (range, None),
    };
    let start: u32 = start.parse().ok()?;
    let len = match len {
        Some(len) => len.parse().ok()?,
        None => u32::from(start > 0),
    };
    Some((start, len))
}

/// The log git appends to whenever HEAD of the file's repository moves (a
/// commit, a checkout, a reset), or `None` outside a repository.
pub fn head_log(file: &Path) -> Option<PathBuf> {
    let (directory, _) = location(file)?;
    let git_directory = file_git(&directory, &["rev-parse", "--absolute-git-dir"]).ok()?;
    let git_directory = git_directory.trim_end_matches(['\n', '\r']);
    Some(remote_path::beside(file, git_directory).join("logs/HEAD"))
}

/// The changes since HEAD of a file with `line_count` lines, from top to
/// bottom. Empty when it is unchanged, ignored, binary or not in a work tree.
pub fn file_changes(file: &Path, line_count: u32) -> Vec<ChangeBlock> {
    let Some((directory, name)) = location(file) else {
        return Vec::new();
    };
    let Ok(base) = head_base(&directory) else {
        return Vec::new();
    };
    let Ok(patch) = file_git(
        &directory,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            // Its output has other line numbers than the file.
            "--no-textconv",
            "--inter-hunk-context=0",
            "-U0",
            &base,
            "--",
            &name,
        ],
    ) else {
        return Vec::new();
    };
    let blocks = parse_change_blocks(&patch);
    if !blocks.is_empty() {
        return blocks;
    }
    let untracked = file_git(
        &directory,
        &["ls-files", "--others", "--exclude-standard", "--", &name],
    )
    .is_ok_and(|output| !output.is_empty());
    if !untracked {
        return Vec::new();
    }
    vec![ChangeBlock {
        first_line: 1,
        lines: line_count,
        kind: ChangeKind::Added,
    }]
}

/// The folder and name of a file behind any symlinks. Git runs in that folder,
/// so a file outside the project is compared in its own repository.
fn location(file: &Path) -> Option<(PathBuf, String)> {
    let file = place::canonical(file).ok()?;
    let name = file.file_name()?.to_str()?.to_string();
    Some((file.parent()?.to_path_buf(), name))
}

/// Git for one open file. It runs on its own while pi works in the same
/// repository, so it takes no locks. As in Zed, no fsmonitor hook is started.
fn file_git(directory: &Path, arguments: &[&str]) -> Result<String, GitError> {
    let mut all = vec![
        "--no-optional-locks",
        // `[id].tsx` is a name, not a pattern.
        "--literal-pathspecs",
        "-c",
        "core.fsmonitor=false",
        // Keeps the patch small when HEAD has a huge version of the file.
        "-c",
        "core.bigFileThreshold=16m",
    ];
    all.extend(arguments);
    git(directory, &all)
}

enum GitError {
    Spawn(String),
    Failed(String),
}

impl GitError {
    fn message(self) -> String {
        match self {
            GitError::Spawn(message) | GitError::Failed(message) => message,
        }
    }
}

fn git(directory: &Path, arguments: &[&str]) -> Result<String, GitError> {
    git_with_executable(Path::new("git"), directory, arguments)
}

fn git_with_executable(
    git_executable: &Path,
    directory: &Path,
    arguments: &[&str],
) -> Result<String, GitError> {
    let output = if remote_path::is_remote(directory) || git_executable == Path::new("git") {
        place::git(directory, arguments).map_err(|error| {
            GitError::Spawn(if place::is_offline(&error) {
                error.to_string()
            } else {
                t!("changes-could-not-run-git", error = error)
            })
        })?
    } else {
        let mut command = std::process::Command::new(git_executable);
        command.current_dir(directory).args(arguments);
        crate::platform::hide_console(&mut command);
        let out = command
            .output()
            .map_err(|error| GitError::Spawn(t!("changes-could-not-run-git", error = error)))?;
        place::Output {
            success: out.status.success(),
            status: out.status.to_string(),
            stdout: out.stdout,
            stderr: out.stderr,
        }
    };
    if !output.success {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(GitError::Failed(if stderr.is_empty() {
            t!("changes-git-exited-with", status = output.status)
        } else {
            stderr
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn untracked_file(root: &Path, path: &str, max_bytes: u64) -> FileDiff {
    let mut file = FileDiff {
        path: path.to_string(),
        old_path: None,
        status: FileStatus::Untracked,
        binary: false,
        too_large: false,
        additions: 0,
        deletions: 0,
        lines: Vec::new(),
    };
    let full_path = root.join(path);
    let too_big = place::metadata(&full_path).is_ok_and(|metadata| metadata.len > max_bytes);
    if too_big {
        file.too_large = true;
        return file;
    }
    match place::read(&full_path, max_bytes) {
        Ok(bytes) if !bytes.contains(&0) => {
            let text = String::from_utf8_lossy(&bytes);
            file.lines = text
                .lines()
                .enumerate()
                .map(|(index, line)| DiffLine {
                    kind: LineKind::Added,
                    text: line.to_string(),
                    old_line: None,
                    new_line: Some((index + 1) as u32),
                })
                .collect();
            file.additions = file.lines.len();
        }
        _ => file.binary = true,
    }
    file
}

/// Formats inline diff review comments into a structured prompt ready to drop
/// into the active chat composer.
#[allow(dead_code)]
pub fn format_review_prompt(comments: &[ReviewComment]) -> String {
    let mut out = t!("changes-review-prompt-header");
    out.push('\n');
    for comment in comments {
        let loc = match comment.line_num {
            Some(line) => format!("{}:{line}", comment.path),
            None => comment.path.clone(),
        };
        let prefix = match comment.line_kind {
            LineKind::Added => "+",
            LineKind::Removed => "-",
            _ => "",
        };
        if comment.snippet.is_empty() {
            out.push_str(&format!("\n- `{loc}`:\n  {}\n", comment.body));
        } else {
            let trimmed: String = comment.snippet.chars().take(120).collect();
            out.push_str(&format!(
                "\n- `{loc}` (`{prefix}{trimmed}`):\n  {}\n",
                comment.body
            ));
        }
    }
    out
}

/// Parses `git diff` output (unified format, no color).
pub fn parse_diff(output: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut in_hunk = false;
    let mut old_cursor: u32 = 0;
    let mut new_cursor: u32 = 0;
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            in_hunk = false;
            old_cursor = 0;
            new_cursor = 0;
            let path = rest
                .split_once(" b/")
                .map(|(_, path)| path)
                .unwrap_or(rest)
                .to_string();
            files.push(FileDiff {
                path,
                old_path: None,
                status: FileStatus::Modified,
                binary: false,
                too_large: false,
                additions: 0,
                deletions: 0,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_hunk = true;
            if let Some(rest) = line.strip_prefix("@@ ")
                && let Some((old, rest)) = rest.split_once(' ')
                && let Some((new, _)) = rest.split_once(' ')
            {
                if let Some((start, _)) = parse_range(old.strip_prefix('-')) {
                    old_cursor = start;
                }
                if let Some((start, _)) = parse_range(new.strip_prefix('+')) {
                    new_cursor = start;
                }
            }
            file.lines.push(DiffLine {
                kind: LineKind::Hunk,
                text: line.to_string(),
                old_line: None,
                new_line: None,
            });
            continue;
        }
        if !in_hunk {
            if line.starts_with("new file mode") {
                file.status = FileStatus::Added;
            } else if line.starts_with("deleted file mode") {
                file.status = FileStatus::Deleted;
            } else if let Some(from) = line.strip_prefix("rename from ") {
                file.status = FileStatus::Renamed;
                file.old_path = Some(from.to_string());
            } else if let Some(to) = line.strip_prefix("rename to ") {
                file.path = to.to_string();
            } else if line.starts_with("Binary files ") {
                file.binary = true;
            } else if let Some(path) = line.strip_prefix("+++ b/") {
                file.path = path.to_string();
            }
            continue;
        }
        let (kind, text, old_line, new_line) = match line.as_bytes().first() {
            Some(b'+') => {
                let ln = new_cursor;
                new_cursor = new_cursor.saturating_add(1);
                (LineKind::Added, &line[1..], None, Some(ln))
            }
            Some(b'-') => {
                let ln = old_cursor;
                old_cursor = old_cursor.saturating_add(1);
                (LineKind::Removed, &line[1..], Some(ln), None)
            }
            Some(b' ') => {
                let o = old_cursor;
                let n = new_cursor;
                old_cursor = old_cursor.saturating_add(1);
                new_cursor = new_cursor.saturating_add(1);
                (LineKind::Context, &line[1..], Some(o), Some(n))
            }
            // "\ No newline at end of file" and anything unexpected.
            _ => continue,
        };
        match kind {
            LineKind::Added => file.additions += 1,
            LineKind::Removed => file.deletions += 1,
            _ => {}
        }
        file.lines.push(DiffLine {
            kind,
            text: text.to_string(),
            old_line,
            new_line,
        });
    }
    files
}

/// Syntax colors for each diff line, as ranges within the line's text. The
/// new side (context and added lines) and the old side (context and removed
/// lines) are highlighted as two continuous texts, so strings and comments
/// that span lines keep their colors. Hunk headers stay plain.
fn line_highlights(
    path: &str,
    lines: &[DiffLine],
    texts: &[String],
    colors: &SyntaxColors,
) -> Vec<Vec<(Range<usize>, Hsla)>> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let language = name
        .rsplit_once('.')
        .map_or(name, |(_, extension)| extension);
    let mut new_side = String::new();
    let mut old_side = String::new();
    // For each line: which side it is read from, and where it starts there.
    let mut places = Vec::with_capacity(lines.len());
    for (line, text) in lines.iter().zip(texts) {
        let place = match line.kind {
            LineKind::Hunk => None,
            LineKind::Context => {
                old_side.push_str(text);
                old_side.push('\n');
                Some((true, push_line(&mut new_side, text)))
            }
            LineKind::Added => Some((true, push_line(&mut new_side, text))),
            LineKind::Removed => Some((false, push_line(&mut old_side, text))),
        };
        places.push(place);
    }
    let new_spans = crate::highlight::highlight(&new_side, Some(language), colors);
    let old_spans = crate::highlight::highlight(&old_side, Some(language), colors);
    places
        .into_iter()
        .zip(texts)
        .map(|(place, text)| {
            let Some((new, start)) = place else {
                return Vec::new();
            };
            let Some(spans) = (if new { &new_spans } else { &old_spans }) else {
                return Vec::new();
            };
            let end = start + text.len();
            let first = spans.partition_point(|(range, _)| range.end <= start);
            spans[first..]
                .iter()
                .take_while(|(range, _)| range.start < end)
                .map(|(range, color)| {
                    (
                        range.start.max(start) - start..range.end.min(end) - start,
                        *color,
                    )
                })
                .filter(|(range, _)| !range.is_empty())
                .collect()
        })
        .collect()
}

/// Appends `text` as a line and returns where it starts.
fn push_line(side: &mut String, text: &str) -> usize {
    let start = side.len();
    side.push_str(text);
    side.push('\n');
    start
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use super::*;

    #[test]
    fn highlights_each_side_of_a_rust_diff() {
        let lines = vec![
            DiffLine {
                kind: LineKind::Hunk,
                text: "@@ -1,2 +1,2 @@".into(),
                old_line: None,
                new_line: None,
            },
            DiffLine {
                kind: LineKind::Context,
                text: "fn main() {".into(),
                old_line: Some(1),
                new_line: Some(1),
            },
            DiffLine {
                kind: LineKind::Removed,
                text: "    let a = 1;".into(),
                old_line: Some(2),
                new_line: None,
            },
            DiffLine {
                kind: LineKind::Added,
                text: "    let b = \"two\";".into(),
                old_line: None,
                new_line: Some(2),
            },
        ];
        let texts: Vec<String> = lines.iter().map(|line| line.text.clone()).collect();
        let colors = crate::ui::Theme::dark_default().colors.syntax;
        let spans = line_highlights("src/main.rs", &lines, &texts, &colors);
        assert!(spans[0].is_empty(), "hunk headers stay plain");
        for (spans, text) in spans.iter().zip(&texts).skip(1) {
            assert!(!spans.is_empty(), "no colors in {text:?}");
            for (range, _) in spans {
                assert!(range.end <= text.len());
            }
        }
        let keyword = |index: usize, word: &str| {
            let start = texts[index].find(word).unwrap();
            spans[index].iter().any(|(range, _)| range.contains(&start))
        };
        assert!(keyword(1, "fn"));
        assert!(keyword(2, "let"));
        assert!(keyword(3, "\"two\""));
    }

    #[test]
    fn parses_change_blocks_from_zero_context_hunks() {
        let patch = "\
diff --git a/f.txt b/f.txt
index 1111111..2222222 100644
--- a/f.txt
+++ b/f.txt
@@ -5,3 +5,2 @@ fn main() {
-old
-other
+new
@@ -11,0 +11,2 @@
+added
+lines
@@ -20,2 +19,0 @@
-bye
-gone
\\ No newline at end of file
";
        let blocks = parse_change_blocks(patch);
        assert_eq!(
            blocks,
            [
                ChangeBlock {
                    first_line: 5,
                    lines: 2,
                    kind: ChangeKind::Changed,
                },
                ChangeBlock {
                    first_line: 11,
                    lines: 2,
                    kind: ChangeKind::Added,
                },
                ChangeBlock {
                    first_line: 20,
                    lines: 2,
                    kind: ChangeKind::Deleted,
                },
            ]
        );
        assert_eq!(
            parse_change_blocks("@@ -0,0 +1,3 @@\n+a\n+b\n+c\n"),
            [ChangeBlock {
                first_line: 1,
                lines: 3,
                kind: ChangeKind::Added,
            }]
        );
        assert_eq!(
            parse_change_blocks("@@ -1 +1 @@\nx\n"),
            [ChangeBlock {
                first_line: 1,
                lines: 1,
                kind: ChangeKind::Changed,
            }]
        );
        assert_eq!(
            parse_change_blocks("@@ -1,5 +0,0 @@\n-a\n"),
            [ChangeBlock {
                first_line: 1,
                lines: 5,
                kind: ChangeKind::Deleted,
            }]
        );
        assert!(parse_change_blocks("no hunks here\n+not a header\n").is_empty());
    }

    /// A new empty folder for a test, removed again when dropped.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let path =
                std::env::temp_dir().join(format!("pi-gpui-{name}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }

        fn git(&self, arguments: &[&str]) {
            let output = Command::new("git")
                .arg("-C")
                .arg(&self.0)
                .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
                .args(["-c", "commit.gpgSign=false"])
                .args(arguments)
                .output()
                .unwrap();
            assert!(output.status.success(), "{arguments:?}: {output:?}");
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn block(kind: ChangeKind, first_line: u32, lines: u32) -> ChangeBlock {
        ChangeBlock {
            first_line,
            lines,
            kind,
        }
    }

    #[test]
    fn file_changes_reads_tracked_untracked_and_ignored_files() {
        use ChangeKind::{Added, Changed, Deleted};
        let repo = TestFolder::new("file-changes");
        repo.git(&["init", "-q"]);
        let file = repo.write("src/f.txt", "1\n2\n3\n4\n5\n");
        // Nothing is committed yet, so every line is new.
        assert_eq!(file_changes(&file, 5), [block(Added, 1, 5)]);
        repo.git(&["add", "."]);
        assert_eq!(file_changes(&file, 5), [block(Added, 1, 5)]);
        repo.git(&["commit", "-qm", "init"]);
        assert_eq!(file_changes(&file, 5), []);

        repo.write("src/f.txt", "1\n2\nX\n4\n");
        assert_eq!(
            file_changes(&file, 4),
            [block(Changed, 3, 1), block(Deleted, 5, 1)]
        );
        // Staged changes are changes since HEAD too.
        repo.git(&["add", "."]);
        assert_eq!(file_changes(&file, 4).len(), 2);

        let new = repo.write("new/new.txt", "a\nb\n");
        assert_eq!(file_changes(&new, 2), [block(Added, 1, 2)]);
        repo.write(".gitignore", "ignored.txt\n");
        let ignored = repo.write("ignored.txt", "x\n");
        assert_eq!(file_changes(&ignored, 1), []);

        let outside = TestFolder::new("file-changes-outside");
        let outside = outside.write("f.txt", "x\n");
        assert_eq!(file_changes(&outside, 1), []);
        assert_eq!(head_log(&outside), None);
        assert_eq!(file_changes(&repo.0.join("missing.txt"), 1), []);
    }

    #[test]
    fn file_changes_takes_the_name_literally() {
        let repo = TestFolder::new("file-changes-names");
        repo.git(&["init", "-q"]);
        // As a pattern `[id].txt` would match `i.txt` as well.
        let names = ["[id].txt", "i.txt", "-dash.txt", "żółw 🐢.txt"];
        for name in names {
            repo.write(name, "1\n2\n3\n");
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);
        repo.write("i.txt", "changed\n2\n3\n");
        for name in ["[id].txt", "-dash.txt", "żółw 🐢.txt"] {
            assert_eq!(file_changes(&repo.0.join(name), 3), [], "{name}");
            let file = repo.write(name, "1\n2\nX\n");
            assert_eq!(
                file_changes(&file, 3),
                [block(ChangeKind::Changed, 3, 1)],
                "{name}"
            );
        }
    }

    #[test]
    fn file_changes_ignores_diff_settings_and_helpers_of_the_repository() {
        let repo = TestFolder::new("file-changes-config");
        repo.git(&["init", "-q"]);
        repo.write(".gitattributes", "*.txt diff=custom\n");
        let file = repo.write("f.txt", "1\n2\n3\n4\n5\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);
        for (key, value) in [
            ("diff.interHunkContext", "10"),
            ("diff.custom.textconv", "echo converted; false"),
            ("diff.custom.command", "false"),
            ("diff.external", "false"),
            ("core.fsmonitor", "touch fsmonitor-ran; false"),
            ("color.diff", "always"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write("f.txt", "X\n2\n3\n4\nX\n");
        assert_eq!(
            file_changes(&file, 5),
            [
                block(ChangeKind::Changed, 1, 1),
                block(ChangeKind::Changed, 5, 1)
            ]
        );
        assert!(!repo.0.join("fsmonitor-ran").exists());
    }

    #[test]
    fn head_log_changes_with_a_commit_in_a_linked_worktree() {
        let repo = TestFolder::new("head-log");
        repo.git(&["init", "-q"]);
        repo.write("f.txt", "1\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);
        repo.git(&["worktree", "add", "-q", "linked"]);
        let linked = TestFolder(repo.0.join("linked"));
        let file = linked.write("f.txt", "2\n");
        let log = head_log(&file).unwrap();
        assert_ne!(Some(&log), head_log(&repo.0.join("f.txt")).as_ref());
        let before = fs::metadata(&log).unwrap().len();
        linked.git(&["commit", "-qam", "second"]);
        assert!(fs::metadata(&log).unwrap().len() > before);
        assert_eq!(file_changes(&file, 1), []);
    }

    #[cfg(unix)]
    #[test]
    fn file_changes_follows_a_link_into_another_repository() {
        let repo = TestFolder::new("file-changes-link");
        repo.git(&["init", "-q"]);
        let target = repo.write("f.txt", "1\n2\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);
        fs::write(&target, "1\n").unwrap();
        let project = TestFolder::new("file-changes-project");
        let link = project.0.join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(file_changes(&link, 1), [block(ChangeKind::Deleted, 2, 1)]);
    }

    #[test]
    fn parses_modified_added_deleted_and_renamed_files() {
        let output = "\
diff --git a/src/main.rs b/src/main.rs
index 1111111..2222222 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,3 @@ fn main() {
 keep
-old
+new
\\ No newline at end of file
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hello
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/a b.txt b/c d.txt
similarity index 100%
rename from a b.txt
rename to c d.txt
diff --git a/logo.png b/logo.png
index 4444444..5555555 100644
Binary files a/logo.png and b/logo.png differ
";
        let files = parse_diff(output);
        assert_eq!(files.len(), 5);
        assert_eq!(files[0].path, "src/main.rs");
        assert_eq!(files[0].status, FileStatus::Modified);
        assert_eq!((files[0].additions, files[0].deletions), (1, 1));
        assert_eq!(files[0].lines.len(), 4);
        assert_eq!(files[0].lines[0].kind, LineKind::Hunk);
        assert_eq!(files[0].lines[1].new_line, Some(1));
        assert_eq!(files[0].lines[2].old_line, Some(2));
        assert_eq!(files[0].lines[3].new_line, Some(2));
        assert_eq!(files[1].status, FileStatus::Added);
        assert_eq!(files[1].additions, 1);
        assert_eq!(files[2].status, FileStatus::Deleted);
        assert_eq!(files[2].path, "gone.txt");
        assert_eq!(files[3].status, FileStatus::Renamed);
        assert_eq!(files[3].path, "c d.txt");
        assert_eq!(files[3].old_path.as_deref(), Some("a b.txt"));
        assert!(files[4].binary);

        let formatted = format_review_prompt(&[ReviewComment {
            id: 1,
            path: "src/main.rs".into(),
            line_index: 3,
            line_num: Some(2),
            line_kind: LineKind::Added,
            snippet: "new".into(),
            body: "Rename this variable".into(),
        }]);
        assert!(formatted.contains("`src/main.rs:2`"));
        assert!(formatted.contains("Rename this variable"));
    }

    #[test]
    fn matches_filter_respects_path_boundaries() {
        let root = Path::new("/repo/pie-demo");
        let target = vec![PathBuf::from("/repo/pie-demo/tests/todos.test.ts")];
        assert!(DiffPanel::matches_filter(root, "tests/todos.test.ts", &target));
        assert!(!DiffPanel::matches_filter(root, "src/todos.ts", &target));
        assert!(!DiffPanel::matches_filter(
            root,
            "tests/extra_todos.test.ts",
            &target
        ));

        let rel_target = vec![PathBuf::from("src/todos.ts")];
        assert!(DiffPanel::matches_filter(root, "src/todos.ts", &rel_target));
        assert!(!DiffPanel::matches_filter(
            root,
            "src/my_todos.ts",
            &rel_target
        ));
    }

    #[test]
    fn respects_ignore_whitespace_and_max_bytes() {
        let repo = TestFolder::new("diff-options");
        repo.git(&["init", "-q"]);
        repo.write("ws.txt", "hello world\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);

        // Whitespace-only edit + oversized untracked text file.
        repo.write("ws.txt", "hello   world\n");
        repo.write("big.txt", &"x".repeat(2048));

        let with_ws = load_changes_with_options(
            &repo.0,
            &DiffLoadOptions {
                git_executable: PathBuf::from("git"),
                ignore_whitespace: false,
                max_bytes: 512,
            },
        )
        .unwrap()
        .unwrap();
        assert!(
            with_ws.files.iter().any(|f| f.path == "ws.txt" && f.additions > 0),
            "expected ws.txt diff when ignore_whitespace is false"
        );
        let big = with_ws.files.iter().find(|f| f.path == "big.txt").unwrap();
        assert!(
            big.too_large && !big.binary,
            "expected big.txt > 512B to be capped as too_large (not binary)"
        );

        let ignore_ws = load_changes_with_options(
            &repo.0,
            &DiffLoadOptions {
                git_executable: PathBuf::from("git"),
                ignore_whitespace: true,
                max_bytes: 4096,
            },
        )
        .unwrap()
        .unwrap();
        assert!(
            !ignore_ws.files.iter().any(|f| f.path == "ws.txt" && f.additions > 0),
            "expected whitespace-only change to be ignored when ignore_whitespace is true"
        );
        let big_allowed = ignore_ws.files.iter().find(|f| f.path == "big.txt").unwrap();
        assert!(!big_allowed.binary, "expected big.txt <= 4096B to load text lines");
    }

    #[test]
    fn oversized_text_file_sets_too_large_not_binary() {
        let repo = TestFolder::new("diff-too-large");
        repo.git(&["init", "-q"]);
        repo.write("seed.txt", "a\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "init"]);
        repo.write("huge.rs", &"let x = 1;\n".repeat(200));

        let changes = load_changes_with_options(
            &repo.0,
            &DiffLoadOptions {
                git_executable: PathBuf::from("git"),
                ignore_whitespace: false,
                max_bytes: 256,
            },
        )
        .unwrap()
        .unwrap();
        let huge = changes.files.iter().find(|f| f.path == "huge.rs").unwrap();
        assert!(huge.too_large, "oversized plain text file must set too_large");
        assert!(!huge.binary, "oversized plain text file must NOT be mislabeled binary");
    }
}
