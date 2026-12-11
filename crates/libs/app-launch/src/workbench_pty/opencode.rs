use std::collections::VecDeque;

use super::{ProgramStatus, PtySize};

#[derive(Default)]
pub(super) enum Activity {
    #[default]
    Pending,
    Screen {
        parser: Box<vt100::Parser>,
        cached: Option<ProgramStatus>,
    },
    Reported(Option<ProgramStatus>),
}

impl Activity {
    // OSC 7501's root summarizes all tabs. Per-session updates and clears have an id.
    pub(super) fn report(&mut self, payload: &str) {
        let mut app = "";
        let mut state = "";
        for field in payload.split(':') {
            match field.split_once('=') {
                Some(("id", _)) => return,
                Some(("app", value)) => app = value,
                Some(("state", value)) => state = value,
                _ => {}
            }
        }
        let status = match (app, state) {
            ("opencode", "idle") => Some(ProgramStatus::Idle),
            ("opencode", "working") => Some(ProgramStatus::Working),
            ("opencode", "blocked") => Some(ProgramStatus::Blocked),
            ("", "clear") if matches!(self, Self::Reported(_)) => None,
            _ => return,
        };
        *self = Self::Reported(status);
    }

    pub(super) fn status(&mut self, size: PtySize, replay: &VecDeque<u8>) -> Option<ProgramStatus> {
        // Only a queried OpenCode PTY without native reports needs a screen.
        // Bootstrap it once, then follow redraws even when the pane is hidden.
        if matches!(self, Self::Pending) && !replay.is_empty() && supported_size(size) {
            let mut parser = vt100::Parser::new(size.rows, size.cols, 0);
            let (first, second) = replay.as_slices();
            parser.process(first);
            parser.process(second);
            *self = Self::Screen { parser: Box::new(parser), cached: None };
        }
        match self {
            Self::Pending => None,
            Self::Reported(status) => *status,
            Self::Screen { parser, cached } => {
                if cached.is_none() {
                    *cached = screen_status(parser.screen());
                }
                *cached
            }
        }
    }

    pub(super) fn observe(&mut self, output: &[u8]) {
        if let Self::Screen { parser, cached } = self {
            parser.process(output);
            *cached = None;
        }
    }

    pub(super) fn resize(&mut self, size: PtySize) {
        if let Self::Screen { parser, cached } = self {
            if supported_size(size) {
                parser.screen_mut().set_size(size.rows, size.cols);
                *cached = None;
            } else {
                *self = Self::Pending;
            }
        }
    }
}

// Terminal dimensions come from the client. Never allocate an unbounded grid.
fn supported_size(size: PtySize) -> bool {
    (1..=256).contains(&size.rows) && (2..=512).contains(&size.cols)
}

fn screen_status(screen: &vt100::Screen) -> Option<ProgramStatus> {
    let (rows, cols) = screen.size();
    let mut bottom = screen.contents_between(rows.saturating_sub(12), 0, rows - 1, cols);
    bottom.make_ascii_lowercase();
    let footer = bottom.trim_end().lines().next_back()?.trim_start();
    let permission =
        bottom.lines().any(|line| line.trim_start().starts_with("△ permission required"))
            || (footer.contains("⇆ select") && footer.contains("enter confirm"));
    let question = footer.contains("esc dismiss")
        && (footer.contains("↑↓ select") || footer.contains("⇆ tab"))
        && ["enter confirm", "enter submit", "enter toggle"].iter().any(|&s| footer.contains(s));
    if permission || question {
        return Some(ProgramStatus::Blocked);
    }

    // Restrict busy hints to the live footer. Replies and prompts can quote them.
    let spinner = footer.chars().take_while(|&ch| matches!(ch, '■' | '⬝')).count() >= 4;
    if spinner
        || footer.contains("esc to interrupt")
        || footer.contains("ctrl+c to interrupt")
        || ((footer.contains("opencode") || footer.starts_with("[⋯]"))
            && (footer.contains("esc interrupt") || footer.contains("esc again to interrupt")))
    {
        return Some(ProgramStatus::Working);
    }
    screen.alternate_screen().then_some(ProgramStatus::Idle)
}
