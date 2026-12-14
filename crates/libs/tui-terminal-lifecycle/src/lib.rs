use std::io;
use std::io::Stdout;
use std::io::Write;

use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TerminalMode {
    #[default]
    Inline,
    Alternate,
}

trait TerminalControl {
    fn enable_raw_mode(&mut self) -> io::Result<()>;
    fn disable_raw_mode(&mut self) -> io::Result<()>;
    fn enter_alternate_screen(&mut self) -> io::Result<()>;
    fn leave_alternate_screen(&mut self) -> io::Result<()>;
    fn enable_bracketed_paste(&mut self) -> io::Result<()>;
    fn disable_bracketed_paste(&mut self) -> io::Result<()>;
    fn enable_mouse_capture(&mut self) -> io::Result<()>;
    fn disable_mouse_capture(&mut self) -> io::Result<()>;
    fn hide_cursor(&mut self) -> io::Result<()>;
    fn show_cursor(&mut self) -> io::Result<()>;
}

#[derive(Debug)]
struct CrosstermControl<W> {
    writer: W,
}

impl<W> CrosstermControl<W> {
    fn new(writer: W) -> Self {
        Self { writer }
    }
}

impl<W: Write> TerminalControl for CrosstermControl<W> {
    fn enable_raw_mode(&mut self) -> io::Result<()> {
        enable_raw_mode()
    }

    fn disable_raw_mode(&mut self) -> io::Result<()> {
        disable_raw_mode()
    }

    fn enter_alternate_screen(&mut self) -> io::Result<()> {
        execute!(self.writer, EnterAlternateScreen)
    }

    fn leave_alternate_screen(&mut self) -> io::Result<()> {
        execute!(self.writer, LeaveAlternateScreen)
    }

    fn enable_bracketed_paste(&mut self) -> io::Result<()> {
        execute!(self.writer, EnableBracketedPaste)
    }

    fn disable_bracketed_paste(&mut self) -> io::Result<()> {
        execute!(self.writer, DisableBracketedPaste)
    }

    fn enable_mouse_capture(&mut self) -> io::Result<()> {
        execute!(self.writer, EnableMouseCapture)
    }

    fn disable_mouse_capture(&mut self) -> io::Result<()> {
        execute!(self.writer, DisableMouseCapture)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        execute!(self.writer, Hide)
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        execute!(self.writer, Show)
    }
}

struct TerminalSession<C: TerminalControl> {
    control: C,
    raw_mode: bool,
    alternate_screen: bool,
    bracketed_paste: bool,
    mouse_capture: bool,
    cursor_hidden: bool,
    restored: bool,
}

impl<C: TerminalControl> TerminalSession<C> {
    fn enter(control: C, mode: TerminalMode) -> io::Result<Self> {
        let mut session = Self {
            control,
            raw_mode: false,
            alternate_screen: false,
            bracketed_paste: false,
            mouse_capture: false,
            cursor_hidden: false,
            restored: false,
        };
        session.control.enable_raw_mode()?;
        session.raw_mode = true;
        if mode == TerminalMode::Alternate {
            session.control.enter_alternate_screen()?;
            session.alternate_screen = true;
        }
        session.control.enable_bracketed_paste()?;
        session.bracketed_paste = true;
        session.control.enable_mouse_capture()?;
        session.mouse_capture = true;
        session.control.hide_cursor()?;
        session.cursor_hidden = true;
        Ok(session)
    }

    fn restore(&mut self) -> io::Result<()> {
        if self.restored {
            return Ok(());
        }
        let mut first_error = None;
        if self.cursor_hidden {
            record_restore_result(&mut first_error, self.control.show_cursor());
            self.cursor_hidden = false;
        }
        if self.mouse_capture {
            record_restore_result(&mut first_error, self.control.disable_mouse_capture());
            self.mouse_capture = false;
        }
        if self.bracketed_paste {
            record_restore_result(&mut first_error, self.control.disable_bracketed_paste());
            self.bracketed_paste = false;
        }
        if self.alternate_screen {
            record_restore_result(&mut first_error, self.control.leave_alternate_screen());
            self.alternate_screen = false;
        }
        if self.raw_mode {
            record_restore_result(&mut first_error, self.control.disable_raw_mode());
            self.raw_mode = false;
        }
        self.restored = true;
        first_error.map_or(Ok(()), Err)
    }
}

impl<C: TerminalControl> Drop for TerminalSession<C> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn record_restore_result(slot: &mut Option<io::Error>, result: io::Result<()>) {
    if let Err(error) = result
        && slot.is_none()
    {
        *slot = Some(error);
    }
}

fn run_with_control<C, T>(
    control: C,
    mode: TerminalMode,
    operation: impl FnOnce() -> io::Result<T>,
) -> io::Result<T>
where
    C: TerminalControl,
{
    let mut session = TerminalSession::enter(control, mode)?;
    let operation_result = operation();
    let restore_result = session.restore();
    match operation_result {
        Err(error) => Err(error),
        Ok(value) => restore_result.map(|()| value),
    }
}

pub fn run_terminal<T>(
    mode: TerminalMode,
    operation: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    run_with_control(CrosstermControl::new(std::io::stdout()), mode, operation)
}

pub fn with_native_selection<T>(
    mode: TerminalMode,
    operation: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    with_selection_control(CrosstermControl::new(std::io::stdout()), mode, operation)
}

fn with_selection_control<C: TerminalControl, T>(
    control: C,
    mode: TerminalMode,
    operation: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    let mut selection = NativeSelection {
        control,
        alternate: mode == TerminalMode::Inline,
        restored: false,
    };
    selection.control.disable_mouse_capture()?;
    if selection.alternate {
        selection.control.enter_alternate_screen()?;
    }
    let result = operation();
    let restore = selection.restore();
    match result {
        Err(error) => Err(error),
        Ok(value) => restore.map(|()| value),
    }
}

struct NativeSelection<C: TerminalControl> {
    control: C,
    alternate: bool,
    restored: bool,
}

impl<C: TerminalControl> NativeSelection<C> {
    fn restore(&mut self) -> io::Result<()> {
        if self.restored {
            return Ok(());
        }
        let mut error = None;
        if self.alternate {
            record_restore_result(&mut error, self.control.leave_alternate_screen());
        }
        record_restore_result(&mut error, self.control.enable_mouse_capture());
        self.restored = true;
        error.map_or(Ok(()), Err)
    }
}

impl<C: TerminalControl> Drop for NativeSelection<C> {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[derive(Debug)]
pub struct ExternalEditorSuspension {
    inner: EditorSuspension<CrosstermControl<Stdout>>,
}

impl ExternalEditorSuspension {
    pub fn suspend(mode: TerminalMode) -> io::Result<Self> {
        Ok(Self { inner: EditorSuspension::suspend(
            CrosstermControl::new(io::stdout()), mode,
        )? })
    }

    pub fn resume(mut self) -> io::Result<()> {
        self.inner.restore()
    }
}

#[derive(Debug)]
struct EditorSuspension<C: TerminalControl> {
    control: C,
    mode: TerminalMode,
    restored: bool,
}

impl<C: TerminalControl> EditorSuspension<C> {
    fn suspend(control: C, mode: TerminalMode) -> io::Result<Self> {
        let mut guard = Self { control, mode, restored: false };
        guard.control.show_cursor()?;
        guard.control.disable_mouse_capture()?;
        guard.control.disable_bracketed_paste()?;
        if mode == TerminalMode::Alternate {
            guard.control.leave_alternate_screen()?;
        }
        guard.control.disable_raw_mode()?;
        Ok(guard)
    }

    fn restore(&mut self) -> io::Result<()> {
        if self.restored { return Ok(()); }
        let mut error = None;
        record_restore_result(&mut error, self.control.enable_raw_mode());
        if self.mode == TerminalMode::Alternate {
            record_restore_result(&mut error, self.control.enter_alternate_screen());
        }
        record_restore_result(&mut error, self.control.enable_bracketed_paste());
        record_restore_result(&mut error, self.control.enable_mouse_capture());
        record_restore_result(&mut error, self.control.hide_cursor());
        self.restored = error.is_none();
        error.map_or(Ok(()), Err)
    }
}

impl<C: TerminalControl> Drop for EditorSuspension<C> {
    fn drop(&mut self) { let _ = self.restore(); }
}

pub type Terminal = tui_terminal::Terminal<ratatui::backend::CrosstermBackend<Stdout>>;

#[cfg(test)]
mod tests;
