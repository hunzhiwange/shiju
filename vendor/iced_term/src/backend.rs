use crate::actions::{Action, ResolvedLink};
use crate::settings::BackendSettings;
use alacritty_terminal::event::{
    Event, EventListener, Notify, OnResize, WindowSize,
};
use alacritty_terminal::event_loop::{EventLoop, Msg, Notifier};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use alacritty_terminal::term::{
    self, cell::Cell, test::TermSize, viewport_to_point, Term, TermMode,
};
use alacritty_terminal::vte::ansi::{ClearMode, Handler, Processor};
use alacritty_terminal::{tty, Grid};
use iced::keyboard::Modifiers;
use iced::widget::canvas::Cache;
use iced_core::Size;
use std::cmp::min;
use std::io::Result;
use std::ops::{Index, RangeInclusive};
use std::sync::Arc;
use tokio::sync::mpsc;

const MAX_WHEEL_REPORTS: u32 = 64;

#[path = "path_links.rs"]
mod path_links;

const URL_REGEX: &str = r#"(ipfs:|ipns:|magnet:|mailto:|gemini://|gopher://|https://|http://|news:|file://|git://|ssh:|ftp://)[^\u{0000}-\u{001F}\u{007F}-\u{009F}<>"\s{-}\^⟨⟩`｜＼，。；：！？、（）【】《》〈〉「」『』〔〕〖〗〘〙〚〛〝〞〟“”‘’—…［］｛｝＜＞＂｀｡｢｣､･]+"#;

#[derive(Debug, Clone)]
pub enum Command {
    Write(Vec<u8>),
    Paste(String),
    Scroll(i32),
    WheelScroll {
        lines: i32,
        modifiers: Modifiers,
        position: (f32, f32),
    },
    ScrollTo(usize),
    Resize(Option<Size<f32>>, Option<Size<f32>>),
    SelectStart(SelectionType, (f32, f32)),
    SelectUpdate((f32, f32)),
    SelectScroll(i32, (f32, f32)),
    SelectAll,
    Clear,
    ProcessLink(LinkAction, Point),
    MouseReport(MouseButton, Modifiers, Point, bool),
    ProcessAlacrittyEvent(Event),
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

#[derive(Debug, Clone, Copy)]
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
    pub cell_width: f32,
    pub cell_height: u16,
    num_cols: u16,
    num_lines: u16,
    layout_width: f32,
    layout_height: f32,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            cell_width: 1.0,
            cell_height: 1,
            num_cols: 80,
            num_lines: 50,
            layout_width: 80.0,
            layout_height: 50.0,
        }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.screen_lines()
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

    fn screen_lines(&self) -> usize {
        self.num_lines as usize
    }
}

impl From<TerminalSize> for WindowSize {
    fn from(size: TerminalSize) -> Self {
        Self {
            num_lines: size.num_lines,
            num_cols: size.num_cols,
            cell_width: size.cell_width.round().max(1.0) as u16,
            cell_height: size.cell_height,
        }
    }
}

#[path = "working_directory.rs"]
mod working_directory;
use working_directory::WorkingDirectory;

pub struct Backend {
    working_directory: WorkingDirectory,
    term: Arc<FairMutex<Term<EventProxy>>>,
    size: TerminalSize,
    transport: Transport,
    last_content: RenderableContent,
    pub(crate) url_regex: RegexSearch,
}

enum Transport {
    Local(Notifier),
    Attached(Box<Attached>),
}

#[derive(Default)]
struct Attached {
    parser: Processor,
    input: Vec<u8>,
    size: Option<WindowSize>,
    input_overflow: bool,
}

impl Transport {
    fn write(&mut self, input: Vec<u8>) {
        match self {
            Self::Local(notifier) => notifier.notify(input),
            Self::Attached(attached) => {
                if !attached.input_overflow
                    && input.len() <= 64 * 1024 - attached.input.len()
                {
                    attached.input.extend(input);
                } else {
                    attached.input_overflow = true;
                }
            },
        }
    }

    fn resize(&mut self, size: WindowSize) {
        match self {
            Self::Local(notifier) => notifier.on_resize(size),
            Self::Attached(attached) => attached.size = Some(size),
        }
    }
}

impl Backend {
    pub fn new(
        id: u64,
        pty_event_proxy_sender: mpsc::Sender<Event>,
        settings: BackendSettings,
    ) -> Result<Self> {
        let initial_directory = settings
            .working_directory
            .clone()
            .or_else(|| std::env::current_dir().ok());
        let program = settings.program;
        #[cfg(windows)]
        let escape_args = !std::path::Path::new(&program)
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("cmd.exe"));
        // ConPTY uses the executable as the first token of the Windows command line.
        #[cfg(windows)]
        let program = format!(r#""{program}""#);
        let pty_config = tty::Options {
            shell: Some(tty::Shell::new(program, settings.args)),
            working_directory: settings.working_directory,
            env: settings.env,
            #[cfg(windows)]
            escape_args,
            ..tty::Options::default()
        };

        let terminal_size = TerminalSize::default();
        let pty = tty::new(&pty_config, terminal_size.into(), id)?;

        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let working_directory =
            WorkingDirectory::new(initial_directory, pty.child().id());
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let working_directory = WorkingDirectory::new(initial_directory);
        let event_proxy =
            EventProxy(pty_event_proxy_sender, working_directory.clone());
        let term = Arc::new(FairMutex::new(Term::new(
            term::Config::default(),
            &terminal_size,
            event_proxy.clone(),
        )));
        let pty_event_loop =
            EventLoop::new(term.clone(), event_proxy, pty, false, false)?;
        let notifier = Notifier(pty_event_loop.channel());
        let backend = Self::from_term(
            working_directory,
            term,
            terminal_size,
            Transport::Local(notifier),
        );
        let _ = pty_event_loop.spawn();
        Ok(backend)
    }

    pub(crate) fn attach(
        sender: mpsc::Sender<Event>,
        directory: Option<std::path::PathBuf>,
        measure: Size<f32>,
    ) -> Self {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let working_directory = WorkingDirectory::new(directory, 0);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let working_directory = WorkingDirectory::new(directory);
        let cell_width = measure.width.max(1.0);
        let cell_height = (measure.height as u16).max(1);
        let size = TerminalSize {
            cell_width,
            cell_height,
            num_lines: 24,
            layout_width: 80.0 * cell_width,
            layout_height: 24.0 * f32::from(cell_height),
            ..TerminalSize::default()
        };
        let events = EventProxy(sender, working_directory.clone());
        let term = Arc::new(FairMutex::new(Term::new(
            term::Config::default(),
            &size,
            events,
        )));
        Self::from_term(
            working_directory,
            term,
            size,
            Transport::Attached(Box::default()),
        )
    }

    fn from_term(
        working_directory: WorkingDirectory,
        term: Arc<FairMutex<Term<EventProxy>>>,
        size: TerminalSize,
        transport: Transport,
    ) -> Self {
        let mut backend = Self {
            term,
            working_directory,
            size,
            transport,
            last_content: RenderableContent::default(),
            url_regex: RegexSearch::new(URL_REGEX).expect("invalid url regexp"),
        };
        backend.sync();
        backend
    }

    pub(crate) fn feed_output(&mut self, bytes: &[u8], reset: bool) -> bool {
        let Transport::Attached(attached) = &mut self.transport else {
            return false;
        };
        let mut term = self.term.lock();
        if reset {
            term.reset_state();
            attached.parser = Processor::default();
            self.last_content.set_hover(None);
        }
        attached.parser.advance(&mut *term, bytes);
        // HTTP polling may leave a synchronized frame open until its terminator arrives.
        if attached
            .parser
            .sync_timeout()
            .sync_timeout()
            .is_some_and(|deadline| deadline <= std::time::Instant::now())
        {
            attached.parser.stop_sync(&mut *term);
            return true;
        }
        reset || !bytes.is_empty()
    }

    pub(crate) fn sync_timeout(&self) -> Option<std::time::Instant> {
        match &self.transport {
            Transport::Attached(attached) => {
                attached.parser.sync_timeout().sync_timeout()
            },
            Transport::Local(_) => None,
        }
    }

    pub(crate) fn take_attached_input(
        &mut self,
    ) -> (Vec<u8>, Option<WindowSize>, bool) {
        match &mut self.transport {
            Transport::Local(_) => (Vec::new(), None, false),
            Transport::Attached(attached) => (
                std::mem::take(&mut attached.input),
                attached.size.take(),
                std::mem::take(&mut attached.input_overflow),
            ),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn local_process_exited(&self) -> bool {
        matches!(&self.transport, Transport::Local(_))
            && self.working_directory.has_exited()
    }

    pub(crate) fn working_directory(&self) -> Option<std::path::PathBuf> {
        self.working_directory.get()
    }

    pub fn handle(&mut self, cmd: Command) -> Action {
        let mut action = Action::default();
        let term = self.term.clone();
        let mut term = term.lock();
        match cmd {
            Command::ProcessAlacrittyEvent(event) => {
                match event {
                    Event::Exit => {
                        action = Action::Shutdown;
                    },
                    Event::Title(title) => {
                        action = Action::ChangeTitle(title);
                    },
                    Event::PtyWrite(pty) => self.write(pty.into_bytes()),
                    Event::TextAreaSizeRequest(format)
                        if matches!(self.transport, Transport::Attached(_)) =>
                    {
                        self.write(format(self.size.into()).into_bytes());
                    },
                    _ => {},
                };
            },
            Command::Write(input) => {
                self.write(input);
                Self::scroll_to_input(&mut term);
            },
            Command::Paste(text) => {
                if !text.is_empty() {
                    self.write(paste_bytes(
                        text.into_bytes(),
                        term.mode().contains(TermMode::BRACKETED_PASTE),
                    ));
                    term.scroll_display(Scroll::Bottom);
                }
            },
            Command::Scroll(delta) => {
                self.scroll(&mut term, delta);
            },
            Command::WheelScroll {
                lines,
                modifiers,
                position,
            } => {
                self.scroll_wheel(&mut term, lines, modifiers, position);
            },
            Command::ScrollTo(offset) => {
                let offset = offset.min(term.history_size()) as i32;
                let delta = offset - term.grid().display_offset() as i32;
                term.scroll_display(Scroll::Delta(delta));
            },
            Command::Resize(layout_size, font_measure) => {
                self.resize(&mut term, layout_size, font_measure);
            },
            Command::SelectStart(selection_type, (x, y)) => {
                self.start_selection(&mut term, selection_type, x, y);
            },
            Command::SelectUpdate((x, y)) => {
                self.update_selection(&mut term, x, y);
            },
            Command::SelectScroll(delta, (x, y)) => {
                if term.selection.is_some() {
                    // Resolve the drag endpoint in the newly scrolled viewport.
                    term.grid_mut().scroll_display(Scroll::Delta(delta));
                    self.update_selection(&mut term, x, y);
                }
            },
            Command::SelectAll => {
                let (start, end) = Self::buffer_bounds(&term);
                let mut selection =
                    Selection::new(SelectionType::Simple, start, Side::Left);
                selection.update(end, Side::Right);
                term.selection = Some(selection);
            },
            Command::Clear => {
                // Keep the active prompt and input line without sending a keystroke to the PTY.
                let cursor = term.grid().cursor.point;
                let columns = term.columns();
                let line = term.grid()[cursor.line][..Column(columns)].to_vec();
                term.clear_screen(ClearMode::All);
                term.clear_screen(ClearMode::Saved);
                let grid = term.grid_mut();
                grid[Line(0)][..Column(columns)].clone_from_slice(&line);
                grid.cursor.point.line = Line(0);
            },
            Command::ProcessLink(link_action, point) => {
                action = self.process_link_action(&term, link_action, point);
            },
            Command::MouseReport(button, modifiers, point, pressed) => {
                self.process_mouse_report(
                    *term.mode(),
                    button,
                    modifiers,
                    point,
                    pressed,
                );
            },
        };

        action
    }

    pub fn link_at_position(&self, x: f32, y: f32) -> Option<ResolvedLink> {
        let size = &self.last_content.terminal_size;
        let max_x = f32::from(size.num_cols) * size.cell_width;
        let max_y = f32::from(size.num_lines) * f32::from(size.cell_height);
        if !x.is_finite()
            || !y.is_finite()
            || x < 0.0
            || y < 0.0
            || x >= max_x
            || y >= max_y
        {
            return None;
        }
        let point =
            Self::selection_point(x, y, size, self.last_content.display_offset);
        let term = self.term.lock();
        self.resolve_link(&term, point).map(|(_, link)| link)
    }

    fn resolve_link(
        &self,
        terminal: &Term<EventProxy>,
        point: Point,
    ) -> Option<(RangeInclusive<Point>, ResolvedLink)> {
        let grid = terminal.grid();
        let snapshot = &self.last_content;
        let offset = snapshot.display_offset as i32;
        let resolve_on_grid = |resolve: fn(
            &Grid<Cell>,
            Point,
        ) -> Option<(
            RangeInclusive<Point>,
            ResolvedLink,
        )>| {
            // Wrapped links can extend outside the viewport. Only use live
            // rows if the visible part still matches the displayed snapshot.
            if grid.display_offset() == snapshot.display_offset
                && grid.screen_lines() == snapshot.grid.screen_lines()
                && (0..grid.screen_lines() as i32)
                    .contains(&(point.line.0 + offset))
            {
                if let Some((range, link)) = resolve(grid, point) {
                    let first = range.start().line.0.max(-offset);
                    let last = range
                        .end()
                        .line
                        .0
                        .min(grid.screen_lines() as i32 - offset - 1);
                    if (first..=last).all(|line| {
                        grid[Line(line)] == snapshot.grid[Line(line + offset)]
                    }) {
                        return Some((range, link));
                    }
                }
            }
            let snap_row = point.line.0 + offset;
            if !(0..snapshot.grid.screen_lines() as i32).contains(&snap_row) {
                return None;
            }
            let (range, link) = resolve(
                &snapshot.grid,
                Point::new(Line(snap_row), point.column),
            )?;
            Some((
                Point::new(range.start().line - offset, range.start().column)
                    ..=Point::new(
                        range.end().line - offset,
                        range.end().column,
                    ),
                link,
            ))
        };

        if let Some(found) = resolve_on_grid(path_links::osc8_at) {
            return Some(found);
        }
        if let Some(found) = resolve_on_grid(path_links::underlined_at) {
            return Some(found);
        }
        if let Some(range) =
            self.regex_match_at(terminal, point, &mut self.url_regex.clone())
        {
            let url = terminal.bounds_to_string(*range.start(), *range.end());
            let link = if url
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file://"))
            {
                ResolvedLink::Path(url)
            } else {
                ResolvedLink::Url(url)
            };
            return Some((range, link));
        }
        resolve_on_grid(|grid, pt| {
            path_links::path_at(grid, pt)
                .map(|(range, path)| (range, ResolvedLink::Path(path)))
        })
    }

    fn process_link_action(
        &mut self,
        terminal: &Term<EventProxy>,
        link_action: LinkAction,
        point: Point,
    ) -> Action {
        if matches!(link_action, LinkAction::Clear) {
            self.last_content.set_hover(None);
            return Action::Ignore;
        }

        let resolved = self.resolve_link(terminal, point);
        if matches!(link_action, LinkAction::Hover) {
            self.last_content
                .set_hover(resolved.map(|(range, _)| range));
        } else if let Some((_, link)) = resolved {
            match link {
                ResolvedLink::Path(path) => return Action::OpenPath(path),
                ResolvedLink::Url(url) => {
                    let _ = open::that(url);
                },
            }
        }
        Action::Ignore
    }

    fn process_mouse_report(
        &mut self,
        mode: TermMode,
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
        if modifiers.contains(Modifiers::CTRL) {
            mods += 16;
        }

        match MouseMode::from(mode) {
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

    fn sgr_mouse_report(&mut self, point: Point, button: u8, pressed: bool) {
        let c = if pressed { 'M' } else { 'm' };

        let msg = format!(
            "\x1b[<{};{};{}{}",
            button,
            point.column + 1,
            point.line + 1,
            c
        );

        self.write(msg.into_bytes());
    }

    fn normal_mouse_report(&mut self, point: Point, button: u8, is_utf8: bool) {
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

        self.write(msg);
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

    pub fn selection_point(
        x: f32,
        y: f32,
        terminal_size: &TerminalSize,
        display_offset: usize,
    ) -> Point {
        let col = (x.max(0.0) / terminal_size.cell_width) as usize;
        let col = min(Column(col), Column(terminal_size.num_cols as usize - 1));

        let line = (y as usize) / (terminal_size.cell_height as usize);
        let line = min(line, terminal_size.num_lines as usize - 1);

        viewport_to_point(display_offset, Point::new(line, col))
    }

    fn selection_side(&self, x: f32) -> Side {
        let cell_x = x.max(0.0) % self.size.cell_width;
        let half_cell_width = self.size.cell_width * 0.5;

        if cell_x > half_cell_width {
            Side::Right
        } else {
            Side::Left
        }
    }

    fn resize(
        &mut self,
        terminal: &mut Term<EventProxy>,
        layout_size: Option<Size<f32>>,
        font_measure: Option<Size<f32>>,
    ) {
        if let Some(size) = layout_size {
            self.size.layout_height = size.height;
            self.size.layout_width = size.width;
        };

        if let Some(size) = font_measure {
            self.size.cell_height = (size.height as u16).max(1);
            self.size.cell_width = size.width.max(1.0);
        }

        let lines = (self.size.layout_height / self.size.cell_height as f32)
            .floor() as u16;
        let cols =
            (self.size.layout_width / self.size.cell_width).floor() as u16;
        if lines > 0
            && cols > 0
            && (matches!(self.transport, Transport::Local(_))
                || (cols >= 2
                    && (lines != self.size.num_lines
                        || cols != self.size.num_cols)))
        {
            self.size.num_lines = lines;
            self.size.num_cols = cols;
            self.transport.resize(self.size.into());
            terminal.resize(TermSize::new(
                self.size.num_cols as usize,
                self.size.num_lines as usize,
            ));
        }
    }

    pub(crate) fn write_input(&mut self, input: Vec<u8>) {
        self.write(input);
        let term = self.term.clone();
        let mut term = term.lock();
        if Self::scroll_to_input(&mut term) {
            self.internal_sync(&mut term);
        }
    }

    fn scroll_to_input(term: &mut Term<EventProxy>) -> bool {
        if term.grid().display_offset() == 0
            && !term.mode().contains(TermMode::VI)
        {
            return false;
        }
        term.scroll_display(Scroll::Bottom);
        true
    }

    pub(crate) fn write(&mut self, input: Vec<u8>) {
        self.transport.write(input);
    }

    fn scroll_wheel(
        &mut self,
        terminal: &mut Term<EventProxy>,
        lines: i32,
        modifiers: Modifiers,
        (x, y): (f32, f32),
    ) {
        if lines == 0 {
            return;
        }
        let mode = *terminal.mode();
        if modifiers.shift() || terminal.grid().display_offset() != 0 {
            Self::scroll_history(terminal, lines);
        } else if mode.intersects(TermMode::MOUSE_MODE) {
            // A fullscreen app with mouse tracking owns its transcript viewport.
            let point = Self::selection_point(x, y, &self.size, 0);
            let button = if lines > 0 {
                MouseButton::ScrollUp
            } else {
                MouseButton::ScrollDown
            };
            for _ in 0..lines.unsigned_abs().min(MAX_WHEEL_REPORTS) {
                self.process_mouse_report(mode, button, modifiers, point, true);
            }
        } else {
            self.scroll(terminal, lines);
        }
    }

    fn scroll(&mut self, terminal: &mut Term<EventProxy>, lines: i32) {
        if lines == 0 {
            return;
        }
        let mode = *terminal.mode();
        if mode.contains(TermMode::ALTERNATE_SCROLL | TermMode::ALT_SCREEN) {
            let prefix = if mode.contains(TermMode::APP_CURSOR) {
                b'O'
            } else {
                b'['
            };
            let direction = if lines > 0 { b'A' } else { b'B' };
            let count = lines.unsigned_abs().min(MAX_WHEEL_REPORTS) as usize;
            self.write([0x1b, prefix, direction].repeat(count));
        } else {
            Self::scroll_history(terminal, lines);
        }
    }

    fn scroll_history(terminal: &mut Term<EventProxy>, lines: i32) {
        let history = terminal.history_size() as i32;
        if history != 0 {
            terminal
                .scroll_display(Scroll::Delta(lines.clamp(-history, history)));
        }
    }

    pub fn selectable_content(&self) -> String {
        self.term.lock().selection_to_string().unwrap_or_default()
    }

    pub fn has_selection(&self) -> bool {
        self.last_content.selectable_range.is_some()
    }

    fn buffer_bounds(term: &Term<EventProxy>) -> (Point, Point) {
        // Scrollback rows have negative indices and the visible screen starts at zero.
        let start = Point::new(Line(-(term.history_size() as i32)), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        (start, end)
    }

    /// The whole buffer as text, scrollback first and the visible screen last.
    ///
    /// [`Term::bounds_to_string`] trims trailing blanks, skips wide-character
    /// spacers, collapses tab runs, and joins `WRAPLINE` rows into logical lines.
    ///
    /// Unlike [`Self::renderable_content`] this reads the terminal itself, not
    /// the last synced snapshot of it.
    pub fn text(&self) -> Vec<String> {
        let term = self.term.lock();
        let (start, end) = Self::buffer_bounds(&term);
        term.bounds_to_string(start, end)
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn sync(&mut self) {
        let term = self.term.clone();
        let mut term = term.lock();
        self.internal_sync(&mut term);
    }

    fn internal_sync(&mut self, terminal: &mut Term<EventProxy>) {
        let selectable_range = match &terminal.selection {
            Some(s) => s.to_range(terminal),
            None => None,
        };

        let content = &mut self.last_content;
        let lines = terminal.screen_lines();
        let columns = terminal.columns();
        let offset = terminal.grid().display_offset();
        let resized = lines != content.grid.screen_lines()
            || columns != content.grid.columns();
        if resized {
            content.grid = Grid::new(lines, columns, 0);
            let group = content.cache_group;
            content.rows.resize_with(lines, || Cache::with_group(group));
        }
        // Alacritty reports viewport-relative rows. A direct grid scroll
        // (selection drag) can also change the viewport without VT damage.
        let full = resized || offset != content.display_offset;
        content.dirty.resize(lines, false);
        content.dirty.fill(full);
        match terminal.damage() {
            term::TermDamage::Full => content.dirty.fill(true),
            term::TermDamage::Partial(damage) => {
                for bounds in damage {
                    content.dirty[bounds.line] = true;
                }
            },
        }
        terminal.reset_damage();
        if (content.terminal_size.cell_width - self.size.cell_width).abs()
            > f32::EPSILON
            || content.terminal_size.cell_height != self.size.cell_height
        {
            content.invalidate();
        }
        if selectable_range != content.selectable_range {
            for range in [content.selectable_range, selectable_range]
                .into_iter()
                .flatten()
            {
                content.invalidate_lines(range.start.line, range.end.line);
            }
        }
        for (index, &dirty) in content.dirty.iter().enumerate() {
            if dirty {
                // Zero-width additions can modify an earlier cell in the row.
                let line = Line(index as i32);
                let source = &terminal.grid()[line - offset as i32];
                if full || &content.grid[line] != source {
                    content.grid[line][..].clone_from_slice(&source[..]);
                    content.rows[index].clear();
                }
            }
        }
        let cursor = terminal.grid().cursor.point;
        if cursor != content.cursor_point
            || terminal.mode().contains(TermMode::SHOW_CURSOR)
                != content.terminal_mode.contains(TermMode::SHOW_CURSOR)
        {
            let old_line = content.cursor_point.line;
            content.invalidate_lines(old_line, old_line);
            content.invalidate_lines(cursor.line, cursor.line);
        }
        content.history_size = terminal.history_size();
        content.display_offset = offset;
        content.cursor_point = cursor;
        content.selectable_range = selectable_range;
        content.cursor = terminal.grid()[cursor].clone();
        content.terminal_mode = *terminal.mode();
        content.terminal_size = self.size;
    }

    pub fn renderable_content(&self) -> &RenderableContent {
        &self.last_content
    }

    /// Based on alacritty/src/display/hint.rs > regex_match_at
    /// Retrieve the match, if the specified point is inside the content matching the regex.
    fn regex_match_at(
        &self,
        terminal: &Term<EventProxy>,
        point: Point,
        regex: &mut RegexSearch,
    ) -> Option<Match> {
        visible_regex_match_iter(terminal, regex)
            .filter_map(|rm| trim_url_match(terminal, rm))
            .find(|rm| rm.contains(&point))
    }
}

fn trim_url_match(terminal: &Term<EventProxy>, rm: Match) -> Option<Match> {
    use alacritty_terminal::term::cell::Flags;

    let grid = terminal.grid();
    let start = *rm.start();
    let end = *rm.end();
    let mut url = String::new();
    let mut cells = Vec::new();
    for row in start.line.0..=end.line.0 {
        let first_col = if row == start.line.0 {
            start.column.0
        } else {
            0
        };
        let last_col = if row == end.line.0 {
            end.column.0
        } else {
            grid.columns().saturating_sub(1)
        };
        for col in first_col..=last_col {
            let pos = Point::new(Line(row), Column(col));
            let cell = &grid[pos];
            if !cell.flags.intersects(
                Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
            ) {
                url.push(cell.c);
                url.extend(cell.zerowidth().into_iter().flatten().copied());
                let end_col = if cell.flags.contains(Flags::WIDE_CHAR)
                    && col + 1 < grid.columns()
                {
                    Column(col + 1)
                } else {
                    Column(col)
                };
                cells.push((url.len(), Point::new(Line(row), end_col)));
            }
        }
    }
    let trimmed_len = trim_url_end(&url);
    let scheme_end = url.find(':').map_or(0, |idx| {
        if url[idx + 1..].starts_with("//") {
            idx + 3
        } else {
            idx + 1
        }
    });
    if trimmed_len <= scheme_end {
        return None;
    }
    if trimmed_len == url.len() {
        return Some(rm);
    }
    let idx = cells
        .partition_point(|&(end_byte, _)| end_byte <= trimmed_len)
        .checked_sub(1)?;
    Some(start..=cells[idx].1)
}

fn trim_url_end(candidate: &str) -> usize {
    let unclosed = [('(', ')'), ('[', ']')]
        .into_iter()
        .filter_map(|(open, close)| {
            let mut stack = Vec::new();
            for (idx, ch) in candidate.char_indices() {
                if ch == open {
                    stack.push(idx);
                } else if ch == close {
                    stack.pop();
                }
            }
            stack.into_iter().next()
        })
        .min();
    let mut end = unclosed.unwrap_or(candidate.len());
    while end > 0 {
        let remaining = &candidate[..end];
        let Some(ch) = remaining.chars().next_back() else {
            break;
        };
        let trim = matches!(ch, ',' | '.' | ';' | ':' | '!' | '?' | '\'' | '*')
            || matches!(ch, ')' | ']') && {
                let open = if ch == ')' { '(' } else { '[' };
                remaining.chars().filter(|&c| c == ch).count()
                    > remaining.chars().filter(|&c| c == open).count()
            };
        if !trim {
            break;
        }
        end -= ch.len_utf8();
    }
    end
}

pub(crate) fn paste_bytes(input: Vec<u8>, bracketed: bool) -> Vec<u8> {
    if !bracketed {
        return input;
    }
    // ESC can close the bracketed paste early, and some shells terminate it on Ctrl-C.
    let mut out = Vec::with_capacity(input.len() + 12);
    out.extend_from_slice(b"\x1b[200~");
    out.extend(input.into_iter().filter(|&b| b != 0x1b && b != 0x03));
    out.extend_from_slice(b"\x1b[201~");
    out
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
    // Snapshot rows are viewport-relative. Cursor, selection and links
    // retain Alacritty's absolute line coordinates.
    pub grid: Grid<Cell>,
    pub display_offset: usize,
    pub history_size: usize,
    pub rows: Vec<Cache>,
    cache_group: iced_graphics::cache::Group,
    dirty: Vec<bool>,
    pub hovered_hyperlink: Option<RangeInclusive<Point>>,
    pub selectable_range: Option<SelectionRange>,
    pub cursor_point: Point,
    pub cursor: Cell,
    pub terminal_mode: TermMode,
    pub terminal_size: TerminalSize,
}

impl RenderableContent {
    pub fn invalidate(&self) {
        for cache in &self.rows {
            cache.clear();
        }
    }

    fn invalidate_lines(&self, first: Line, last: Line) {
        let offset = self.display_offset as i32;
        let start = (first.0 + offset).max(0) as usize;
        let end = (last.0 + offset + 1).max(0) as usize;
        for cache in self.rows.iter().take(end).skip(start) {
            cache.clear();
        }
    }

    fn set_hover(&mut self, range: Option<RangeInclusive<Point>>) {
        if self.hovered_hyperlink != range {
            for link in self.hovered_hyperlink.iter().chain(range.iter()) {
                self.invalidate_lines(link.start().line, link.end().line);
            }
            self.hovered_hyperlink = range;
        }
    }
}

impl Default for RenderableContent {
    fn default() -> Self {
        Self {
            grid: Grid::new(0, 0, 0),
            display_offset: 0,
            history_size: 0,
            rows: Vec::new(),
            cache_group: iced_graphics::cache::Group::unique(),
            dirty: Vec::new(),
            hovered_hyperlink: None,
            selectable_range: None,
            cursor_point: Point::default(),
            cursor: Cell::default(),
            terminal_mode: TermMode::empty(),
            terminal_size: TerminalSize::default(),
        }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        if let Transport::Local(notifier) = &self.transport {
            let _ = notifier.0.send(Msg::Shutdown);
        }
    }
}

#[derive(Clone)]
pub struct EventProxy(mpsc::Sender<Event>, WorkingDirectory);

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        if matches!(event, Event::ChildExit(_) | Event::Exit) {
            self.1.mark_exited();
        }
        let _ = self.0.try_send(event);
    }
}
