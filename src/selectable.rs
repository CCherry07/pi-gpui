//! Read-only text that can be selected with the mouse and copied: messages,
//! thoughts and tool output in the transcript. Plain GPUI text cannot be
//! selected, so this element shapes and paints its text itself.
//!
//! A selection lives inside one message, thought, or other text group. It is
//! stored in a shared [`TextSelection`] entity rather than in the element, so
//! it survives the virtualized list re-creating rows while scrolling.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AvailableSpace, Bounds, Context, Corners, CursorStyle, DispatchPhase, ElementId, Entity,
    EventEmitter, FocusHandle, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels,
    Point, RenderImage, ShapedLine, SharedString, StrikethroughStyle, Style, Task, TextAlign,
    TextRun, UnderlineStyle, Window, fill, point, prelude::*, px, relative, size,
};

use crate::settings::Settings;
use crate::text_input::{TextLayout, paragraph_range_at, word_range_at};
use crate::ui::{ActiveTheme as _, Color, LabelSize};

/// Non-breaking sentinel prefix inserted at the start of an inline file-ref
/// pill span so `shape_text` reserves space for a crisp Material file icon
/// while staying invisible and cleanly stripped on copy and search.
pub const INLINE_ICON_SPACER: &str = "\u{2060}\u{00A0}\u{00A0}\u{2060}";

pub fn strip_inline_icon_spacers(raw: &str) -> String {
    if !raw.contains('\u{2060}') {
        return raw.to_string();
    }
    let mut cleaned = raw.replace(INLINE_ICON_SPACER, "");
    for frag in [
        "\u{00A0}\u{00A0}\u{2060}",
        "\u{00A0}\u{2060}",
        "\u{2060}\u{00A0}\u{00A0}",
        "\u{2060}\u{00A0}",
    ] {
        if cleaned.contains(frag) {
            cleaned = cleaned.replace(frag, "");
        }
    }
    if cleaned.contains('\u{2060}') {
        cleaned.retain(|ch| ch != '\u{2060}');
    }
    cleaned
}

/// Inline formatting for a byte range of a [`SelectableText`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    /// Syntax highlighting color.
    pub color: Option<Hsla>,
    /// Optional line/span background tint (e.g. diff additions and removals).
    pub background: Option<Hsla>,
    /// Opened on a plain click (one that selects nothing).
    /// Label start and destination. Adjacent links may have the same URL.
    pub link: Option<(usize, SharedString)>,
    /// An `@file` mention, reported as [`SelectionEvent::OpenMention`] on a
    /// plain click. A field of its own, so no link in a message can pose as one.
    pub mention: Option<SharedString>,
    /// Optional Material Icon Theme stem painted inside the leading
    /// [`INLINE_ICON_SPACER`] slot of a file-ref pill.
    pub file_icon: Option<&'static str>,
}

/// The text and hit-test geometry of one Markdown message in this frame.
/// Each child owns a byte offset into the same plain text.
pub(crate) struct SelectionGroup {
    key: SharedString,
    text: SharedString,
    offset: Cell<usize>,
    blocks: RefCell<Vec<GroupBlock>>,
}

struct GroupBlock {
    start: usize,
    len: usize,
    bounds: Bounds<Pixels>,
    layout: Rc<TextLayout>,
}

impl SelectionGroup {
    pub(crate) fn new(key: &str, text: SharedString) -> Self {
        Self {
            key: key.to_string().into(),
            text,
            offset: Cell::new(0),
            blocks: RefCell::default(),
        }
    }

    fn append(&self, text: &str) -> usize {
        let start = self.offset.get();
        debug_assert_eq!(self.text.get(start..start + text.len()), Some(text));
        self.offset.set(start + text.len() + 1);
        start
    }

    pub(crate) fn offset_for_position(&self, position: Point<Pixels>) -> Option<usize> {
        let blocks = self.blocks.borrow();
        // Vertical distance takes priority for indented lists and code blocks.
        // Horizontal distance breaks ties between cells in the same table row.
        let block = blocks.iter().min_by_key(|block| {
            let bounds = block.bounds;
            (
                (bounds.top() - position.y)
                    .max(position.y - bounds.bottom())
                    .max(px(0.)),
                position.y >= bounds.bottom(),
                (bounds.left() - position.x)
                    .max(position.x - bounds.right())
                    .max(px(0.)),
            )
        })?;
        let local = if position.y < block.bounds.top() {
            0
        } else if position.y >= block.bounds.top() + block.layout.height {
            block.len
        } else {
            block
                .layout
                .offset_for_position(position - block.bounds.origin)
        };
        Some(block.start + local)
    }
}

/// Raised for the owning view by a click in the text.
pub enum SelectionEvent {
    /// An `@file` mention was clicked.
    OpenMention(SharedString),
}

pub struct TextSelection {
    /// The element that started the drag and still owns its mouse events.
    block: Option<SharedString>,
    /// Keep the selected document, not its transient layout geometry.
    group: Option<SharedString>,
    markdown_menu: Option<Point<Pixels>>,
    text: SharedString,
    anchor: usize,
    head: usize,
    dragging: bool,
    /// Window position where the current non-empty selection completed (for
    /// anchoring the floating selection action bar).
    anchor_point: Option<Point<Pixels>>,
    /// Brief "Copied" feedback state for a markdown code block copy button.
    copied_code: Option<(SharedString, Instant)>,
    _copied_timer: Task<()>,
    /// Receives keyboard focus on selection, so Copy reaches the owning view.
    copy_focus: FocusHandle,
    /// Relative file links resolve against this folder (the session's project).
    link_base: Option<PathBuf>,
    /// Find in the session (⌘F): what to mark in every block.
    find: Option<Find>,
    /// The matches blocks laid out since the owner last called
    /// [`TextSelection::start_frame`], with where they were drawn.
    found: Vec<FoundMatch>,
}

/// Text to mark, lowercased, and the match that is selected.
struct Find {
    needle: Vec<char>,
    current: Option<(SharedString, usize)>,
}

/// One match of the find text in a block, as it was laid out.
#[derive(Clone, Debug)]
pub struct FoundMatch {
    pub key: SharedString,
    pub start: usize,
    /// Its first line, in window coordinates.
    pub bounds: Bounds<Pixels>,
}

impl EventEmitter<SelectionEvent> for TextSelection {}

impl TextSelection {
    pub fn new(copy_focus: FocusHandle) -> Self {
        Self {
            block: None,
            group: None,
            markdown_menu: None,
            text: SharedString::default(),
            anchor: 0,
            head: 0,
            dragging: false,
            anchor_point: None,
            copied_code: None,
            _copied_timer: Task::ready(()),
            copy_focus,
            link_base: None,
            find: None,
            found: Vec::new(),
        }
    }

    /// Marks `text` (any case) in every block; `None` or empty stops.
    pub fn set_find(&mut self, text: Option<&str>, cx: &mut Context<Self>) {
        let needle: Vec<char> = text
            .unwrap_or_default()
            .chars()
            .flat_map(char::to_lowercase)
            .collect();
        self.find = (!needle.is_empty()).then_some(Find {
            needle,
            current: None,
        });
        self.found.clear();
        cx.notify();
    }

    /// The selected match: a block and where the match starts in it.
    pub fn set_current_match(
        &mut self,
        current: Option<(SharedString, usize)>,
        cx: &mut Context<Self>,
    ) {
        if let Some(find) = &mut self.find
            && find.current != current
        {
            find.current = current;
            cx.notify();
        }
    }

    /// The text being found, lowercased, as characters.
    pub fn find_needle(&self) -> Option<&[char]> {
        self.find.as_ref().map(|find| find.needle.as_slice())
    }

    pub fn current_match(&self) -> Option<&(SharedString, usize)> {
        self.find.as_ref()?.current.as_ref()
    }

    /// Matches laid out in the last frame.
    pub fn found(&self) -> &[FoundMatch] {
        &self.found
    }

    /// Called by the owning view as it renders: the blocks about to be laid
    /// out report their matches again.
    pub fn start_frame(&mut self) {
        self.found.clear();
    }

    pub fn with_link_base(mut self, base: PathBuf) -> Self {
        self.link_base = Some(base);
        self
    }

    pub fn selected_text(&self) -> Option<String> {
        self.block.as_ref()?;
        let range = self.range();
        if range.is_empty() {
            return None;
        }
        self.text.get(range).map(strip_inline_icon_spacers)
    }

    /// The selected text when it is on one line, to start a find with (as
    /// Zed does).
    pub fn find_seed(&self) -> Option<String> {
        self.selected_text().filter(|text| !text.contains('\n'))
    }

    /// Where the selected text starts: its block and the offset in it. A
    /// click alone selects nothing.
    pub fn selection_start(&self) -> Option<(&SharedString, usize)> {
        let range = self.range();
        if range.is_empty() {
            return None;
        }
        Some((self.block.as_ref()?, range.start))
    }

    pub(crate) fn group_key(&self) -> Option<&str> {
        self.group.as_ref().map(|key| key.as_ref())
    }

    pub(crate) fn validate_document(&mut self, text: &str, cx: &mut Context<Self>) {
        if !preserves_prefix(&self.text, text, self.range().end) {
            self.clear(cx);
        }
    }

    pub(crate) fn markdown_range(&self, group: &SelectionGroup) -> Option<Range<usize>> {
        let key = self.group.as_ref()?;
        let range = self.range();
        (*key == group.key && !range.is_empty()).then_some(range)
    }

    pub(crate) fn markdown_menu(&self) -> Option<Point<Pixels>> {
        self.markdown_menu
    }

    pub(crate) fn show_markdown_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.markdown_menu = Some(position);
        cx.notify();
    }

    pub(crate) fn dismiss_markdown_menu(&mut self, cx: &mut Context<Self>) -> bool {
        if self.markdown_menu.take().is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn selection_anchor_point(&self) -> Option<Point<Pixels>> {
        (!self.dragging && !self.range().is_empty())
            .then_some(self.anchor_point)
            .flatten()
    }

    pub fn selection_block_key(&self) -> Option<&SharedString> {
        self.block.as_ref()
    }

    pub fn is_code_copied(&self, key: &str) -> bool {
        self.copied_code
            .as_ref()
            .is_some_and(|(k, at)| k.as_ref() == key && at.elapsed() < Duration::from_millis(1500))
    }

    pub fn mark_code_copied(&mut self, key: SharedString, cx: &mut Context<Self>) {
        self.copied_code = Some((key, Instant::now()));
        cx.notify();
        self._copied_timer = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            this.update(cx, |this, cx| {
                this.copied_code = None;
                cx.notify();
            })
            .ok();
        });
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.block.take().is_some() {
            self.group = None;
            self.text = SharedString::default();
            self.markdown_menu = None;
            self.dragging = false;
            self.anchor_point = None;
            cx.notify();
        }
    }

    fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn range_in(&self, element: &SelectableText) -> Option<Range<usize>> {
        match (&self.group, &element.group) {
            (Some(key), Some((group, start))) if *key == group.key => {
                Some(range_in_block(self.range(), *start, element.text.len()))
            }
            (None, None) if self.block.as_ref() == Some(&element.key) => Some(self.range()),
            _ => None,
        }
    }

    fn begin(
        &mut self,
        element: SharedString,
        text: SharedString,
        group: Option<&(Rc<SelectionGroup>, usize)>,
        offset: usize,
        clicks: usize,
    ) {
        let range = match clicks {
            2 => word_range_at(&text, offset),
            3.. => paragraph_range_at(&text, offset),
            _ => offset..offset,
        };
        let start = group.map_or(0, |(_, start)| *start);
        self.block = Some(element);
        self.group = group.map(|(group, _)| group.key.clone());
        self.markdown_menu = None;
        self.text = group.map_or(text, |(group, _)| group.text.clone());
        self.anchor = start + range.start;
        self.head = start + range.end;
        self.dragging = clicks == 1;
        self.anchor_point = None;
    }
}

// A streaming edit before the selection can shift it onto identical text.
fn preserves_prefix(previous: &str, current: &str, end: usize) -> bool {
    previous
        .get(..end)
        .is_some_and(|prefix| current.starts_with(prefix))
}

pub(crate) fn range_in_block(range: Range<usize>, start: usize, len: usize) -> Range<usize> {
    range.start.saturating_sub(start).min(len)..range.end.saturating_sub(start).min(len)
}

/// Where the font size and line height of a [`SelectableText`] come from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum TextSize {
    /// What the parent element set. Final: whoever set it decided whether it
    /// follows the interface scale (a message's text does not).
    #[default]
    Inherited,
    /// An interface size by name: follows `ui_font_scale`, like a `Label`.
    Label(LabelSize),
    /// Exact pixels from the caller. Final: this is how message and code
    /// text keep the sizes of their own settings at every interface scale.
    Exact {
        font_size: Pixels,
        line_height: Pixels,
    },
}

impl TextSize {
    /// Font size and line height in pixels; `inherited` is the parent's.
    fn resolve(self, inherited: (Pixels, Pixels), settings: &Settings) -> (Pixels, Pixels) {
        match self {
            TextSize::Inherited => inherited,
            TextSize::Label(size) => size.scaled(settings),
            TextSize::Exact {
                font_size,
                line_height,
            } => (font_size, line_height),
        }
    }
}

pub struct SelectableText {
    key: SharedString,
    text: SharedString,
    selection: Entity<TextSelection>,
    group: Option<(Rc<SelectionGroup>, usize)>,
    color: Option<Color>,
    size: TextSize,
    weight: Option<FontWeight>,
    italic: bool,
    monospace: bool,
    font_family: Option<SharedString>,
    /// Lay out on one line per hard line break and report the natural width.
    no_wrap: bool,
    /// Wrap only text whose shaped lines are wider than the element.
    wrap_when_wider: bool,
    spans: Rc<[(Range<usize>, SpanStyle)]>,
}

impl SelectableText {
    /// `key` identifies the block across frames (e.g. `"12:text"`).
    pub fn new(
        key: impl Into<SharedString>,
        text: impl Into<SharedString>,
        selection: &Entity<TextSelection>,
    ) -> Self {
        Self {
            key: key.into(),
            text: text.into(),
            selection: selection.clone(),
            group: None,
            color: None,
            size: TextSize::default(),
            weight: None,
            italic: false,
            monospace: false,
            font_family: None,
            no_wrap: false,
            wrap_when_wider: false,
            spans: Rc::from([]),
        }
    }

    pub(crate) fn in_group(mut self, group: &Rc<SelectionGroup>) -> Self {
        let start = group.append(&self.text);
        self.group = Some((group.clone(), start));
        self
    }

    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn no_wrap(mut self) -> Self {
        self.no_wrap = true;
        self
    }

    /// For an element sized to its text (a table cell): gpui wraps by adding
    /// up single characters, which can come out a little wider than the
    /// shaped line and would wrap text that fits exactly.
    pub fn wrap_when_wider(mut self) -> Self {
        self.wrap_when_wider = true;
        self
    }

    /// Sorted, non-overlapping styled ranges.
    pub fn spans(mut self, spans: Vec<(Range<usize>, SpanStyle)>) -> Self {
        self.spans = spans.into();
        self
    }

    /// An exact font size and line height, used as they are: the interface
    /// scale is not applied. For text sized by a setting of its own, such as
    /// messages and code; interface text takes [`Self::size`].
    pub fn text_size(mut self, font_size: Pixels, line_height: Pixels) -> Self {
        self.size = TextSize::Exact {
            font_size,
            line_height,
        };
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// An interface text size, which follows `ui_font_scale`.
    pub fn size(mut self, size: LabelSize) -> Self {
        self.size = TextSize::Label(size);
        self
    }

    #[allow(dead_code)]
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn monospace(mut self) -> Self {
        self.monospace = true;
        self
    }

    /// Runs, font size and line height derived from the inherited text style.
    ///
    /// When `suppress_inline_code` returns `true` for a `self.spans` index, that
    /// span's run in the main layout is rendered transparent (preserving exact
    /// line-wrapping and selection geometry) so `paint` can draw it at an
    /// optically scaled monospace size with clean inner/outer breathing room.
    fn text_params_with(
        &self,
        window: &Window,
        cx: &App,
        suppress_inline_code: impl Fn(usize) -> bool,
    ) -> (Vec<TextRun>, Pixels, Pixels) {
        let mut style = window.text_style();
        let settings = Settings::get(cx);
        let code_font = settings.buffer_font_family.clone();
        if self.monospace {
            style.font_family = code_font.clone();
        }
        if let Some(family) = &self.font_family {
            style.font_family = family.clone();
        }
        if self.italic {
            style.font_style = FontStyle::Italic;
        }
        if let Some(weight) = self.weight {
            style.font_weight = weight;
        }
        let inherited = (
            style.font_size.to_pixels(window.rem_size()),
            window.line_height(),
        );
        let (font_size, line_height) = self.size.resolve(inherited, settings);
        let base = TextRun {
            len: 0,
            font: style.font(),
            color: self.color.map_or(style.color, |color| color.text(cx)),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let colors = &cx.theme().colors;
        let mut runs = Vec::with_capacity(self.spans.len() * 2 + 1);
        let mut position = 0;
        let len = self.text.len();
        for (span_index, (range, span)) in self.spans.iter().enumerate() {
            let range = range.start.clamp(position, len)..range.end.clamp(position, len);
            if range.start > position {
                runs.push(TextRun {
                    len: range.start - position,
                    ..base.clone()
                });
            }
            if range.is_empty() {
                continue;
            }
            let mut run = TextRun {
                len: range.len(),
                ..base.clone()
            };
            // Inline styles follow Option C: airy borderless links/file-refs with
            // soft translucent underlines, and light translucent code spans.
            if let Some(color) = span.color {
                run.color = color;
            }
            if let Some(background) = span.background
                && !(span.mention.is_some() && span.file_icon.is_some())
            {
                run.background_color = Some(background);
            }
            if span.bold {
                run.font.weight = FontWeight::BOLD;
                run.color = colors.text;
            }
            if span.italic {
                run.font.style = FontStyle::Italic;
            }
            if span.code {
                run.font.family = code_font.clone();
                if span.mention.is_some() {
                    run.color = colors.markdown.link;
                    run.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(colors.markdown.link.opacity(0.32)),
                        wavy: false,
                    });
                } else if span.color.is_none() {
                    run.color = colors.markdown.inline_code;
                }
            }
            if span.strike {
                run.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(run.color),
                });
            }
            if span.link.is_some() {
                run.color = colors.markdown.link;
                run.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(colors.markdown.link.opacity(0.32)),
                    wavy: false,
                });
            }
            if span.code && suppress_inline_code(span_index) {
                run.color = Hsla::transparent_black();
                run.underline = None;
                run.strikethrough = None;
                run.background_color = None;
            }
            // Keep leading `INLINE_ICON_SPACER` bytes free of underline/strike in
            // fallback (multi-line wrapped) spans so underlines only sit under text.
            if !suppress_inline_code(span_index)
                && span.file_icon.is_some()
                && self
                    .text
                    .get(range.clone())
                    .is_some_and(|slice| slice.starts_with(INLINE_ICON_SPACER))
            {
                let spacer_len = INLINE_ICON_SPACER.len();
                let mut spacer_run = run.clone();
                spacer_run.len = spacer_len;
                spacer_run.underline = None;
                spacer_run.strikethrough = None;
                runs.push(spacer_run);
                if range.len() > spacer_len {
                    run.len = range.len() - spacer_len;
                    runs.push(run);
                }
            } else {
                runs.push(run);
            }
            position = range.end;
        }
        if position < len || runs.is_empty() {
            runs.push(TextRun {
                len: len - position,
                ..base
            });
        }
        (runs, font_size, line_height)
    }

    fn text_params(&self, window: &Window, cx: &App) -> (Vec<TextRun>, Pixels, Pixels) {
        self.text_params_with(window, cx, |_| false)
    }

    /// Width of the text on one line per hard line break, with its styles.
    pub fn natural_width(&self, window: &mut Window, cx: &App) -> Pixels {
        let (runs, font_size, line_height) = self.text_params(window, cx);
        window
            .text_system()
            .shape_text(self.text.clone(), font_size, &runs, None, None)
            .map(|lines| {
                lines
                    .iter()
                    .map(|line| line.size(line_height).width)
                    .fold(px(0.), Pixels::max)
            })
            .unwrap_or_default()
    }

    fn shape_with(
        &self,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &App,
        suppress_inline_code: impl Fn(usize) -> bool,
    ) -> Option<(TextLayout, Pixels)> {
        let (runs, font_size, line_height) =
            self.text_params_with(window, cx, suppress_inline_code);
        let lines = shape_lines(
            &self.text,
            font_size,
            &runs,
            width,
            self.wrap_when_wider,
            window,
        );
        Some((TextLayout::new(lines?, line_height), font_size))
    }
}

/// Shapes `text` wrapped at `width`. With `wrap_when_wider`, text whose
/// shaped lines fit the width stays unwrapped.
fn shape_lines(
    text: &SharedString,
    font_size: Pixels,
    runs: &[TextRun],
    width: Option<Pixels>,
    wrap_when_wider: bool,
    window: &mut Window,
) -> Option<Vec<gpui::WrappedLine>> {
    let text_system = window.text_system();
    if wrap_when_wider && let Some(width) = width {
        let unwrapped = text_system
            .shape_text(text.clone(), font_size, runs, None, None)
            .ok()?;
        if unwrapped
            .iter()
            .all(|line| line.unwrapped_layout.width <= width + px(0.5))
        {
            return Some(unwrapped.into_vec());
        }
    }
    text_system
        .shape_text(text.clone(), font_size, runs, width, None)
        .ok()
        .map(|lines| lines.into_vec())
}

/// What a plain click on a span opens.
#[derive(Clone)]
enum ClickTarget {
    Link(SharedString),
    Mention(SharedString),
}

/// Optically scales inline monospace runs inside proportional prose so their
/// taller x-height harmonizes with CJK/Latin body text (~88% for normal tokens,
/// easing gently upward for very long paths so horizontal spacing stays even).
fn scaled_code_font_size(body_font_size: Pixels, label_char_count: usize) -> Pixels {
    let base_ratio = 0.925_f32;
    let ratio = if label_char_count <= 22 {
        base_ratio
    } else {
        let excess = (label_char_count - 22) as f32;
        (base_ratio + (excess / (excess + 36.0)) * 0.035).min(0.96)
    };
    (body_font_size * ratio).max(px(10.))
}

/// A single-line inline code or file-reference span re-shaped at an optically
/// harmonized monospace size and centered inside its reserved slot.
struct ScaledInlineSpan {
    range: Range<usize>,
    label: SharedString,
    font_size: Pixels,
    run: TextRun,
    normal_line: ShapedLine,
    hover_underline: Option<UnderlineStyle>,
    text_origin: Point<Pixels>,
    pill_bounds: Bounds<Pixels>,
    pill_bg: Option<Hsla>,
    hover_pill_bg: Option<Hsla>,
    icon: Option<(Bounds<Pixels>, Arc<RenderImage>)>,
}

/// Hover backdrop quads for clickable spans that are painted by the main layout
/// (plain markdown links and rare multi-line wrapped code links).
struct HoverRegion {
    range: Range<usize>,
    rects: Vec<Bounds<Pixels>>,
    bg: Hsla,
}

pub struct PrepaintState {
    layout: Option<Rc<TextLayout>>,
    hitbox: Hitbox,
    selections: Vec<PaintQuad>,
    /// Find matches and fallback multi-line code pills, painted under the text.
    marks: Vec<PaintQuad>,
    /// Optically scaled single-line inline code & file-ref spans.
    scaled_spans: Vec<ScaledInlineSpan>,
    /// Hover highlight regions for non-scaled links/refs.
    hover_regions: Vec<HoverRegion>,
    /// Material file-type icons for fallback multi-line file-ref spans.
    inline_icons: Vec<(Bounds<Pixels>, Arc<RenderImage>)>,
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let (runs, font_size, line_height) = self.text_params(window, cx);
        let text = self.text.clone();
        let no_wrap = self.no_wrap;
        let wrap_when_wider = self.wrap_when_wider;
        let mut style = Style::default();
        if no_wrap {
            // Natural width; a scrolling parent shows what does not fit.
            style.flex_shrink = 0.;
        } else {
            style.size.width = relative(1.).into();
            if wrap_when_wider {
                // Let short table cells own the blank space under their text.
                style.flex_grow = 1.;
            }
        }
        let layout_id =
            window.request_measured_layout(style, move |known, available, window, _cx| {
                let width = if no_wrap {
                    None
                } else {
                    known.width.or(match available.width {
                        AvailableSpace::Definite(width) => Some(width),
                        _ => None,
                    })
                };
                let lines = shape_lines(&text, font_size, &runs, width, wrap_when_wider, window)
                    .unwrap_or_default();
                let height = lines
                    .iter()
                    .map(|line| line.size(line_height).height)
                    .fold(px(0.), |total, height| total + height)
                    .max(line_height);
                let width = width.unwrap_or_else(|| {
                    lines
                        .iter()
                        .map(|line| line.size(line_height).width)
                        .fold(px(0.), Pixels::max)
                });
                size(width, height)
            });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let wrap_width = (!self.no_wrap).then_some(bounds.size.width);
        let has_inline_code = self.spans.iter().any(|(_, span)| span.code);
        let shaped = self.shape_with(wrap_width, window, cx, |_| has_inline_code);
        let (mut layout, body_font_size) = match shaped {
            Some((layout, font_size)) => (Some(Rc::new(layout)), font_size),
            None => (None, px(14.)),
        };
        // Dragging uses the full cell, but clicks must not follow a link below its label.
        let mut text_bounds = bounds;
        if let Some(layout) = &layout {
            text_bounds.size.height = bounds.size.height.min(layout.height);
        }
        let hitbox = window.insert_hitbox(text_bounds, HitboxBehavior::Normal);
        let mut selections = Vec::new();
        if let (Some(layout), Some(range)) = (&layout, self.selection.read(cx).range_in(self)) {
            let range = range.start.min(self.text.len())..range.end.min(self.text.len());
            let color = cx.theme().colors.markdown.selection_bg;
            for rect in range_rects(&self.text, layout, range, bounds) {
                selections.push(fill(rect, color));
            }
        }
        let mut found = Vec::new();
        let mut marks = Vec::new();
        let mut scaled_spans = Vec::new();
        let mut hover_regions = Vec::new();
        let mut inline_icons = Vec::new();

        if let Some(current_layout) = layout.clone() {
            let colors = cx.theme().colors.clone();
            let is_dark = cx.theme().is_dark();
            let code_pill_bg = colors.markdown.inline_code_bg;
            let link_color = colors.markdown.link;
            let hover_link_bg = link_color.opacity(if is_dark { 0.14 } else { 0.08 });
            let settings = Settings::get(cx);
            let code_font = settings.buffer_font_family.clone();
            let mut base_style = window.text_style();
            base_style.font_family = code_font;
            let base_code_font = base_style.font();

            let mut wrapped_code_indices = Vec::new();

            for (span_index, (range, span)) in self.spans.iter().enumerate() {
                if range.is_empty() {
                    continue;
                }
                let clamped = range.start.min(self.text.len())..range.end.min(self.text.len());
                if clamped.is_empty() {
                    continue;
                }
                let is_link_like = span.mention.is_some() || span.link.is_some();

                if span.code {
                    let rects = range_rects(&self.text, &current_layout, clamped.clone(), bounds);
                    if rects.len() == 1 {
                        let rect = rects[0];
                        let raw_slice = &self.text[clamped.clone()];
                        let has_icon_spacer = span.file_icon.is_some()
                            && raw_slice.starts_with(INLINE_ICON_SPACER);
                        let label_str = if has_icon_spacer {
                            &raw_slice[INLINE_ICON_SPACER.len()..]
                        } else {
                            raw_slice
                        };
                        let scaled_size =
                            scaled_code_font_size(body_font_size, label_str.chars().count());
                        let mut font = base_code_font.clone();
                        if span.bold {
                            font.weight = FontWeight::BOLD;
                        }
                        if span.italic {
                            font.style = FontStyle::Italic;
                        }
                        let text_color = if is_link_like {
                            span.color.unwrap_or(link_color)
                        } else if let Some(color) = span.color {
                            color
                        } else if span.bold {
                            colors.text
                        } else {
                            colors.markdown.inline_code
                        };
                        let normal_underline =
                            (is_link_like && span.background.is_none()).then(|| UnderlineStyle {
                                thickness: px(1.),
                                color: Some(text_color.opacity(0.32)),
                                wavy: false,
                            });
                        let hover_underline = is_link_like.then(|| UnderlineStyle {
                            thickness: px(1.),
                            color: Some(text_color.opacity(0.78)),
                            wavy: false,
                        });
                        let strikethrough = span.strike.then(|| StrikethroughStyle {
                            thickness: px(1.),
                            color: Some(text_color),
                        });
                        let label: SharedString = label_str.to_string().into();
                        let run = TextRun {
                            len: label.len(),
                            font,
                            color: text_color,
                            background_color: None,
                            underline: normal_underline,
                            strikethrough,
                        };
                        let normal_line = window.text_system().shape_line(
                            label.clone(),
                            scaled_size,
                            std::slice::from_ref(&run),
                            None,
                        );
                        let icon_image = has_icon_spacer.then_some(span.file_icon).flatten().and_then(
                            |stem| crate::ui::file_icon::render_image_for_stem(stem, is_dark, cx),
                        );
                        let icon_side = (scaled_size * 1.04).clamp(px(11.), px(13.5));
                        let icon_gap = px(3.);
                        let icon_reserve = if icon_image.is_some() {
                            icon_side + icon_gap
                        } else {
                            px(0.)
                        };
                        let content_width = icon_reserve + normal_line.width;
                        let content_left =
                            rect.left() + ((rect.size.width - content_width) * 0.5).max(px(0.));
                        let text_origin = point(content_left + icon_reserve, rect.top());
                        let icon = icon_image.map(|image| {
                            let icon_origin = point(
                                content_left,
                                rect.top() + (rect.size.height - icon_side) * 0.5,
                            );
                            (Bounds::new(icon_origin, size(icon_side, icon_side)), image)
                        });

                        let pad_outer_left = if clamped.start == 0
                            || self.text[..clamped.start]
                                .chars()
                                .next_back()
                                .is_some_and(char::is_whitespace)
                        {
                            px(2.5)
                        } else {
                            px(0.5)
                        };
                        let pad_outer_right = if clamped.end >= self.text.len()
                            || self.text[clamped.end..]
                                .chars()
                                .next()
                                .is_some_and(char::is_whitespace)
                        {
                            px(2.5)
                        } else {
                            px(0.5)
                        };
                        let inner_pad = if is_link_like { px(3.5) } else { px(4.) };
                        let pill_left =
                            (content_left - inner_pad).max(rect.left() - pad_outer_left);
                        let pill_right = (content_left + content_width + inner_pad)
                            .min(rect.right() + pad_outer_right);
                        let v_inset =
                            ((rect.size.height - scaled_size) * 0.22).clamp(px(1.), px(2.5));
                        let pill_bounds = Bounds::from_corners(
                            point(pill_left, rect.top() + v_inset),
                            point(pill_right, rect.bottom() - v_inset),
                        );
                        let (pill_bg, hover_pill_bg) = if is_link_like {
                            // Option C: borderless & airy by default; subtle tint on hover,
                            // while preserving explicit resting background tints (e.g. user @file pills).
                            (span.background, Some(hover_link_bg))
                        } else {
                            (Some(code_pill_bg), None)
                        };
                        scaled_spans.push(ScaledInlineSpan {
                            range: range.clone(),
                            label,
                            font_size: scaled_size,
                            run,
                            normal_line,
                            hover_underline,
                            text_origin,
                            pill_bounds,
                            pill_bg,
                            hover_pill_bg,
                            icon,
                        });
                    } else {
                        // Rare multi-line wrapped inline code span: fall back to
                        // main layout painting so wrapping stays seamless.
                        wrapped_code_indices.push(span_index);
                        let v_inset = (current_layout.line_height * 0.10).min(px(2.));
                        let pill_rects: Vec<Bounds<Pixels>> = rects
                            .into_iter()
                            .map(|rect| {
                                Bounds::from_corners(
                                    point(rect.left() - px(2.), rect.top() + v_inset),
                                    point(rect.right() + px(2.), rect.bottom() - v_inset),
                                )
                            })
                            .collect();
                        if is_link_like {
                            if let Some(bg) = span.background {
                                for pill in &pill_rects {
                                    marks.push(fill(*pill, bg).corner_radii(px(4.5)));
                                }
                            }
                            hover_regions.push(HoverRegion {
                                range: range.clone(),
                                rects: pill_rects,
                                bg: hover_link_bg,
                            });
                        } else {
                            for pill in pill_rects {
                                marks.push(fill(pill, code_pill_bg).corner_radii(px(4.5)));
                            }
                        }
                        if let Some(stem) = span.file_icon
                            && self
                                .text
                                .get(clamped.clone())
                                .is_some_and(|slice| slice.starts_with(INLINE_ICON_SPACER))
                        {
                            let spacer_range =
                                clamped.start..(clamped.start + INLINE_ICON_SPACER.len());
                            if let Some(rect) =
                                range_rects(&self.text, &current_layout, spacer_range, bounds)
                                    .into_iter()
                                    .next()
                                && let Some(image) =
                                    crate::ui::file_icon::render_image_for_stem(stem, is_dark, cx)
                            {
                                let side = (rect.size.width * 0.85)
                                    .min(rect.size.height * 0.80)
                                    .clamp(px(11.), px(14.));
                                let icon_origin = point(
                                    rect.left() + px(1.),
                                    rect.top() + (rect.size.height - side) * 0.5,
                                );
                                inline_icons
                                    .push((Bounds::new(icon_origin, size(side, side)), image));
                            }
                        }
                    }
                } else if span.link.is_some() {
                    let rects = range_rects(&self.text, &current_layout, clamped, bounds);
                    let v_inset = (current_layout.line_height * 0.10).min(px(2.));
                    let pill_rects: Vec<Bounds<Pixels>> = rects
                        .into_iter()
                        .map(|rect| {
                            Bounds::from_corners(
                                point(rect.left() - px(2.), rect.top() + v_inset),
                                point(rect.right() + px(2.), rect.bottom() - v_inset),
                            )
                        })
                        .collect();
                    if let Some(bg) = span.background {
                        for pill in &pill_rects {
                            marks.push(fill(*pill, bg).corner_radii(px(4.5)));
                        }
                    }
                    hover_regions.push(HoverRegion {
                        range: range.clone(),
                        rects: pill_rects,
                        bg: hover_link_bg,
                    });
                } else if span.mention.is_some() && span.file_icon.is_some() {
                    let rects = range_rects(&self.text, &current_layout, clamped.clone(), bounds);
                    let v_inset = (current_layout.line_height * 0.10).min(px(2.));
                    let pill_rects: Vec<Bounds<Pixels>> = rects
                        .into_iter()
                        .map(|rect| {
                            Bounds::from_corners(
                                point(rect.left() - px(2.), rect.top() + v_inset),
                                point(rect.right() + px(2.), rect.bottom() - v_inset),
                            )
                        })
                        .collect();
                    if let Some(bg) = span.background {
                        for pill in &pill_rects {
                            marks.push(fill(*pill, bg).corner_radii(px(4.5)));
                        }
                    }
                    hover_regions.push(HoverRegion {
                        range: range.clone(),
                        rects: pill_rects,
                        bg: hover_link_bg,
                    });
                    if let Some(stem) = span.file_icon
                        && self
                            .text
                            .get(clamped.clone())
                            .is_some_and(|slice| slice.starts_with(INLINE_ICON_SPACER))
                    {
                        let spacer_range =
                            clamped.start..(clamped.start + INLINE_ICON_SPACER.len());
                        if let Some(rect) =
                            range_rects(&self.text, &current_layout, spacer_range, bounds)
                                .into_iter()
                                .next()
                            && let Some(image) =
                                crate::ui::file_icon::render_image_for_stem(stem, is_dark, cx)
                        {
                            let side = (rect.size.width * 0.85)
                                .min(rect.size.height * 0.80)
                                .clamp(px(11.), px(14.));
                            let icon_origin = point(
                                rect.left() + px(1.),
                                rect.top() + (rect.size.height - side) * 0.5,
                            );
                            inline_icons.push((Bounds::new(icon_origin, size(side, side)), image));
                        }
                    }
                }
            }

            if !wrapped_code_indices.is_empty()
                && let Some((fallback_layout, _)) =
                    self.shape_with(wrap_width, window, cx, |idx| {
                        !wrapped_code_indices.contains(&idx)
                    })
            {
                layout = Some(Rc::new(fallback_layout));
            }
        }
        if let Some(layout) = &layout
            && let Some(find) = &self.selection.read(cx).find
        {
            let warning = cx.theme().colors.warning;
            for range in find_matches(&self.text, &find.needle) {
                let current = find
                    .current
                    .as_ref()
                    .is_some_and(|(key, start)| *key == self.key && *start == range.start);
                let color = warning.opacity(if current { 0.6 } else { 0.25 });
                let rects = range_rects(&self.text, layout, range.clone(), bounds);
                if let Some(first) = rects.first() {
                    found.push(FoundMatch {
                        key: self.key.clone(),
                        start: range.start,
                        bounds: *first,
                    });
                }
                for rect in rects {
                    found_quads_push(&mut marks, rect, color, current, warning);
                }
            }
        }
        if !found.is_empty() {
            self.selection
                .update(cx, |selection, _| selection.found.extend(found));
        }
        PrepaintState {
            layout,
            hitbox,
            selections,
            marks,
            scaled_spans,
            hover_regions,
            inline_icons,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(layout) = prepaint.layout.clone() else {
            window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
            return;
        };
        let origin = bounds.origin;
        let targets: Rc<[(Range<usize>, ClickTarget)]> = self
            .spans
            .iter()
            .filter_map(|(range, span)| {
                let target = match (&span.mention, &span.link) {
                    (Some(mention), _) => ClickTarget::Mention(mention.clone()),
                    (None, Some((_, url))) => ClickTarget::Link(url.clone()),
                    (None, None) => return None,
                };
                Some((range.clone(), target))
            })
            .collect();
        let has_targets = !targets.is_empty();
        let target_range_at = {
            let layout = layout.clone();
            let targets = targets.clone();
            move |position: Point<Pixels>| -> Option<Range<usize>> {
                let offset = layout.character_at_position(position - origin)?;
                targets
                    .iter()
                    .find(|(range, _)| range.contains(&offset))
                    .map(|(range, _)| range.clone())
            }
        };
        let target_at = {
            let layout = layout.clone();
            move |position: Point<Pixels>| {
                let offset = layout.character_at_position(position - origin)?;
                targets
                    .iter()
                    .find(|(range, _)| range.contains(&offset))
                    .map(|(_, target)| target.clone())
            }
        };
        // A hand over links, as in Zed, but not while selecting across them.
        let selecting = {
            let selection = self.selection.read(cx);
            selection.dragging && !selection.range().is_empty()
        };
        let hovered_range = if has_targets && !selecting && prepaint.hitbox.is_hovered(window) {
            target_range_at(window.mouse_position())
        } else {
            None
        };
        window.set_cursor_style(
            if hovered_range.is_some() {
                CursorStyle::PointingHand
            } else {
                CursorStyle::IBeam
            },
            &prepaint.hitbox,
        );
        if let Some((group, start)) = &self.group {
            group.blocks.borrow_mut().push(GroupBlock {
                start: *start,
                len: self.text.len(),
                bounds,
                layout: layout.clone(),
            });
        }
        for mark in prepaint.marks.drain(..) {
            window.paint_quad(mark);
        }
        for region in prepaint.hover_regions.drain(..) {
            if hovered_range.as_ref() == Some(&region.range) {
                for rect in region.rects {
                    window.paint_quad(fill(rect, region.bg).corner_radii(px(4.5)));
                }
            }
        }
        for span in &prepaint.scaled_spans {
            let is_hovered = hovered_range.as_ref() == Some(&span.range);
            let bg = if is_hovered {
                span.hover_pill_bg.or(span.pill_bg)
            } else {
                span.pill_bg
            };
            if let Some(bg) = bg {
                window.paint_quad(fill(span.pill_bounds, bg).corner_radii(px(4.5)));
            }
        }
        for (line, top) in layout.lines.iter().zip(&layout.line_tops) {
            if !self.spans.is_empty() {
                line.paint_background(
                    bounds.origin + point(px(0.), *top),
                    layout.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
            if let Err(error) = line.paint(
                bounds.origin + point(px(0.), *top),
                layout.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            ) {
                eprintln!("pi-gpui: failed to paint text: {error}");
            }
        }

        for span in prepaint.scaled_spans.drain(..) {
            let is_hovered = hovered_range.as_ref() == Some(&span.range);
            if is_hovered && let Some(hover_ul) = span.hover_underline {
                let mut hover_run = span.run;
                hover_run.underline = Some(hover_ul);
                let hover_line = window.text_system().shape_line(
                    span.label,
                    span.font_size,
                    std::slice::from_ref(&hover_run),
                    None,
                );
                let _ = hover_line.paint(
                    span.text_origin,
                    layout.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            } else {
                let _ = span.normal_line.paint(
                    span.text_origin,
                    layout.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if let Some((icon_bounds, image)) = span.icon {
                let _ = window.paint_image(
                    icon_bounds,
                    icon_bounds,
                    Corners::all(px(0.)),
                    image,
                    0,
                    false,
                );
            }
        }

        for (icon_bounds, image) in prepaint.inline_icons.drain(..) {
            let _ = window.paint_image(
                icon_bounds,
                icon_bounds,
                Corners::all(px(0.)),
                image,
                0,
                false,
            );
        }

        // Over the text, so code backgrounds do not hide it.
        for selection in prepaint.selections.drain(..) {
            window.paint_quad(selection);
        }

        let hitbox = prepaint.hitbox.clone();
        let selection = self.selection.clone();
        let key = self.key.clone();
        let text = self.text.clone();
        window.on_mouse_event({
            let layout = layout.clone();
            let selection = selection.clone();
            let key = key.clone();
            let group = self.group.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                if hitbox.is_hovered(window) {
                    let offset = layout.offset_for_position(event.position - origin);
                    let focus = selection.update(cx, |selection, cx| {
                        selection.begin(
                            key.clone(),
                            text.clone(),
                            group.as_ref(),
                            offset,
                            event.click_count,
                        );
                        if event.click_count >= 2 && !selection.range().is_empty() {
                            selection.anchor_point = Some(event.position);
                        }
                        cx.notify();
                        selection.copy_focus.clone()
                    });
                    window.focus(&focus, cx);
                } else {
                    // A click elsewhere ends this block's selection. If the click
                    // started a selection in another block, that block owns it now.
                    selection.update(cx, |selection, cx| {
                        if selection.block.as_ref() == Some(&key) {
                            selection.clear(cx);
                        }
                    });
                }
            }
        });
        window.on_mouse_event({
            let layout = layout.clone();
            let selection = selection.clone();
            let key = key.clone();
            let group = self.group.clone();
            move |event: &MouseMoveEvent, phase, _window, cx| {
                if phase != DispatchPhase::Bubble || event.pressed_button != Some(MouseButton::Left)
                {
                    return;
                }
                let dragging_here = {
                    let selection = selection.read(cx);
                    selection.dragging && selection.block.as_ref() == Some(&key)
                };
                if dragging_here {
                    let offset = match &group {
                        Some((group, _)) => {
                            let Some(offset) = group.offset_for_position(event.position) else {
                                return;
                            };
                            offset
                        }
                        None => layout.offset_for_position(event.position - origin),
                    };
                    selection.update(cx, |selection, cx| {
                        if selection.head != offset {
                            selection.head = offset;
                            if let Some((group, _)) = &group {
                                selection.text = group.text.clone();
                            }
                            cx.notify();
                        }
                    });
                }
            }
        });
        if has_targets {
            window.on_mouse_event({
                let hitbox = prepaint.hitbox.clone();
                let selection = selection.clone();
                let target_range_at = target_range_at.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || event.pressed_button.is_some() {
                        return;
                    }
                    let next_hovered = if hitbox.is_hovered(window) {
                        target_range_at(event.position)
                    } else {
                        None
                    };
                    if next_hovered != hovered_range {
                        selection.update(cx, |_, cx| cx.notify());
                    }
                }
            });
        }
        let hitbox = prepaint.hitbox.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let clicked = selection.update(cx, |selection, cx| {
                let owned = selection.block.as_ref() == Some(&key);
                let clicked = owned && selection.dragging && selection.range().is_empty();
                if owned {
                    selection.dragging = false;
                    if !selection.range().is_empty() {
                        selection.anchor_point = Some(event.position);
                        cx.notify();
                    }
                }
                clicked
            });
            // A click that selected nothing follows a link under the pointer.
            if clicked && has_targets && hitbox.is_hovered(window) {
                match target_at(event.position) {
                    Some(ClickTarget::Link(url)) => {
                        let base = selection.read(cx).link_base.clone();
                        match file_elsewhere(&url, base.as_deref()) {
                            Some(mention) => selection.update(cx, |_, cx| {
                                cx.emit(SelectionEvent::OpenMention(mention));
                            }),
                            None => open_link(&url, base.as_deref(), cx),
                        }
                    }
                    Some(ClickTarget::Mention(mention)) => selection.update(cx, |_, cx| {
                        cx.emit(SelectionEvent::OpenMention(mention));
                    }),
                    None => {}
                }
            }
        });
    }
}

/// The rectangles, one per line, that cover `range` of a laid-out text.
fn range_rects(
    text: &str,
    layout: &TextLayout,
    range: Range<usize>,
    bounds: Bounds<Pixels>,
) -> Vec<Bounds<Pixels>> {
    let mut rects = Vec::new();
    if range.is_empty() {
        return rects;
    }
    let mut start = layout.position_for_offset(range.start);
    let end = layout.position_for_offset(range.end);
    let line_height = layout.line_height;
    // An offset at a soft wrap is reported at the end of the line above;
    // the range itself starts on the next line.
    if let Some(first) = text.get(range.start..).and_then(|rest| rest.chars().next()) {
        let after = layout.position_for_offset(range.start + first.len_utf8());
        if after.y > start.y {
            start = point(px(0.), after.y);
        }
    }
    let mut row_top = start.y;
    while row_top <= end.y {
        let left = if row_top == start.y { start.x } else { px(0.) };
        let right = if row_top == end.y {
            end.x
        } else {
            bounds.size.width
        };
        if right > left {
            rects.push(Bounds::from_corners(
                bounds.origin + point(left, row_top),
                bounds.origin + point(right, row_top + line_height),
            ));
        }
        row_top += line_height;
    }
    rects
}

/// A found match: filled, and the selected one also outlined.
fn found_quads_push(
    quads: &mut Vec<PaintQuad>,
    rect: Bounds<Pixels>,
    color: Hsla,
    current: bool,
    border: Hsla,
) {
    let mut quad = fill(rect, color);
    if current {
        quad = quad.border_widths(px(1.)).border_color(border);
    }
    quads.push(quad);
}

/// Where `needle` (lowercased characters) occurs in `text`, ignoring case,
/// as byte ranges of `text` that do not overlap.
pub fn find_matches(text: &str, needle: &[char]) -> Vec<Range<usize>> {
    let mut matches = Vec::new();
    if needle.is_empty() {
        return matches;
    }
    let mut from = 0;
    let mut spacer_end = 0;
    for (start, _) in text.char_indices() {
        if start < from || start < spacer_end {
            continue;
        }
        if text[start..].starts_with(INLINE_ICON_SPACER) {
            spacer_end = start + INLINE_ICON_SPACER.len();
            continue;
        }
        let mut wanted = needle.iter();
        let mut end = None;
        let mut cursor = start;
        'chars: while cursor < text.len() {
            if text[cursor..].starts_with(INLINE_ICON_SPACER) {
                cursor += INLINE_ICON_SPACER.len();
                continue;
            }
            let Some(ch) = text[cursor..].chars().next() else {
                break;
            };
            let next_cursor = cursor + ch.len_utf8();
            for lower in ch.to_lowercase() {
                match wanted.next() {
                    Some(&want) if want == lower => {}
                    Some(_) => break 'chars,
                    None => break 'chars,
                }
            }
            if wanted.len() == 0 {
                end = Some(next_cursor);
                break;
            }
            cursor = next_cursor;
        }
        if let Some(end) = end {
            matches.push(start..end);
            from = end;
        }
    }
    matches
}

/// Opens a link from an answer. Web and mail links go to the browser. Anything
/// else is a file: `file://` URLs, absolute paths, `~/...` and paths relative
/// to the project, optionally with a `#anchor` or a `:line` suffix. macOS
/// cannot open a bare path as a URL (error -50), so files open with the
/// system's default app.
pub fn open_link(link: &str, base: Option<&Path>, cx: &App) {
    let link = link.trim();
    let scheme = link
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    match scheme.as_deref() {
        Some("http" | "https" | "mailto") => return cx.open_url(link),
        Some("file") => {}
        // Other schemes (`vscode:`, `zed:`...) but not Windows-like `C:` or `src/a.rs:12`.
        Some(scheme)
            if scheme.len() > 1
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
                && !link.contains(' ')
                && link[scheme.len() + 1..].starts_with("//") =>
        {
            return cx.open_url(link);
        }
        _ => {}
    }
    if base.is_some_and(crate::remote_path::is_remote) {
        return;
    }
    match resolve_file_link(link, base) {
        Some(path) => cx.open_with_system(&path),
        None => eprintln!("pi-gpui: link target not found: {link}"),
    }
}

/// A link to a file in an answer of a pi on another machine, as a mention:
/// it opens in the app like one. Never as a file of this computer.
fn file_elsewhere(link: &str, base: Option<&Path>) -> Option<SharedString> {
    if !base.is_some_and(crate::remote_path::is_remote) {
        return None;
    }
    let link = link.trim();
    let link = link.strip_prefix("file://").unwrap_or(link);
    if link.contains("://") || link.starts_with("mailto:") {
        return None;
    }
    let path = percent_decode(link.split('#').next().unwrap_or(link));
    Some(format!("@\"{path}\"").into())
}

fn resolve_file_link(link: &str, base: Option<&Path>) -> Option<PathBuf> {
    let raw = link.strip_prefix("file://").unwrap_or(link);
    let raw = raw.split('#').next().unwrap_or(raw);
    let decoded = percent_decode(raw);
    let mut candidates = vec![decoded.clone()];
    // `src/main.rs:12` or `src/main.rs:12:5`.
    let mut trimmed = decoded.as_str();
    for _ in 0..2 {
        match trimmed.rsplit_once(':') {
            Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => {
                trimmed = head;
                candidates.push(trimmed.to_string());
            }
            _ => break,
        }
    }
    candidates.into_iter().find_map(|candidate| {
        let path = if let Some(rest) = candidate.strip_prefix("~/") {
            crate::sessions::home_directory()?.join(rest)
        } else if Path::new(&candidate).is_absolute() {
            PathBuf::from(&candidate)
        } else {
            base?.join(&candidate)
        };
        path.exists().then_some(path)
    })
}

/// `%20` and friends; invalid sequences stay as they are.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(byte) = text
                .get(index + 1..index + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Message and code text reach a block as exact or inherited pixels and
    /// must look the same at every interface scale; a named size is
    /// interface text and is scaled, once.
    #[test]
    fn only_a_named_size_follows_the_interface_scale() {
        let at = |scale: f32| Settings {
            ui_font_scale: scale,
            ..Settings::default()
        };
        let message = (px(14.), px(21.));
        let code = TextSize::Exact {
            font_size: px(12.),
            line_height: px(19.),
        };
        for scale in [0.8, 1., 1.2, 2.] {
            let settings = at(scale);
            // A message of your own inherits the chat's text size.
            assert_eq!(TextSize::Inherited.resolve(message, &settings), message);
            assert_eq!(code.resolve(message, &settings), (px(12.), px(19.)));
        }
        let small = TextSize::Label(LabelSize::Small);
        assert_eq!(small.resolve(message, &at(1.)), (px(12.), px(17.)));
        assert_eq!(small.resolve(message, &at(2.)), (px(24.), px(34.)));
    }

    #[test]
    fn selection_across_blocks_keeps_partial_ends_and_whole_middle() {
        let group =
            SelectionGroup::new("message", "До списка\nпункт\nlet x = 1;\nx += 1;\n".into());
        let intro = "До списка";
        let item = "пункт";
        let code = "let x = 1;\nx += 1;";
        let intro_start = group.append(intro);
        let item_start = group.append(item);
        let code_start = group.append(code);
        let range = intro_start + "До ".len()..code_start + "let x".len();

        assert_eq!(&group.text[range.clone()], "списка\nпункт\nlet x");
        assert_eq!(
            range_in_block(range.clone(), intro_start, intro.len()),
            "До ".len()..intro.len()
        );
        assert_eq!(
            range_in_block(range.clone(), item_start, item.len()),
            0..item.len()
        );
        assert_eq!(
            range_in_block(range, code_start, code.len()),
            0.."let x".len()
        );
    }

    #[test]
    fn streaming_keeps_appends_but_invalidates_shifted_selection() {
        let previous = "[x]\nabcdef\n";
        assert!(preserves_prefix(previous, "[x]\nabcdef more\n", 7));
        assert!(!preserves_prefix(previous, "x\nabcdef\n", 7));
        assert!(!preserves_prefix(previous, "x\nabcdef\n", 10));
        assert!(!preserves_prefix("[x][id] xxxxx x", "x xxxxx x", 9));
    }

    #[test]
    fn dragging_below_short_cell_stays_in_its_column() {
        let group = SelectionGroup::new("message", "left\nright\n".into());
        for (text, x, height) in [("left", 0., 10.), ("right", 100., 30.)] {
            group.blocks.borrow_mut().push(GroupBlock {
                start: group.append(text),
                len: text.len(),
                bounds: Bounds::new(point(px(x), px(0.)), size(px(100.), px(30.))),
                layout: Rc::new(TextLayout::new(Vec::new(), px(height))),
            });
        }
        assert_eq!(group.offset_for_position(point(px(20.), px(20.))), Some(4));
        assert_eq!(group.offset_for_position(point(px(120.), px(20.))), Some(5));
    }

    #[test]
    fn dragging_between_blocks_snaps_to_the_nearest_text_edge() {
        let group = SelectionGroup::new("message", "first\nsecond\n".into());
        let layout = Rc::new(TextLayout::new(Vec::new(), px(10.)));
        for (text, x, y) in [("first", 0., 0.), ("second", 20., 20.)] {
            group.blocks.borrow_mut().push(GroupBlock {
                start: group.append(text),
                len: text.len(),
                bounds: Bounds::new(point(px(x), px(y)), size(px(100.), px(10.))),
                layout: layout.clone(),
            });
        }

        assert_eq!(group.offset_for_position(point(px(1.), px(13.))), Some(5));
        assert_eq!(group.offset_for_position(point(px(1.), px(18.))), Some(6));
        assert_eq!(group.offset_for_position(point(px(1.), px(40.))), Some(12));
    }

    #[test]
    fn find_ignores_case_and_keeps_byte_ranges() {
        let needle =
            |text: &str| -> Vec<char> { text.chars().flat_map(char::to_lowercase).collect() };
        assert_eq!(
            find_matches("Foo foo FOO", &needle("foo")),
            [0..3, 4..7, 8..11]
        );
        assert_eq!(find_matches("aaaa", &needle("aa")), [0..2, 2..4]);
        assert_eq!(
            find_matches("Привет, ПРИВЕТ", &needle("привет")),
            [0..12, 14..26]
        );
        assert_eq!(
            find_matches("Straße", &needle("SSE")),
            Vec::<Range<usize>>::new()
        );
        assert_eq!(find_matches("abc", &needle("")), Vec::<Range<usize>>::new());
        assert_eq!(
            find_matches("ab", &needle("abc")),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    fn file_links_resolve_like_paths() {
        let root = std::env::temp_dir().join(format!("pi-gpui-links-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs")).expect("dir");
        let file = root.join("docs/my cv.pdf");
        std::fs::write(&file, b"x").expect("file");

        assert_eq!(
            resolve_file_link("docs/my cv.pdf", Some(&root)),
            Some(file.clone())
        );
        assert_eq!(
            resolve_file_link("docs/my%20cv.pdf", Some(&root)),
            Some(file.clone())
        );
        let absolute = format!("file://{}", file.display()).replace(' ', "%20");
        assert_eq!(resolve_file_link(&absolute, None), Some(file.clone()));
        assert_eq!(
            resolve_file_link(&format!("{}:12", file.display()), None),
            Some(file.clone())
        );
        assert_eq!(
            resolve_file_link("docs/my cv.pdf#page=2", Some(&root)),
            Some(file)
        );
        assert_eq!(resolve_file_link("docs/missing.pdf", Some(&root)), None);

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn strips_full_and_partial_inline_icon_spacers() {
        let sample = format!("Open {INLINE_ICON_SPACER}src/chat.rs and {INLINE_ICON_SPACER}Cargo.toml");
        assert_eq!(
            strip_inline_icon_spacers(&sample),
            "Open src/chat.rs and Cargo.toml"
        );
        // Partial drag starting inside spacer bytes
        let start_mid = &sample[5 + "\u{2060}".len()..];
        assert_eq!(
            strip_inline_icon_spacers(start_mid),
            "src/chat.rs and Cargo.toml"
        );
        let start_second_nbsp = &sample[5 + "\u{2060}\u{00A0}".len()..];
        assert_eq!(
            strip_inline_icon_spacers(start_second_nbsp),
            "src/chat.rs and Cargo.toml"
        );
        // Partial drag ending inside spacer bytes before second filename
        let cut = sample.rfind("Cargo.toml").unwrap() - "\u{00A0}\u{2060}".len();
        assert_eq!(
            strip_inline_icon_spacers(&sample[..cut]),
            "Open src/chat.rs and "
        );
        // Normal NBSP outside a spacer stays intact
        assert_eq!(strip_inline_icon_spacers("100\u{00A0}ms"), "100\u{00A0}ms");
    }

    #[test]
    fn find_matches_skips_inline_icon_spacer_across_phrase() {
        let text = format!("Edit {INLINE_ICON_SPACER}src/chat.rs now");
        let needle: Vec<char> = "edit src/chat.rs".chars().collect();
        let matches = find_matches(&text, &needle);
        assert_eq!(matches.len(), 1);
        assert_eq!(
            strip_inline_icon_spacers(&text[matches[0].clone()]),
            "Edit src/chat.rs"
        );
    }

    #[test]
    fn scaled_inline_code_harmonizes_short_tokens_and_eases_long_paths() {
        let body = px(14.);
        let short = scaled_code_font_size(body, "legacy/pi".chars().count());
        let medium = scaled_code_font_size(body, "src/ui/theme.rs:42".chars().count());
        let long = scaled_code_font_size(body, 60);
        assert_eq!(short, medium);
        assert!(short < body);
        assert!(long > short && long < body);
    }
}
