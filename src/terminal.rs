//! Integrated interactive PTY Terminal panel in the right dock (`⌘J`).
//!
//! Spawns the user's real shell (`$SHELL -l` on Unix, `cmd.exe` on Windows)
//! inside the active project workspace via `crate::pty::spawn_in`, dynamically
//! resizes the PTY (`SIGWINCH`) to match the dock panel's real character grid,
//! answers terminal queries (`CSI 6 n`, `CSI c`, `OSC 10/11`), renders
//! ANSI/256/TrueColor output, and forwards full keyboard input to the PTY.

mod vt;

use std::ffi::OsString;
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, HighlightStyle, Hsla,
    KeyDownEvent, MouseButton, ScrollHandle, StyledText, Task, UnderlineStyle, Window, canvas, div,
    px, rgba,
};

use crate::pty::{self, Child};
use crate::remote_path;
use crate::sessions;
use crate::settings::Settings;
use crate::ui::prelude::*;
use vt::{SpanStyle, TermColor, TerminalGrid, line_to_text_and_spans};

const DEFAULT_ROWS: u16 = 28;
const DEFAULT_COLS: u16 = 60;

pub enum TerminalEvent {
    Annotate { snippet: String },
}

impl EventEmitter<TerminalEvent> for TerminalPanel {}

struct SharedState {
    grid: TerminalGrid,
    exited: Option<Option<i32>>,
    dirty: bool,
    measured_size: Option<(u16, u16)>,
}

pub struct TerminalPanel {
    workspace: Option<PathBuf>,
    shared: Arc<Mutex<SharedState>>,
    input: Option<Arc<Mutex<File>>>,
    child: Option<Arc<Mutex<Child>>>,
    error: Option<String>,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
    _poll_task: Task<()>,
}

impl TerminalPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (fg, bg) = theme_rgb(cx);
        Self {
            workspace: None,
            shared: Arc::new(Mutex::new(SharedState {
                grid: TerminalGrid::new(DEFAULT_ROWS as usize, DEFAULT_COLS as usize, fg, bg),
                exited: None,
                dirty: false,
                measured_size: None,
            })),
            input: None,
            child: None,
            error: None,
            focus_handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _poll_task: Task::ready(()),
        }
    }

    /// Follows the active session's workspace. Starts a shell on first visibility
    /// or when switching to a different local project.
    pub fn set_workspace(&mut self, workspace: Option<PathBuf>, cx: &mut Context<Self>) {
        let local = workspace.filter(|path| !remote_path::is_remote(path));
        if self.workspace == local {
            return;
        }
        self.workspace = local;
        if self.input.is_some() {
            self.restart_shell(cx);
        } else {
            cx.notify();
        }
    }

    /// Ensures a shell is running when the Terminal panel becomes visible.
    pub fn ensure_started(&mut self, cx: &mut Context<Self>) {
        if self.workspace.is_some() && self.input.is_none() && self.error.is_none() {
            self.restart_shell(cx);
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut state) = self.shared.lock() {
            state.grid.clear_all();
        }
        cx.notify();
    }

    pub fn exit_status(&self) -> Option<Option<i32>> {
        self.shared.lock().ok().and_then(|s| s.exited)
    }

    pub fn restart_shell(&mut self, cx: &mut Context<Self>) {
        self.stop_shell();
        let Some(cwd) = self.workspace.clone() else {
            cx.notify();
            return;
        };
        let (fg, bg) = theme_rgb(cx);
        let (rows, cols) = self
            .shared
            .lock()
            .ok()
            .and_then(|s| s.measured_size)
            .unwrap_or((DEFAULT_ROWS, DEFAULT_COLS));
        let (program, args) = default_shell();
        let env = vec![
            ("TERM", OsString::from("xterm-256color")),
            ("COLORTERM", OsString::from("truecolor")),
        ];
        match pty::spawn_in(&program, &args, &env, Some(&cwd), rows, cols) {
            Ok(pty) => {
                self.error = None;
                let shared = Arc::new(Mutex::new(SharedState {
                    grid: TerminalGrid::new(rows as usize, cols as usize, fg, bg),
                    exited: None,
                    dirty: true,
                    measured_size: Some((rows, cols)),
                }));
                let input = Arc::new(Mutex::new(pty.input));
                let child = Arc::new(Mutex::new(pty.child));
                self.input = Some(input.clone());
                self.shared = shared.clone();
                self.child = Some(child.clone());

                let mut reader = pty.reader;
                #[allow(clippy::let_unit_value)]
                let keep_alive = pty.keep_alive;
                let reader_shared = shared.clone();
                let reader_input = input;
                let reader_child = child;
                std::thread::spawn(move || {
                    #[allow(clippy::let_unit_value)]
                    let _keep = keep_alive;
                    let mut buf = [0u8; 4096];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                let replies = if let Ok(mut state) = reader_shared.lock() {
                                    let replies = state.grid.feed(&buf[..n]);
                                    state.dirty = true;
                                    replies
                                } else {
                                    Vec::new()
                                };
                                if !replies.is_empty()
                                    && let Ok(mut writer) = reader_input.lock()
                                {
                                    for reply in replies {
                                        let _ = writer.write_all(&reply);
                                    }
                                    let _ = writer.flush();
                                }
                            }
                        }
                    }
                    let exit_code = reader_child.lock().ok().and_then(|mut c| match c.try_wait() {
                        pty::Status::Exited(code) => Some(code),
                        pty::Status::Running => None,
                    });
                    if let Ok(mut state) = reader_shared.lock() {
                        state.exited = Some(exit_code.flatten());
                        state.dirty = true;
                    }
                });

                self._poll_task = cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(33))
                            .await;
                        let changed = shared
                            .lock()
                            .map(|mut s| std::mem::take(&mut s.dirty))
                            .unwrap_or(false);
                        if changed
                            && this
                                .update(cx, |this, cx| {
                                    this.scroll.scroll_to_bottom();
                                    cx.notify();
                                })
                                .is_err()
                        {
                            return;
                        }
                        let done = shared.lock().is_ok_and(|s| s.exited.is_some());
                        if done {
                            return;
                        }
                    }
                });
            }
            Err(error) => {
                self.error = Some(error.to_string());
            }
        }
        cx.notify();
    }

    fn stop_shell(&mut self) {
        self._poll_task = Task::ready(());
        self.input = None;
        if let Some(child) = self.child.take()
            && let Ok(mut guard) = child.lock()
        {
            guard.kill();
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        if let Some(input) = &self.input
            && let Ok(mut writer) = input.lock()
        {
            let _ = writer.write_all(bytes);
            let _ = writer.flush();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.platform && keystroke.key == "v" {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                let bracketed = self
                    .shared
                    .lock()
                    .is_ok_and(|state| state.grid.bracketed_paste());
                if bracketed {
                    self.write_bytes(b"\x1b[200~");
                    self.write_bytes(text.as_bytes());
                    self.write_bytes(b"\x1b[201~");
                } else {
                    self.write_bytes(text.as_bytes());
                }
                cx.stop_propagation();
            }
            return;
        }
        if keystroke.modifiers.platform {
            return;
        }
        let app_cursor_keys = self
            .shared
            .lock()
            .is_ok_and(|state| state.grid.app_cursor_keys());
        if let Some(bytes) = encode_keystroke(keystroke, app_cursor_keys) {
            self.write_bytes(&bytes);
            cx.stop_propagation();
        }
    }
}

impl Drop for TerminalPanel {
    fn drop(&mut self) {
        self.stop_shell();
    }
}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let is_dark = cx.theme().is_dark();
        let (fg_rgb, bg_rgb) = theme_rgb(cx);
        let focused = self.focus_handle.is_focused(window);
        let settings = Settings::get(cx);
        let font = settings.buffer_font_family.clone();
        let font_px = f32::from(ui_px(12., cx));
        let line_px = f32::from(ui_px(17., cx));
        // Measure 10 monospace glyphs to eliminate subpixel drift across wide rows.
        let cell_width = {
            let mut style = window.text_style();
            style.font_family = font.clone();
            let run = gpui::TextRun {
                len: 10,
                font: style.font(),
                color: colors.text,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let w = f32::from(
                window
                    .text_system()
                    .layout_line("MMMMMMMMMM", px(font_px), &[run], None)
                    .width,
            ) / 10.;
            if w > 2. { w } else { font_px * 0.62 }
        };

        let (lines, cursor_line, cursor_col, cursor_visible, exited) = self
            .shared
            .lock()
            .map(|mut state| {
                state.grid.set_theme_rgb(fg_rgb, bg_rgb);
                let (lines, cursor_line) = state.grid.snapshot_lines();
                let (_, cursor_col) = state.grid.cursor();
                (
                    lines,
                    cursor_line,
                    cursor_col,
                    state.grid.cursor_visible(),
                    state.exited,
                )
            })
            .unwrap_or_default();

        let workspace_label = self
            .workspace
            .as_deref()
            .map(sessions::display_path)
            .unwrap_or_default();

        let toolbar = h_flex()
            .flex_none()
            .h(ui_px(30., cx))
            .pl(px(12.))
            .pr(px(6.))
            .gap(px(6.))
            .border_b_1()
            .border_color(colors.border_variant)
            .child(Indicator::dot(if self.error.is_some() {
                Color::Error
            } else if exited.is_some() {
                Color::Warning
            } else if self.input.is_some() {
                Color::Success
            } else {
                Color::Muted
            }))
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(workspace_label)
                        .size(LabelSize::XSmall)
                        .color(Color::Muted)
                        .truncate(),
                ),
            )
            .child(
                IconButton::new("terminal-annotate", IconName::Pencil)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text(t!("terminal-annotate-tooltip")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let snippet = this
                            .shared
                            .lock()
                            .map(|state| {
                                let (lines, _) = state.grid.snapshot_lines();
                                lines
                                    .iter()
                                    .map(|line| line_to_text_and_spans(line, None).0)
                                    .filter(|l| !l.trim().is_empty())
                                    .rev()
                                    .take(24)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            })
                            .unwrap_or_default();
                        if !snippet.trim().is_empty() {
                            cx.emit(TerminalEvent::Annotate { snippet });
                        }
                    })),
            )
            .child(
                IconButton::new("terminal-clear", IconName::Trash)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text(t!("terminal-clear")))
                    .on_click(cx.listener(|this, _, _, cx| this.clear(cx))),
            )
            .child(
                IconButton::new("terminal-restart", IconName::Refresh)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text(t!("terminal-restart")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.restart_shell(cx);
                        window.focus(&this.focus_handle, cx);
                    })),
            );

        let resize_shared = self.shared.clone();
        let resize_input = self.input.clone();
        let size_observer = canvas(
            |_, _, _| {},
            move |bounds, _, _, _| {
                // Subtract 20px horizontal padding + 8px scrollbar clearance so
                // right-aligned prompts never clip or soft-wrap.
                let inner_w = (f32::from(bounds.size.width) - 28.).max(120.);
                let inner_h = (f32::from(bounds.size.height) - 16.).max(64.);
                let cols = ((inner_w / cell_width).floor() as usize).clamp(24, 240);
                let rows = ((inner_h / line_px).floor() as usize).clamp(6, 120);
                let resized = if let Ok(mut state) = resize_shared.lock() {
                    state.measured_size = Some((rows as u16, cols as u16));
                    if state.grid.dims() != (rows, cols) {
                        state.grid.resize(rows, cols);
                        state.dirty = true;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if resized
                    && let Some(input) = &resize_input
                    && let Ok(file) = input.lock()
                {
                    pty::resize_fd(&file, rows as u16, cols as u16);
                }
            },
        )
        .size_full();

        let body = if self.workspace.is_none() {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px(px(20.))
                .child(
                    Label::new(t!("terminal-no-workspace"))
                        .size(LabelSize::Small)
                        .color(Color::Placeholder),
                )
                .into_any_element()
        } else if let Some(error) = &self.error {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .px(px(20.))
                .child(
                    Label::new(t!("terminal-failed", error = error))
                        .size(LabelSize::Small)
                        .color(Color::Error),
                )
                .into_any_element()
        } else {
            let rendered_lines = lines.iter().enumerate().map(|(row_idx, cells)| {
                let active_cursor =
                    (focused && cursor_visible && exited.is_none() && row_idx == cursor_line)
                        .then_some(cursor_col);
                let (text, spans) = line_to_text_and_spans(cells, active_cursor);
                let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = spans
                    .into_iter()
                    .map(|(range, style)| {
                        (range, span_style_to_highlight(style, &colors, is_dark))
                    })
                    .collect();

                div()
                    .w_full()
                    .overflow_x_hidden()
                    .whitespace_nowrap()
                    .child(if text.is_empty() {
                        StyledText::new(" ")
                    } else {
                        StyledText::new(text).with_highlights(highlights)
                    })
            });

            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .bg(colors.terminal_background)
                .child(div().absolute().inset_0().child(size_observer))
                .child(
                    div()
                        .id("terminal-scroll")
                        .track_scroll(&self.scroll)
                        .size_full()
                        .overflow_y_scroll()
                        .px(px(10.))
                        .py(px(8.))
                        .font_family(font)
                        .text_size(ui_px(12., cx))
                        .line_height(ui_px(17., cx))
                        .text_color(colors.terminal_foreground)
                        .children(rendered_lines)
                        .when_some(exited, |this, code| {
                            this.child(
                                div().pt(px(6.)).child(
                                    Label::new(t!(
                                        "terminal-exited",
                                        code = code
                                            .map_or_else(|| "?".to_string(), |c| c.to_string())
                                    ))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Warning),
                                ),
                            )
                        }),
                )
                .child(Scrollbar::new("terminal-scrollbar", self.scroll.clone()))
                .into_any_element()
        };

        let focus = self.focus_handle.clone();
        v_flex()
            .id("terminal-panel")
            .track_focus(&self.focus_handle)
            .size_full()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx);
            })
            .on_key_down(cx.listener(Self::on_key_down))
            .child(toolbar)
            .child(body)
    }
}

fn theme_rgb(cx: &gpui::App) -> ((u8, u8, u8), (u8, u8, u8)) {
    let to_rgb = |c: Hsla| {
        let r: gpui::Rgba = c.into();
        (
            (r.r * 255.).round() as u8,
            (r.g * 255.).round() as u8,
            (r.b * 255.).round() as u8,
        )
    };
    let colors = &cx.theme().colors;
    (
        to_rgb(colors.terminal_foreground),
        to_rgb(colors.terminal_background),
    )
}

fn default_shell() -> (PathBuf, Vec<OsString>) {
    #[cfg(target_os = "windows")]
    {
        (PathBuf::from("cmd.exe"), Vec::new())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let shell = std::env::var_os("SHELL")
            .map(PathBuf::from)
            .filter(|p| Path::new(p).is_file())
            .unwrap_or_else(|| PathBuf::from("/bin/zsh"));
        (shell, vec![OsString::from("-l")])
    }
}

/// Encodes a GPUI keystroke into VT/xterm byte sequences for the PTY.
pub fn encode_keystroke(keystroke: &gpui::Keystroke, app_cursor_keys: bool) -> Option<Vec<u8>> {
    let key = keystroke.key.as_str();
    if keystroke.modifiers.control && key.len() == 1 {
        let ch = key.as_bytes()[0].to_ascii_lowercase();
        if ch.is_ascii_lowercase() {
            return Some(vec![ch - b'a' + 1]);
        }
        return match ch {
            b'[' => Some(vec![0x1b]),
            b'\\' => Some(vec![0x1c]),
            b']' => Some(vec![0x1d]),
            b'^' | b'6' => Some(vec![0x1e]),
            b'_' | b'-' => Some(vec![0x1f]),
            b' ' => Some(vec![0x00]),
            _ => None,
        };
    }

    let arrow = |ch: u8| {
        if app_cursor_keys {
            vec![0x1b, b'O', ch]
        } else {
            vec![0x1b, b'[', ch]
        }
    };

    match key {
        "enter" => Some(vec![b'\r']),
        "backspace" => Some(vec![0x7f]),
        "tab" if keystroke.modifiers.shift => Some(b"\x1b[Z".to_vec()),
        "tab" => Some(vec![b'\t']),
        "escape" => Some(vec![0x1b]),
        "up" => Some(arrow(b'A')),
        "down" => Some(arrow(b'B')),
        "right" => Some(arrow(b'C')),
        "left" => Some(arrow(b'D')),
        "home" => Some(if app_cursor_keys {
            b"\x1bOH".to_vec()
        } else {
            b"\x1b[H".to_vec()
        }),
        "end" => Some(if app_cursor_keys {
            b"\x1bOF".to_vec()
        } else {
            b"\x1b[F".to_vec()
        }),
        "delete" => Some(b"\x1b[3~".to_vec()),
        "pageup" => Some(b"\x1b[5~".to_vec()),
        "pagedown" => Some(b"\x1b[6~".to_vec()),
        "space" => Some(vec![b' ']),
        _ => keystroke.key_char.as_ref().map(|s| s.as_bytes().to_vec()),
    }
}

fn span_style_to_highlight(
    span: SpanStyle,
    colors: &crate::ui::ThemeColors,
    is_dark: bool,
) -> HighlightStyle {
    let style = span.cell;
    let mut fg = resolve_term_color(style.fg, colors, is_dark);
    let mut bg = resolve_term_color(style.bg, colors, is_dark);
    if style.inverse {
        let old_fg = fg.unwrap_or(colors.terminal_foreground);
        let old_bg = bg.unwrap_or(colors.terminal_background);
        fg = Some(old_bg);
        bg = Some(old_fg);
    }
    if style.dim {
        fg = Some(fg.unwrap_or(colors.terminal_foreground).opacity(0.6));
    }
    if span.cursor {
        bg = Some(colors.terminal_cursor.opacity(0.32));
    }
    HighlightStyle {
        color: fg,
        background_color: bg,
        font_weight: style.bold.then_some(FontWeight::BOLD),
        font_style: style.italic.then_some(FontStyle::Italic),
        underline: style.underline.then_some(UnderlineStyle {
            thickness: px(1.),
            color: fg,
            wavy: false,
        }),
        ..HighlightStyle::default()
    }
}

fn resolve_term_color(
    color: TermColor,
    colors: &crate::ui::ThemeColors,
    is_dark: bool,
) -> Option<Hsla> {
    match color {
        TermColor::Default => None,
        TermColor::Rgb(r, g, b) => {
            let value = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff;
            Some(rgba(value).into())
        }
        TermColor::Indexed(idx) => Some(ansi_color(idx, colors, is_dark)),
    }
}

fn ansi_color(idx: u8, colors: &crate::ui::ThemeColors, is_dark: bool) -> Hsla {
    let hex = |v: u32| -> Hsla { rgba((v << 8) | 0xff).into() };
    match idx {
        0 => {
            if is_dark {
                hex(0x282c34)
            } else {
                hex(0x1c1c1e)
            }
        }
        1 => colors.error,
        2 => colors.success,
        3 => colors.warning,
        4 => colors.info,
        5 => {
            if is_dark {
                hex(0xc678dd)
            } else {
                hex(0x8250df)
            }
        }
        6 => {
            if is_dark {
                hex(0x56b6c2)
            } else {
                hex(0x1b7c83)
            }
        }
        7 => {
            if is_dark {
                hex(0xdcdce0)
            } else {
                hex(0x6e6e73)
            }
        }
        8 => colors.text_placeholder,
        9 => colors.error,
        10 => colors.success,
        11 => colors.warning,
        12 => colors.text_accent,
        13 => {
            if is_dark {
                hex(0xd2a8ff)
            } else {
                hex(0x9a4dff)
            }
        }
        14 => {
            if is_dark {
                hex(0x76e3ea)
            } else {
                hex(0x0b7285)
            }
        }
        15 => colors.text,
        16..=231 => {
            let v = idx - 16;
            let r = v / 36;
            let g = (v % 36) / 6;
            let b = v % 6;
            let ch = |c: u8| if c == 0 { 0u32 } else { 55 + 40 * c as u32 };
            let value = (ch(r) << 24) | (ch(g) << 16) | (ch(b) << 8) | 0xff;
            rgba(value).into()
        }
        232..=255 => {
            let gray = 8 + 10 * (idx - 232) as u32;
            let value = (gray << 24) | (gray << 16) | (gray << 8) | 0xff;
            rgba(value).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_ctrl_and_arrow_keys() {
        let ctrl_c = gpui::Keystroke::parse("ctrl-c").unwrap();
        assert_eq!(encode_keystroke(&ctrl_c, false), Some(vec![0x03]));
        let up = gpui::Keystroke::parse("up").unwrap();
        assert_eq!(encode_keystroke(&up, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(encode_keystroke(&up, true), Some(b"\x1bOA".to_vec()));
        let enter = gpui::Keystroke::parse("enter").unwrap();
        assert_eq!(encode_keystroke(&enter, false), Some(vec![b'\r']));
    }
}
