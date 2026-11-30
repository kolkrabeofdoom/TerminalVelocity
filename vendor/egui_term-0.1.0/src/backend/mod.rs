pub mod settings;

use crate::types::Size;
use alacritty_terminal::event::{
    Event, EventListener, Notify, OnResize, WindowSize,
};
use alacritty_terminal::event_loop::{EventLoop, Msg, Notifier};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{
    Selection, SelectionRange, SelectionType as AlacrittySelectionType,
};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use alacritty_terminal::term::{
    self, cell::Cell, test::TermSize, viewport_to_point, Term, TermMode,
};
use alacritty_terminal::{tty, Grid};
use egui::Modifiers;
use settings::BackendSettings;
use std::borrow::Cow;
use std::cmp::min;
use std::io::Result;
use std::ops::{Index, RangeInclusive};
use std::sync::mpsc::Sender;
use std::sync::{mpsc, Arc};

pub type TerminalMode = TermMode;
pub type PtyEvent = Event;
pub type SelectionType = AlacrittySelectionType;

#[derive(Debug, Clone)]
pub enum BackendCommand {
    Write(Vec<u8>),
    Scroll(i32),
    Resize(Size, Size),
    SelectStart(SelectionType, f32, f32),
    SelectUpdate(f32, f32),
    ProcessLink(LinkAction, Point),
    MouseReport(MouseButton, Modifiers, Point, bool),
}

#[derive(Debug, Clone)]
pub enum MouseMode {
    Sgr,
    Normal(bool),
}

impl From<TermMode> for MouseMode {
    fn from(term_mode: TermMode) -> Self {
        if term_mode.contains(TermMode::SGR_MOUSE) {
            MouseMode::Sgr
        } else if term_mode.contains(TermMode::UTF8_MOUSE) {
            MouseMode::Normal(true)
        } else {
            MouseMode::Normal(false)
        }
    }
}

#[derive(Debug, Clone)]
pub enum MouseButton {
    LeftButton = 0,
    MiddleButton = 1,
    RightButton = 2,
    LeftMove = 32,
    MiddleMove = 33,
    RightMove = 34,
    NoneMove = 35,
    ScrollUp = 64,
    ScrollDown = 65,
    Other = 99,
}

#[derive(Debug, Clone)]
pub enum LinkAction {
    Clear,
    Hover,
    Open,
}

#[derive(Clone, Copy, Debug)]
pub struct TerminalSize {
    pub cell_width: u16,
    pub cell_height: u16,
    num_cols: u16,
    num_lines: u16,
    layout_size: Size,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            cell_width: 1,
            cell_height: 1,
            num_cols: 80,
            num_lines: 50,
            layout_size: Size::default(),
        }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        self.num_lines as usize
    }

    fn columns(&self) -> usize {
        self.num_cols as usize
    }

    fn last_column(&self) -> Column {
        Column(self.num_cols as usize - 1)
    }

    fn bottommost_line(&self) -> Line {
        Line(self.num_lines as i32 - 1)
    }
}

impl From<TerminalSize> for WindowSize {
    fn from(size: TerminalSize) -> Self {
        Self {
            num_lines: size.num_lines,
            num_cols: size.num_cols,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        }
    }
}

pub struct TerminalBackend {
    pub id: u64,
    pub url_regex: RegexSearch,
    term: Arc<FairMutex<Term<EventProxy>>>,
    size: TerminalSize,
    notifier: Notifier,
    last_content: RenderableContent,
    search: Option<HistorySearch>,
    /// Paste held back by the view until the application confirms it.
    pub(crate) pending_paste: Option<String>,
    kitty_keyboard: bool,
}

struct HistorySearch {
    regex: RegexSearch,
    matches: Vec<Match>,
    active: usize,
    truncated: bool,
    refreshed: std::time::Instant,
}

/// Only permit standard HTTP(S) URLs with a non-empty host; block local file:// or custom schemes.
pub fn is_safe_http_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/') && !rest.starts_with('\\'))
}

/// Characters a paste may carry: printable text, tab and line breaks. Everything else
/// (C0 controls incl. ESC and NUL, DEL, C1 incl. single-byte CSI) could act as key
/// presses or escape sequences in the shell.
fn paste_char_allowed(c: char) -> bool {
    !c.is_control() || matches!(c, '\t' | '\n' | '\r')
}

/// Whether encoding this text for the PTY removes control characters.
pub fn paste_strips_controls(text: &str) -> bool {
    text.chars().any(|c| !paste_char_allowed(c))
}

/// Encode clipboard text for the PTY. Control characters are always removed. With
/// `TermMode::BRACKETED_PASTE` (`\x1b[?2004h`) the text is wrapped in `\x1b[200~` …
/// `\x1b[201~`; without it, line breaks are sent as Enter (`\r`), like typing.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let sanitized: String = text.chars().filter(|&c| paste_char_allowed(c)).collect();
    if bracketed {
        let mut out = Vec::with_capacity(sanitized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(sanitized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        sanitized.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Prepares clipboard text for a paste. Returns the text to send and whether the user
/// should confirm it first: without bracketed paste the shell runs every line at once.
/// A single line loses its trailing line break, so it waits for Enter.
pub fn prepare_paste(text: &str, bracketed: bool) -> (String, bool) {
    if bracketed {
        return (text.to_owned(), false);
    }
    let trimmed = text.trim_end_matches(['\r', '\n']);
    let text = if trimmed.contains(['\r', '\n']) {
        text
    } else {
        trimmed
    };
    let confirm = text.contains(['\r', '\n']) || paste_strips_controls(text);
    (text.to_owned(), confirm)
}

fn literal_pattern(query: &str) -> String {
    // Explicit case sensitivity avoids RegexSearch's automatic smart-case behavior.
    let mut pattern = String::from("(?-i)");
    for c in query.chars() {
        if "\\.^$|?*+()[]{}".contains(c) { pattern.push('\\'); }
        pattern.push(c);
    }
    pattern
}

impl TerminalBackend {
    pub fn new(
        id: u64,
        app_context: egui::Context,
        pty_event_proxy_sender: Sender<(u64, PtyEvent)>,
        settings: BackendSettings,
    ) -> Result<Self> {
        if settings.shell.trim().is_empty() || settings.shell.contains(['"', '\0', '\r', '\n']) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Ungültiger Programmpfad",
            ));
        }
        #[cfg(windows)]
        let program = format!("\"{}\"", settings.shell);
        #[cfg(not(windows))]
        let program = settings.shell;
        let pty_config = tty::Options {
            shell: Some(tty::Shell::new(program, settings.args)),
            escape_args: true,
            working_directory: settings.working_directory,
            env: settings.env,
            ..tty::Options::default()
        };
        // Programs opt in with `CSI > flags u`; see `crate::kitty`.
        let config = term::Config { kitty_keyboard: true, ..term::Config::default() };
        let terminal_size = TerminalSize::default();
        let pty = tty::new(&pty_config, terminal_size.into(), id)?;
        let (event_sender, event_receiver) = mpsc::channel();
        let event_proxy = EventProxy(event_sender);
        let mut term = Term::new(config, &terminal_size, event_proxy.clone());
        term.sixel.geometry(terminal_size.cell_width as usize, terminal_size.cell_height as usize);
        let initial_content = RenderableContent {
            sixel: Vec::new(),
            grid: term.grid().clone(),
            selectable_range: None,
            terminal_mode: *term.mode(),
            terminal_size,
            cursor: term.grid_mut().cursor_cell().clone(),
            hovered_hyperlink: None,
        };
        let term = Arc::new(FairMutex::new(term));
        let pty_event_loop =
            EventLoop::new(term.clone(), event_proxy, pty, false, false)?;
        let notifier = Notifier(pty_event_loop.channel());
        let reply_notifier = Notifier(pty_event_loop.channel());
        let reply_term = term.clone();
        let url_regex = RegexSearch::new(r#"(https://|http://)[^\u{0000}-\u{001F}\u{007F}-\u{009F}<>"\s{-}\^⟨⟩`]+"#).unwrap();
        let _pty_event_loop_thread = pty_event_loop.spawn();
        let _pty_event_subscription = std::thread::Builder::new()
            .name(format!("pty_event_subscription_{}", id))
            .spawn(move || {
                while let Ok(event) = event_receiver.recv() {
                    match &event {
                        Event::PtyWrite(text) => reply_notifier.notify(text.clone().into_bytes()),
                        Event::TextAreaSizeRequest(format) => {
                            let term = reply_term.lock();
                            let size = WindowSize {
                                num_lines: term.screen_lines() as u16,
                                num_cols: term.columns() as u16,
                                cell_width: term.sixel.cell_width as u16,
                                cell_height: term.sixel.cell_height as u16,
                            };
                            reply_notifier.notify(format(size).into_bytes());
                        },
                        _ => {},
                    }
                    if pty_event_proxy_sender.send((id, event.clone())).is_err() {
                        break;
                    }
                    app_context.request_repaint();
                    if let Event::Exit = event { break; }
                }
            })?;

        Ok(Self {
            id,
            url_regex,
            term: term.clone(),
            size: terminal_size,
            notifier,
            last_content: initial_content,
            search: None,
            pending_paste: None,
            kitty_keyboard: true,
        })
    }

    pub fn process_command(&mut self, cmd: BackendCommand) {
        let term = self.term.clone();
        let mut term = term.lock();
        match cmd {
            BackendCommand::Write(input) => {
                self.write(input);
                term.scroll_display(Scroll::Bottom);
            },
            BackendCommand::Scroll(delta) => {
                self.scroll(&mut term, delta);
            },
            BackendCommand::Resize(layout_size, font_size) => {
                self.resize(&mut term, layout_size, font_size);
            },
            BackendCommand::SelectStart(selection_type, x, y) => {
                self.start_selection(&mut term, selection_type, x, y);
            },
            BackendCommand::SelectUpdate(x, y) => {
                self.update_selection(&mut term, x, y);
            },
            BackendCommand::ProcessLink(link_action, point) => {
                self.process_link_action(&term, link_action, point);
            },
            BackendCommand::MouseReport(button, modifiers, point, pressed) => {
                self.process_mouse_report(button, modifiers, point, pressed);
            },
        };
    }

    pub fn selection_point(
        x: f32,
        y: f32,
        terminal_size: &TerminalSize,
        display_offset: usize,
    ) -> Point {
        let col = (x as usize) / (terminal_size.cell_width as usize);
        let col = min(Column(col), Column(terminal_size.num_cols as usize - 1));

        let line = (y as usize) / (terminal_size.cell_height as usize);
        let line = min(line, terminal_size.num_lines as usize - 1);

        viewport_to_point(display_offset, Point::new(line, col))
    }

    pub fn selectable_content(&self) -> String {
        self.term.lock().selection_to_string().unwrap_or_default()
    }

    /// Logical text line under a pointer, with its UTF-8 byte offset.
    pub fn text_at_pixel(&self, x: f32, y: f32) -> Option<(String, usize)> {
        let term = self.term.lock();
        let point = Self::selection_point(x, y, &self.size, term.grid().display_offset());
        let first = term.line_search_left(point).line;
        let last = term.line_search_right(point).line;
        if last.0 - first.0 > 32 { return None; }
        let mut text = String::new();
        let mut offset = 0;
        for row in first.0..=last.0 {
            for col in 0..term.columns() {
                let cell = &term.grid()[Line(row)][Column(col)];
                if row == point.line.0 && col == point.column.0 { offset = text.len(); }
                if cell.flags.contains(term::cell::Flags::WIDE_CHAR_SPACER) { continue; }
                text.push(cell.c);
                if let Some(extra) = cell.zerowidth() { text.extend(extra); }
            }
        }
        Some((text, offset))
    }

    /// Literal, case-sensitive search over the retained grid, including wrapped lines.
    pub fn set_search(&mut self, query: &str) -> std::result::Result<(), String> {
        self.search = None;
        if query.is_empty() { return Ok(()); }
        if query.chars().count() > 256 { return Err("Suchtext auf 256 Zeichen kürzen.".into()); }
        let regex = RegexSearch::new(&literal_pattern(query)).map_err(|e| e.to_string())?;
        self.search = Some(HistorySearch { regex, matches: vec![], active: 0, truncated: false, refreshed: std::time::Instant::now() });
        self.refresh_search();
        if let Some(search) = &mut self.search {
            let term = self.term.lock();
            let top = Line(-(term.grid().display_offset() as i32));
            search.active = search.matches.iter().position(|m| m.start().line >= top).unwrap_or(search.matches.len().saturating_sub(1));
        }
        self.reveal_search();
        Ok(())
    }

    pub fn refresh_search(&mut self) {
        let Some(search) = &mut self.search else { return; };
        let term = self.term.lock();
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        search.matches = RegexIter::new(start, end, Direction::Right, &*term, &mut search.regex).take(10_001).collect();
        search.truncated = search.matches.len() > 10_000;
        search.matches.truncate(10_000);
        search.active = search.active.min(search.matches.len().saturating_sub(1));
        search.refreshed = std::time::Instant::now();
    }

    fn reveal_search(&mut self) {
        if let Some(range) = self.search.as_ref().and_then(|s| s.matches.get(s.active)).cloned() {
            let mut term = self.term.lock();
            term.scroll_to_point(*range.end());
            term.scroll_to_point(*range.start());
        }
    }

    pub fn next_search_match(&mut self, backwards: bool) {
        self.refresh_search();
        if let Some(search) = &mut self.search {
            let len = search.matches.len();
            if len > 0 { search.active = if backwards { (search.active + len - 1) % len } else { (search.active + 1) % len }; }
        }
        self.reveal_search();
    }

    pub fn search_status(&self) -> (usize, usize, bool) {
        self.search.as_ref().map(|s| (if s.matches.is_empty() { 0 } else { s.active + 1 }, s.matches.len(), s.truncated)).unwrap_or((0, 0, false))
    }

    /// Binary search keeps rendering independent of the total number of matches.
    pub fn search_highlight(&self, point: Point) -> Option<bool> {
        let search = self.search.as_ref()?;
        let index = search.matches.partition_point(|m| m.start() <= &point).checked_sub(1)?;
        search.matches[index].contains(&point).then_some(index == search.active)
    }

    pub fn sync(&mut self) -> &RenderableContent {
        if self.search.as_ref().is_some_and(|s| s.refreshed.elapsed() >= std::time::Duration::from_millis(300)) { self.refresh_search(); }
        let term = self.term.clone();
        let mut terminal = term.lock();
        self.last_content.sixel = terminal.sixel.active.tiles.clone();
        let selectable_range = match &terminal.selection {
            Some(s) => s.to_range(&terminal),
            None => None,
        };

        let cursor = terminal.grid_mut().cursor_cell().clone();
        self.last_content.grid = terminal.grid().clone();
        self.last_content.selectable_range = selectable_range;
        self.last_content.cursor = cursor.clone();
        self.last_content.terminal_mode = *terminal.mode();
        self.last_content.terminal_size = self.size;
        self.last_content()
    }

    pub fn last_content(&self) -> &RenderableContent {
        &self.last_content
    }

    /// A paste the view held back for confirmation (see [`prepare_paste`]).
    pub fn take_pending_paste(&mut self) -> Option<String> {
        self.pending_paste.take()
    }

    /// Sends confirmed clipboard text, encoded for the current terminal mode.
    pub fn paste(&mut self, text: &str) {
        let bracketed = self
            .last_content
            .terminal_mode
            .contains(TermMode::BRACKETED_PASTE);
        self.process_command(BackendCommand::Write(encode_paste(text, bracketed)));
    }

    pub fn set_sixel_enabled(&mut self, enabled: bool) {
        self.term.lock().set_sixel_enabled(enabled);
    }

    /// Whether programs may switch on the kitty keyboard protocol. Turning it off also
    /// drops modes a program has already pushed.
    pub fn set_kitty_keyboard(&mut self, enabled: bool) {
        if self.kitty_keyboard != enabled {
            self.kitty_keyboard = enabled;
            self.term.lock().set_options(term::Config {
                kitty_keyboard: enabled,
                ..term::Config::default()
            });
        }
    }

    pub fn image_width(&self) -> usize {
        let term = self.term.lock();
        term.columns() * term.sixel.cell_width
    }

    pub fn display_rgba(&mut self, width: usize, height: usize, rgba: Vec<u8>) -> Result<()> {
        self.term.lock().display_rgba(width, height, rgba)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))
    }

    pub fn sixel_status(&self) -> (usize, u64) {
        let term = self.term.lock();
        let ids: std::collections::BTreeSet<_> = term.sixel.active.tiles.iter().map(|t| t.image.id).collect();
        (ids.len(), term.sixel.rejected)
    }

    fn process_link_action(
        &mut self,
        terminal: &Term<EventProxy>,
        link_action: LinkAction,
        point: Point,
    ) {
        match link_action {
            LinkAction::Hover => {
                self.last_content.hovered_hyperlink = self.regex_match_at(
                    terminal,
                    point,
                    &mut self.url_regex.clone(),
                );
            },
            LinkAction::Clear => {
                self.last_content.hovered_hyperlink = None;
            },
            LinkAction::Open => {
                self.open_link();
            },
        };
    }

    fn open_link(&self) {
        if let Some(range) = &self.last_content.hovered_hyperlink {
            let start = range.start();
            let end = range.end();

            let mut url = String::from(self.last_content.grid.index(*start).c);
            for indexed in self.last_content.grid.iter_from(*start) {
                url.push(indexed.c);
                if indexed.point == *end {
                    break;
                }
            }

            if is_safe_http_url(&url) {
                let _ = open::that(url);
            }
        }
    }

    fn process_mouse_report(
        &self,
        button: MouseButton,
        modifiers: Modifiers,
        point: Point,
        pressed: bool,
    ) {
        let mut mods = 0;
        if modifiers.contains(Modifiers::SHIFT) {
            mods += 4;
        }
        if modifiers.contains(Modifiers::ALT) {
            mods += 8;
        }
        if modifiers.contains(Modifiers::COMMAND) {
            mods += 16;
        }

        match MouseMode::from(self.last_content().terminal_mode) {
            MouseMode::Sgr => {
                self.sgr_mouse_report(point, button as u8 + mods, pressed)
            },
            MouseMode::Normal(is_utf8) => {
                if pressed {
                    self.normal_mouse_report(
                        point,
                        button as u8 + mods,
                        is_utf8,
                    )
                } else {
                    self.normal_mouse_report(point, 3 + mods, is_utf8)
                }
            },
        }
    }

    fn sgr_mouse_report(&self, point: Point, button: u8, pressed: bool) {
        let c = if pressed { 'M' } else { 'm' };

        let msg = format!(
            "\x1b[<{};{};{}{}",
            button,
            point.column + 1,
            point.line + 1,
            c
        );

        self.notifier.notify(msg.as_bytes().to_vec());
    }

    fn normal_mouse_report(&self, point: Point, button: u8, is_utf8: bool) {
        let Point { line, column } = point;
        let max_point = if is_utf8 { 2015 } else { 223 };

        if line >= max_point || column >= max_point {
            return;
        }

        let mut msg = vec![b'\x1b', b'[', b'M', 32 + button];

        let mouse_pos_encode = |pos: usize| -> Vec<u8> {
            let pos = 32 + 1 + pos;
            let first = 0xC0 + pos / 64;
            let second = 0x80 + (pos & 63);
            vec![first as u8, second as u8]
        };

        if is_utf8 && column >= Column(95) {
            msg.append(&mut mouse_pos_encode(column.0));
        } else {
            msg.push(32 + 1 + column.0 as u8);
        }

        if is_utf8 && line >= 95 {
            msg.append(&mut mouse_pos_encode(line.0 as usize));
        } else {
            msg.push(32 + 1 + line.0 as u8);
        }

        self.notifier.notify(msg);
    }

    fn start_selection(
        &mut self,
        terminal: &mut Term<EventProxy>,
        selection_type: SelectionType,
        x: f32,
        y: f32,
    ) {
        let location = Self::selection_point(
            x,
            y,
            &self.size,
            terminal.grid().display_offset(),
        );
        terminal.selection = Some(Selection::new(
            selection_type,
            location,
            self.selection_side(x),
        ));
    }

    fn update_selection(
        &mut self,
        terminal: &mut Term<EventProxy>,
        x: f32,
        y: f32,
    ) {
        let display_offset = terminal.grid().display_offset();
        if let Some(ref mut selection) = terminal.selection {
            let location =
                Self::selection_point(x, y, &self.size, display_offset);
            selection.update(location, self.selection_side(x));
        }
    }

    fn selection_side(&self, x: f32) -> Side {
        let cell_x = x as usize % self.size.cell_width as usize;
        let half_cell_width = (self.size.cell_width as f32 / 2.0) as usize;

        if cell_x > half_cell_width {
            Side::Right
        } else {
            Side::Left
        }
    }

    fn resize(
        &mut self,
        terminal: &mut Term<EventProxy>,
        layout_size: Size,
        font_size: Size,
    ) {
        if layout_size == self.size.layout_size
            && font_size.width as u16 == self.size.cell_width
            && font_size.height as u16 == self.size.cell_height
        {
            return;
        }

        let lines = (layout_size.height / font_size.height.floor()) as u16;
        let cols = (layout_size.width / font_size.width.floor()) as u16;
        if lines > 0 && cols > 0 {
            self.size = TerminalSize {
                layout_size,
                cell_height: font_size.height as u16,
                cell_width: font_size.width as u16,
                num_lines: lines,
                num_cols: cols,
            };

            self.notifier.on_resize(self.size.into());
            terminal.sixel.geometry(self.size.cell_width as usize, self.size.cell_height as usize);
            terminal.resize(TermSize::new(
                self.size.num_cols as usize,
                self.size.num_lines as usize,
            ));
        }
    }

    fn write<I: Into<Cow<'static, [u8]>>>(&self, input: I) {
        self.notifier.notify(input);
    }

    fn scroll(&mut self, terminal: &mut Term<EventProxy>, delta_value: i32) {
        if delta_value != 0 {
            let scroll = Scroll::Delta(delta_value);
            if terminal
                .mode()
                .contains(TermMode::ALTERNATE_SCROLL | TermMode::ALT_SCREEN)
            {
                let line_cmd = if delta_value > 0 { b'A' } else { b'B' };
                let mut content = vec![];

                for _ in 0..delta_value.abs() {
                    content.push(0x1b);
                    content.push(b'O');
                    content.push(line_cmd);
                }

                self.notifier.notify(content);
            } else {
                terminal.grid_mut().scroll_display(scroll);
            }
        }
    }

    /// Based on alacritty/src/display/hint.rs > regex_match_at
    /// Retrieve the match, if the specified point is inside the content matching the regex.
    fn regex_match_at(
        &self,
        terminal: &Term<EventProxy>,
        point: Point,
        regex: &mut RegexSearch,
    ) -> Option<Match> {
        let x = visible_regex_match_iter(terminal, regex)
            .find(|rm| rm.contains(&point));
        x
    }
}

/// Copied from alacritty/src/display/hint.rs:
/// Iterate over all visible regex matches.
fn visible_regex_match_iter<'a>(
    term: &'a Term<EventProxy>,
    regex: &'a mut RegexSearch,
) -> impl Iterator<Item = Match> + 'a {
    let viewport_start = Line(-(term.grid().display_offset() as i32));
    let viewport_end = viewport_start + term.bottommost_line();
    let mut start =
        term.line_search_left(Point::new(viewport_start, Column(0)));
    let mut end = term.line_search_right(Point::new(viewport_end, Column(0)));
    start.line = start.line.max(viewport_start - 100);
    end.line = end.line.min(viewport_end + 100);

    RegexIter::new(start, end, Direction::Right, term, regex)
        .skip_while(move |rm| rm.end().line < viewport_start)
        .take_while(move |rm| rm.start().line <= viewport_end)
}

pub struct RenderableContent {
    pub sixel: Vec<alacritty_terminal::sixel::Tile>,
    pub grid: Grid<Cell>,
    pub hovered_hyperlink: Option<RangeInclusive<Point>>,
    pub selectable_range: Option<SelectionRange>,
    pub cursor: Cell,
    pub terminal_mode: TermMode,
    pub terminal_size: TerminalSize,
}

impl Default for RenderableContent {
    fn default() -> Self {
        Self {
            sixel: Vec::new(),
            grid: Grid::new(0, 0, 0),
            hovered_hyperlink: None,
            selectable_range: None,
            cursor: Cell::default(),
            terminal_mode: TermMode::empty(),
            terminal_size: TerminalSize::default(),
        }
    }
}

impl Drop for TerminalBackend {
    fn drop(&mut self) {
        let _ = self.notifier.0.send(Msg::Shutdown);
    }
}

#[derive(Clone)]
pub struct EventProxy(mpsc::Sender<Event>);

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        let _ = self.0.send(event.clone());
    }
}
