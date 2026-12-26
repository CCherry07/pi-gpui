//! Pure-Rust VT100/ANSI terminal grid & SGR parser with 256/TrueColor support,
//! DSR/DA query replies (`CSI 6 n`, `CSI c`, `OSC 10/11`), scroll regions,
//! dynamic resize, wide CJK cell width, and scrollback history.

use std::collections::VecDeque;

const MAX_SCROLLBACK: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermColor {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            fg: TermColor::Default,
            bg: TermColor::Default,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            inverse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanStyle {
    pub cell: CellStyle,
    pub cursor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: CellStyle,
    /// Trailing half of a 2-column wide glyph (CJK / fullwidth).
    pub continuation: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: CellStyle::default(),
            continuation: false,
        }
    }
}

#[derive(Clone, Debug)]
enum ParserState {
    Ground,
    Escape,
    Csi { params: String },
    Osc { buf: String, esc_pending: bool },
    Charset,
}

pub struct TerminalGrid {
    rows: usize,
    cols: usize,
    screen: Vec<Vec<Cell>>,
    alt_screen: Option<Vec<Vec<Cell>>>,
    scrollback: VecDeque<Vec<Cell>>,
    cursor_row: usize,
    cursor_col: usize,
    saved_cursor: (usize, usize),
    scroll_top: usize,
    scroll_bottom: usize,
    /// Pending wrap at the right margin (VT100 deferred wrap / xenl).
    pending_wrap: bool,
    cursor_visible: bool,
    app_cursor_keys: bool,
    bracketed_paste: bool,
    style: CellStyle,
    state: ParserState,
    utf8_buf: Vec<u8>,
    /// Theme colors reported to `OSC 10 ; ?` / `OSC 11 ; ?` queries.
    fg_rgb: (u8, u8, u8),
    bg_rgb: (u8, u8, u8),
}

impl TerminalGrid {
    pub fn new(rows: usize, cols: usize, fg_rgb: (u8, u8, u8), bg_rgb: (u8, u8, u8)) -> Self {
        let rows = rows.max(4);
        let cols = cols.max(20);
        Self {
            rows,
            cols,
            screen: vec![vec![Cell::default(); cols]; rows],
            alt_screen: None,
            scrollback: VecDeque::new(),
            cursor_row: 0,
            cursor_col: 0,
            saved_cursor: (0, 0),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
            cursor_visible: true,
            app_cursor_keys: false,
            bracketed_paste: false,
            style: CellStyle::default(),
            state: ParserState::Ground,
            utf8_buf: Vec::new(),
            fg_rgb,
            bg_rgb,
        }
    }

    pub fn set_theme_rgb(&mut self, fg_rgb: (u8, u8, u8), bg_rgb: (u8, u8, u8)) {
        self.fg_rgb = fg_rgb;
        self.bg_rgb = bg_rgb;
    }

    pub fn dims(&self) -> (usize, usize) {
        (self.rows, self.cols)
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor_row, self.cursor_col)
    }

    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    pub fn app_cursor_keys(&self) -> bool {
        self.app_cursor_keys
    }

    pub fn bracketed_paste(&self) -> bool {
        self.bracketed_paste
    }

    pub fn resize(&mut self, new_rows: usize, new_cols: usize) {
        let new_rows = new_rows.max(4);
        let new_cols = new_cols.max(20);
        if new_rows == self.rows && new_cols == self.cols {
            return;
        }
        for row in &mut self.screen {
            row.resize(new_cols, Cell::default());
        }
        if let Some(alt) = &mut self.alt_screen {
            for row in alt.iter_mut() {
                row.resize(new_cols, Cell::default());
            }
            alt.resize(new_rows, vec![Cell::default(); new_cols]);
        }
        if new_rows > self.rows {
            self.screen
                .resize(new_rows, vec![Cell::default(); new_cols]);
        } else if new_rows < self.rows {
            // Keep the cursor visible by scrolling excess top rows into scrollback.
            while self.screen.len() > new_rows && self.cursor_row >= new_rows {
                let evicted = self.screen.remove(0);
                if self.alt_screen.is_none() {
                    self.scrollback.push_back(evicted);
                    while self.scrollback.len() > MAX_SCROLLBACK {
                        self.scrollback.pop_front();
                    }
                }
                self.cursor_row = self.cursor_row.saturating_sub(1);
            }
            self.screen.truncate(new_rows);
        }
        self.rows = new_rows;
        self.cols = new_cols;
        self.scroll_top = 0;
        self.scroll_bottom = new_rows - 1;
        self.cursor_row = self.cursor_row.min(new_rows - 1);
        self.cursor_col = self.cursor_col.min(new_cols - 1);
        self.pending_wrap = false;
    }

    pub fn clear_all(&mut self) {
        self.scrollback.clear();
        for row in &mut self.screen {
            row.fill(Cell::default());
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.pending_wrap = false;
        self.cursor_visible = true;
    }

    /// Returns scrollback lines plus visible screen rows up to the last
    /// non-empty line (always including the active cursor row).
    pub fn snapshot_lines(&self) -> (Vec<Vec<Cell>>, usize) {
        let mut out: Vec<Vec<Cell>> = if self.alt_screen.is_some() {
            Vec::new()
        } else {
            self.scrollback.iter().cloned().collect()
        };
        let screen_offset = out.len();
        let last_non_empty = self
            .screen
            .iter()
            .rposition(|row| {
                row.iter()
                    .any(|cell| cell.ch != ' ' || cell.style.bg != TermColor::Default)
            })
            .unwrap_or(0)
            .max(self.cursor_row);
        for row in &self.screen[..=last_non_empty.min(self.rows - 1)] {
            out.push(row.clone());
        }
        (out, screen_offset + self.cursor_row)
    }

    /// Feeds raw PTY output bytes into the VT state machine and returns any
    /// terminal query replies (e.g. `CSI 6 n` cursor position report) that must
    /// be written back to the PTY stdin.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut replies = Vec::new();
        self.utf8_buf.extend_from_slice(bytes);
        let mut consumed = 0;
        while consumed < self.utf8_buf.len() {
            let slice = &self.utf8_buf[consumed..];
            match std::str::from_utf8(slice) {
                Ok(text) => {
                    let owned = text.to_string();
                    consumed = self.utf8_buf.len();
                    for ch in owned.chars() {
                        self.push_char(ch, &mut replies);
                    }
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    if valid > 0 {
                        let owned = std::str::from_utf8(&slice[..valid]).unwrap().to_string();
                        consumed += valid;
                        for ch in owned.chars() {
                            self.push_char(ch, &mut replies);
                        }
                        continue;
                    }
                    if let Some(bad_len) = error.error_len() {
                        consumed += bad_len;
                        self.push_char('\u{FFFD}', &mut replies);
                    } else {
                        break;
                    }
                }
            }
        }
        if consumed > 0 {
            self.utf8_buf.drain(..consumed);
        }
        replies
    }

    fn push_char(&mut self, ch: char, replies: &mut Vec<Vec<u8>>) {
        let state = std::mem::replace(&mut self.state, ParserState::Ground);
        match state {
            ParserState::Ground => self.handle_ground(ch),
            ParserState::Escape => self.handle_escape(ch),
            ParserState::Charset => {
                self.state = ParserState::Ground;
            }
            ParserState::Osc {
                mut buf,
                esc_pending,
            } => {
                if ch == '\x07' {
                    self.handle_osc(&buf, "\x07", replies);
                    self.state = ParserState::Ground;
                } else if esc_pending && ch == '\\' {
                    if buf.ends_with('\x1b') {
                        buf.pop();
                    }
                    self.handle_osc(&buf, "\x1b\\", replies);
                    self.state = ParserState::Ground;
                } else {
                    if buf.len() < 256 {
                        buf.push(ch);
                    }
                    self.state = ParserState::Osc {
                        buf,
                        esc_pending: ch == '\x1b',
                    };
                }
            }
            ParserState::Csi { mut params } => {
                if ('@'..='~').contains(&ch) {
                    self.handle_csi(&params, ch, replies);
                    self.state = ParserState::Ground;
                } else if params.len() < 64 {
                    params.push(ch);
                    self.state = ParserState::Csi { params };
                } else {
                    self.state = ParserState::Ground;
                }
            }
        }
    }

    fn handle_osc(&self, buf: &str, terminator: &str, replies: &mut Vec<Vec<u8>>) {
        let Some((code, body)) = buf.split_once(';') else {
            return;
        };
        if body != "?" {
            return;
        }
        let rgb = match code {
            "10" => self.fg_rgb,
            "11" => self.bg_rgb,
            _ => return,
        };
        let reply = format!(
            "\x1b]{code};rgb:{:02x}{:02x}/{:02x}{:02x}/{:02x}{:02x}{terminator}",
            rgb.0, rgb.0, rgb.1, rgb.1, rgb.2, rgb.2
        );
        replies.push(reply.into_bytes());
    }

    fn handle_ground(&mut self, ch: char) {
        match ch {
            '\x1b' => self.state = ParserState::Escape,
            '\r' => {
                self.cursor_col = 0;
                self.pending_wrap = false;
            }
            '\n' | '\x0b' | '\x0c' => {
                self.pending_wrap = false;
                self.line_feed();
            }
            '\x08' => {
                self.pending_wrap = false;
                self.cursor_col = self.cursor_col.saturating_sub(1);
            }
            '\t' => {
                self.pending_wrap = false;
                let next = ((self.cursor_col / 8) + 1) * 8;
                self.cursor_col = next.min(self.cols - 1);
            }
            '\x07' | '\x00'..='\x06' | '\x0e'..='\x1a' | '\x1c'..='\x1f' | '\x7f' => {}
            printable => self.put_printable(printable),
        }
    }

    fn handle_escape(&mut self, ch: char) {
        match ch {
            '[' => {
                self.state = ParserState::Csi {
                    params: String::new(),
                }
            }
            ']' => {
                self.state = ParserState::Osc {
                    buf: String::new(),
                    esc_pending: false,
                }
            }
            '(' | ')' | '*' | '+' => self.state = ParserState::Charset,
            '7' => self.saved_cursor = (self.cursor_row, self.cursor_col),
            '8' => {
                self.cursor_row = self.saved_cursor.0.min(self.rows - 1);
                self.cursor_col = self.saved_cursor.1.min(self.cols - 1);
                self.pending_wrap = false;
            }
            'M' => {
                self.pending_wrap = false;
                if self.cursor_row == self.scroll_top {
                    self.scroll_down_region(1);
                } else {
                    self.cursor_row = self.cursor_row.saturating_sub(1);
                }
            }
            'c' => self.clear_all(),
            _ => {}
        }
    }

    fn put_printable(&mut self, ch: char) {
        let width = char_display_width(ch);
        if width == 0 {
            return;
        }
        if self.pending_wrap || (width == 2 && self.cursor_col + 1 >= self.cols) {
            self.cursor_col = 0;
            self.pending_wrap = false;
            self.line_feed();
        }
        // Clear orphaned halves when overwriting part of an existing wide glyph.
        if self.screen[self.cursor_row][self.cursor_col].continuation && self.cursor_col > 0 {
            self.screen[self.cursor_row][self.cursor_col - 1] = Cell::default();
        }
        if self.cursor_col + 1 < self.cols
            && self.screen[self.cursor_row][self.cursor_col + 1].continuation
        {
            self.screen[self.cursor_row][self.cursor_col + 1] = Cell::default();
        }
        if width == 2
            && self.cursor_col + 2 < self.cols
            && self.screen[self.cursor_row][self.cursor_col + 2].continuation
        {
            self.screen[self.cursor_row][self.cursor_col + 2] = Cell::default();
        }
        self.screen[self.cursor_row][self.cursor_col] = Cell {
            ch,
            style: self.style,
            continuation: false,
        };
        if width == 2 && self.cursor_col + 1 < self.cols {
            self.screen[self.cursor_row][self.cursor_col + 1] = Cell {
                ch: ' ',
                style: self.style,
                continuation: true,
            };
        }
        if self.cursor_col + width >= self.cols {
            self.cursor_col = self.cols - 1;
            self.pending_wrap = true;
        } else {
            self.cursor_col += width;
        }
    }

    fn line_feed(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up_region(1);
        } else if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
        }
    }

    fn scroll_up_region(&mut self, count: usize) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        for _ in 0..count {
            let evicted = self.screen.remove(top);
            if top == 0 && self.alt_screen.is_none() {
                self.scrollback.push_back(evicted);
                while self.scrollback.len() > MAX_SCROLLBACK {
                    self.scrollback.pop_front();
                }
            }
            self.screen.insert(bottom, vec![Cell::default(); self.cols]);
        }
    }

    fn scroll_down_region(&mut self, count: usize) {
        let top = self.scroll_top.min(self.rows - 1);
        let bottom = self.scroll_bottom.min(self.rows - 1);
        if top > bottom {
            return;
        }
        for _ in 0..count {
            self.screen.remove(bottom);
            self.screen.insert(top, vec![Cell::default(); self.cols]);
        }
    }

    fn handle_csi(&mut self, raw_params: &str, final_ch: char, replies: &mut Vec<Vec<u8>>) {
        let prefix = raw_params
            .chars()
            .next()
            .filter(|ch| matches!(ch, '?' | '>' | '!' | '='));
        let cleaned = match prefix {
            Some(_) => &raw_params[1..],
            None => raw_params,
        };
        let nums: Vec<usize> = if cleaned.is_empty() {
            Vec::new()
        } else {
            cleaned
                .split(';')
                .map(|part| part.parse::<usize>().unwrap_or(0))
                .collect()
        };
        let n_or = |index: usize, default: usize| -> usize {
            nums.get(index)
                .copied()
                .filter(|&v| v > 0)
                .unwrap_or(default)
        };

        if prefix == Some('>') {
            if final_ch == 'c' {
                // Secondary Device Attributes (VT220 compatible).
                replies.push(b"\x1b[>1;10;0c".to_vec());
            }
            return;
        }

        if prefix == Some('?') {
            // DECRQM: CSI ? Ps $ p -> report DEC private mode status.
            if final_ch == 'p' && cleaned.ends_with('$') {
                let mode = cleaned
                    .trim_end_matches('$')
                    .parse::<usize>()
                    .unwrap_or(0);
                let status = match mode {
                    1 => if self.app_cursor_keys { 1 } else { 2 },
                    25 => if self.cursor_visible { 1 } else { 2 },
                    1049 | 47 => if self.alt_screen.is_some() { 1 } else { 2 },
                    2004 => if self.bracketed_paste { 1 } else { 2 },
                    _ => 0,
                };
                replies.push(format!("\x1b[?{mode};{status}$y").into_bytes());
                return;
            }
            match final_ch {
                'h' => {
                    for &mode in &nums {
                        match mode {
                            1 => self.app_cursor_keys = true,
                            25 => self.cursor_visible = true,
                            2004 => self.bracketed_paste = true,
                            1049 | 47 if self.alt_screen.is_none() => {
                                let main = std::mem::replace(
                                    &mut self.screen,
                                    vec![vec![Cell::default(); self.cols]; self.rows],
                                );
                                self.alt_screen = Some(main);
                                self.cursor_row = 0;
                                self.cursor_col = 0;
                                self.scroll_top = 0;
                                self.scroll_bottom = self.rows - 1;
                                self.pending_wrap = false;
                            }
                            _ => {}
                        }
                    }
                }
                'l' => {
                    for &mode in &nums {
                        match mode {
                            1 => self.app_cursor_keys = false,
                            25 => self.cursor_visible = false,
                            2004 => self.bracketed_paste = false,
                            1049 | 47 => {
                                if let Some(main) = self.alt_screen.take() {
                                    self.screen = main;
                                    self.scroll_top = 0;
                                    self.scroll_bottom = self.rows - 1;
                                    self.pending_wrap = false;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                'n' if nums.first() == Some(&6) => {
                    let reply = format!("\x1b[?{};{}R", self.cursor_row + 1, self.cursor_col + 1);
                    replies.push(reply.into_bytes());
                }
                'u' => {
                    // Kitty keyboard protocol query: report legacy mode (0).
                    replies.push(b"\x1b[?0u".to_vec());
                }
                _ => {}
            }
            return;
        }

        match final_ch {
            'A' => {
                self.pending_wrap = false;
                self.cursor_row = self.cursor_row.saturating_sub(n_or(0, 1));
            }
            'B' => {
                self.pending_wrap = false;
                self.cursor_row = (self.cursor_row + n_or(0, 1)).min(self.rows - 1);
            }
            'C' => {
                self.pending_wrap = false;
                self.cursor_col = (self.cursor_col + n_or(0, 1)).min(self.cols - 1);
            }
            'D' => {
                self.pending_wrap = false;
                self.cursor_col = self.cursor_col.saturating_sub(n_or(0, 1));
            }
            'E' => {
                self.pending_wrap = false;
                self.cursor_row = (self.cursor_row + n_or(0, 1)).min(self.rows - 1);
                self.cursor_col = 0;
            }
            'F' => {
                self.pending_wrap = false;
                self.cursor_row = self.cursor_row.saturating_sub(n_or(0, 1));
                self.cursor_col = 0;
            }
            'G' | '`' => {
                self.pending_wrap = false;
                self.cursor_col = n_or(0, 1).saturating_sub(1).min(self.cols - 1);
            }
            'd' => {
                self.pending_wrap = false;
                self.cursor_row = n_or(0, 1).saturating_sub(1).min(self.rows - 1);
            }
            'H' | 'f' => {
                self.pending_wrap = false;
                self.cursor_row = n_or(0, 1).saturating_sub(1).min(self.rows - 1);
                self.cursor_col = n_or(1, 1).saturating_sub(1).min(self.cols - 1);
            }
            'J' => {
                let mode = nums.first().copied().unwrap_or(0);
                match mode {
                    0 => {
                        for col in self.cursor_col..self.cols {
                            self.screen[self.cursor_row][col] = Cell::default();
                        }
                        for row in (self.cursor_row + 1)..self.rows {
                            self.screen[row].fill(Cell::default());
                        }
                    }
                    1 => {
                        for row in 0..self.cursor_row {
                            self.screen[row].fill(Cell::default());
                        }
                        for col in 0..=self.cursor_col.min(self.cols - 1) {
                            self.screen[self.cursor_row][col] = Cell::default();
                        }
                    }
                    2 | 3 => {
                        for row in &mut self.screen {
                            row.fill(Cell::default());
                        }
                        if mode == 3 {
                            self.scrollback.clear();
                        }
                    }
                    _ => {}
                }
            }
            'K' => {
                let mode = nums.first().copied().unwrap_or(0);
                match mode {
                    0 => {
                        for col in self.cursor_col..self.cols {
                            self.screen[self.cursor_row][col] = Cell::default();
                        }
                    }
                    1 => {
                        for col in 0..=self.cursor_col.min(self.cols - 1) {
                            self.screen[self.cursor_row][col] = Cell::default();
                        }
                    }
                    2 => self.screen[self.cursor_row].fill(Cell::default()),
                    _ => {}
                }
            }
            'X' => {
                let count = n_or(0, 1).min(self.cols.saturating_sub(self.cursor_col));
                for col in self.cursor_col..self.cursor_col + count {
                    self.screen[self.cursor_row][col] = Cell::default();
                }
            }
            'L' => {
                let count = n_or(0, 1);
                let saved_top = self.scroll_top;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    self.scroll_top = self.cursor_row;
                    self.scroll_down_region(count);
                    self.scroll_top = saved_top;
                }
            }
            'M' => {
                let count = n_or(0, 1);
                let saved_top = self.scroll_top;
                if self.cursor_row >= self.scroll_top && self.cursor_row <= self.scroll_bottom {
                    self.scroll_top = self.cursor_row;
                    self.scroll_up_region(count);
                    self.scroll_top = saved_top;
                }
            }
            'S' => self.scroll_up_region(n_or(0, 1)),
            'T' => self.scroll_down_region(n_or(0, 1)),
            'r' => {
                let top = n_or(0, 1).saturating_sub(1).min(self.rows - 1);
                let bottom = n_or(1, self.rows).saturating_sub(1).min(self.rows - 1);
                if top < bottom {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                } else {
                    self.scroll_top = 0;
                    self.scroll_bottom = self.rows - 1;
                }
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.pending_wrap = false;
            }
            'P' => {
                let count = n_or(0, 1).min(self.cols.saturating_sub(self.cursor_col));
                let row = &mut self.screen[self.cursor_row];
                row.drain(self.cursor_col..self.cursor_col + count);
                row.resize(self.cols, Cell::default());
            }
            '@' => {
                let count = n_or(0, 1).min(self.cols.saturating_sub(self.cursor_col));
                let row = &mut self.screen[self.cursor_row];
                for _ in 0..count {
                    row.insert(self.cursor_col, Cell::default());
                }
                row.truncate(self.cols);
            }
            'n' => match nums.first().copied().unwrap_or(0) {
                5 => replies.push(b"\x1b[0n".to_vec()),
                6 => {
                    let reply = format!("\x1b[{};{}R", self.cursor_row + 1, self.cursor_col + 1);
                    replies.push(reply.into_bytes());
                }
                _ => {}
            },
            'c' => {
                // Primary Device Attributes: VT220 with ANSI color.
                replies.push(b"\x1b[?62;22c".to_vec());
            }
            't' if nums.first() == Some(&18) => {
                // XTWINOPS: report text area size in characters.
                let reply = format!("\x1b[8;{};{}t", self.rows, self.cols);
                replies.push(reply.into_bytes());
            }
            's' => self.saved_cursor = (self.cursor_row, self.cursor_col),
            'u' => {
                self.cursor_row = self.saved_cursor.0.min(self.rows - 1);
                self.cursor_col = self.saved_cursor.1.min(self.cols - 1);
                self.pending_wrap = false;
            }
            'm' => self.apply_sgr_raw(cleaned),
            _ => {}
        }
    }

    fn apply_sgr_raw(&mut self, cleaned: &str) {
        if cleaned.is_empty() {
            self.style = CellStyle::default();
            return;
        }
        let parts: Vec<&str> = cleaned.split(';').collect();
        let mut i = 0;
        while i < parts.len() {
            let part = parts[i];
            if part.contains(':') {
                self.apply_sgr_colon_part(part);
                i += 1;
                continue;
            }
            let code = if part.is_empty() {
                0
            } else {
                match part.parse::<usize>() {
                    Ok(v) => v,
                    Err(_) => {
                        i += 1;
                        continue;
                    }
                }
            };
            match code {
                0 => self.style = CellStyle::default(),
                1 => self.style.bold = true,
                2 => self.style.dim = true,
                3 => self.style.italic = true,
                4 => self.style.underline = true,
                7 => self.style.inverse = true,
                22 => {
                    self.style.bold = false;
                    self.style.dim = false;
                }
                23 => self.style.italic = false,
                24 => self.style.underline = false,
                27 => self.style.inverse = false,
                30..=37 => self.style.fg = TermColor::Indexed((code - 30) as u8),
                39 => self.style.fg = TermColor::Default,
                40..=47 => self.style.bg = TermColor::Indexed((code - 40) as u8),
                49 => self.style.bg = TermColor::Default,
                90..=97 => self.style.fg = TermColor::Indexed((code - 90 + 8) as u8),
                100..=107 => self.style.bg = TermColor::Indexed((code - 100 + 8) as u8),
                38 | 48 => {
                    let is_fg = code == 38;
                    let sub = parts.get(i + 1).and_then(|p| p.parse::<usize>().ok());
                    if sub == Some(5)
                        && let Some(idx) = parts.get(i + 2).and_then(|p| p.parse::<usize>().ok())
                    {
                        let color = TermColor::Indexed(idx.min(255) as u8);
                        if is_fg {
                            self.style.fg = color;
                        } else {
                            self.style.bg = color;
                        }
                        i += 2;
                    } else if sub == Some(2)
                        && let (Some(r), Some(g), Some(b)) = (
                            parts.get(i + 2).and_then(|p| p.parse::<usize>().ok()),
                            parts.get(i + 3).and_then(|p| p.parse::<usize>().ok()),
                            parts.get(i + 4).and_then(|p| p.parse::<usize>().ok()),
                        )
                    {
                        let color = TermColor::Rgb(
                            r.min(255) as u8,
                            g.min(255) as u8,
                            b.min(255) as u8,
                        );
                        if is_fg {
                            self.style.fg = color;
                        } else {
                            self.style.bg = color;
                        }
                        i += 4;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn apply_sgr_colon_part(&mut self, part: &str) {
        let sub: Vec<&str> = part.split(':').collect();
        let Some(head) = sub.first().and_then(|p| p.parse::<usize>().ok()) else {
            return;
        };
        match head {
            4 => {
                // Styled underline (4:0 = none, 4:1..5 = underline variants).
                let mode = sub.get(1).and_then(|p| p.parse::<usize>().ok()).unwrap_or(1);
                self.style.underline = mode != 0;
            }
            38 | 48 => {
                let is_fg = head == 38;
                let mode = sub.get(1).and_then(|p| p.parse::<usize>().ok());
                let color = match mode {
                    Some(5) => sub
                        .get(2)
                        .and_then(|p| p.parse::<usize>().ok())
                        .map(|idx| TermColor::Indexed(idx.min(255) as u8)),
                    Some(2) => {
                        // ITU T.416 allows either `38:2:r:g:b` (len 5) or `38:2:cs:r:g:b` (len >= 6).
                        let offset = if sub.len() >= 6 { 3 } else { 2 };
                        match (
                            sub.get(offset).and_then(|p| p.parse::<usize>().ok()),
                            sub.get(offset + 1).and_then(|p| p.parse::<usize>().ok()),
                            sub.get(offset + 2).and_then(|p| p.parse::<usize>().ok()),
                        ) {
                            (Some(r), Some(g), Some(b)) => Some(TermColor::Rgb(
                                r.min(255) as u8,
                                g.min(255) as u8,
                                b.min(255) as u8,
                            )),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(color) = color {
                    if is_fg {
                        self.style.fg = color;
                    } else {
                        self.style.bg = color;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Display width of a Unicode scalar value in terminal cells (0, 1, or 2).
fn char_display_width(ch: char) -> usize {
    let cp = ch as u32;
    if ch.is_control() || (0x0300..=0x036F).contains(&cp) || (0xFE00..=0xFE0F).contains(&cp) {
        return 0;
    }
    let wide = (0x1100..=0x115F).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE19).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F300..=0x1FAFF).contains(&cp)
        || (0x20000..=0x3FFFD).contains(&cp);
    if wide { 2 } else { 1 }
}

/// Converts a cell slice into trimmed text and strictly non-overlapping, sorted
/// highlight spans (folding the active cursor cell into its own span so GPUI
/// `StyledText` never receives overlapping highlight ranges).
pub fn line_to_text_and_spans(
    cells: &[Cell],
    cursor_col: Option<usize>,
) -> (String, Vec<(std::ops::Range<usize>, SpanStyle)>) {
    let mut trimmed_len = cells
        .iter()
        .rposition(|cell| !cell.continuation && (cell.ch != ' ' || cell.style.bg != TermColor::Default))
        .map_or(0, |last| last + 1);
    if let Some(col) = cursor_col {
        trimmed_len = trimmed_len.max((col + 1).min(cells.len()));
    }
    let mut text = String::with_capacity(trimmed_len);
    let mut spans: Vec<(std::ops::Range<usize>, SpanStyle)> = Vec::new();

    for (col, cell) in cells[..trimmed_len].iter().enumerate() {
        if cell.continuation {
            continue;
        }
        let start = text.len();
        text.push(cell.ch);
        let end = text.len();
        let is_cursor = cursor_col == Some(col)
            || (col + 1 < cells.len()
                && cells[col + 1].continuation
                && cursor_col == Some(col + 1));
        if cell.style != CellStyle::default() || is_cursor {
            let span_style = SpanStyle {
                cell: cell.style,
                cursor: is_cursor,
            };
            if let Some((prev_range, prev_style)) = spans.last_mut()
                && *prev_style == span_style
                && prev_range.end == start
            {
                prev_range.end = end;
            } else {
                spans.push((start..end, span_style));
            }
        }
    }
    (text, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ansi_colors_cursor_movement_and_scrollback() {
        let mut grid = TerminalGrid::new(4, 40, (235, 235, 240), (23, 23, 23));
        grid.feed(b"\x1b[32mhello\x1b[0m world\r\n");
        grid.feed(b"\x1b[38;2;255;128;0mrgb\x1b[0m \x1b[38:2::10:20:30mcolon\x1b[0m\r\n");
        let (lines, cursor_row) = grid.snapshot_lines();
        assert_eq!(cursor_row, 2);
        let (line0, spans0) = line_to_text_and_spans(&lines[0], None);
        assert_eq!(line0, "hello world");
        assert_eq!(spans0.len(), 1);
        assert_eq!(spans0[0].0, 0..5);
        assert_eq!(spans0[0].1.cell.fg, TermColor::Indexed(2));

        let (line1, spans1) = line_to_text_and_spans(&lines[1], None);
        assert_eq!(line1, "rgb colon");
        assert_eq!(spans1[0].1.cell.fg, TermColor::Rgb(255, 128, 0));
        assert_eq!(spans1[1].1.cell.fg, TermColor::Rgb(10, 20, 30));
    }

    #[test]
    fn replies_to_cursor_position_and_device_attribute_queries() {
        let mut grid = TerminalGrid::new(10, 80, (28, 28, 30), (255, 255, 255));
        let replies = grid.feed(b"abc\x1b[6n\x1b[c\x1b[?u\x1b[18t\x1b]11;?\x07");
        assert_eq!(replies.len(), 5);
        assert_eq!(replies[0], b"\x1b[1;4R");
        assert_eq!(replies[1], b"\x1b[?62;22c");
        assert_eq!(replies[2], b"\x1b[?0u");
        assert_eq!(replies[3], b"\x1b[8;10;80t");
        assert_eq!(replies[4], b"\x1b]11;rgb:ffff/ffff/ffff\x07");
    }

    #[test]
    fn handles_split_utf8_cjk_width_and_non_overlapping_cursor_span() {
        let mut grid = TerminalGrid::new(4, 40, (235, 235, 240), (23, 23, 23));
        let bytes = "你好世界".as_bytes();
        grid.feed(&bytes[..2]);
        grid.feed(&bytes[2..]);
        assert_eq!(grid.cursor(), (0, 8));
        grid.feed(b"\r\x1b[2K\x1b[32mdone\x1b[0m");
        let (lines, _) = grid.snapshot_lines();
        let (line0, spans) = line_to_text_and_spans(&lines[0], Some(2));
        assert_eq!(line0, "done");
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].0, 0..2);
        assert!(!spans[0].1.cursor);
        assert_eq!(spans[1].0, 2..3);
        assert!(spans[1].1.cursor);
        assert_eq!(spans[1].1.cell.fg, TermColor::Indexed(2));
        assert_eq!(spans[2].0, 3..4);
        assert!(!spans[2].1.cursor);
    }

    #[test]
    fn tracks_dec_private_modes_and_resize() {
        let mut grid = TerminalGrid::new(6, 40, (235, 235, 240), (23, 23, 23));
        assert!(grid.cursor_visible());
        assert!(!grid.app_cursor_keys());
        assert!(!grid.bracketed_paste());
        grid.feed(b"\x1b[?25l\x1b[?1h\x1b[?2004h");
        assert!(!grid.cursor_visible());
        assert!(grid.app_cursor_keys());
        assert!(grid.bracketed_paste());
        grid.resize(12, 90);
        assert_eq!(grid.dims(), (12, 90));
    }
}
