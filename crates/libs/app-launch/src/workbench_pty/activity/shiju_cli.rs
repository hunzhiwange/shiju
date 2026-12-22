//! shiju agent: crates/libs/tui-chat/src/{status_indicator_widget,chatwidget/constructor}.rs,
//! tui-composer/src/{footer,pending_input_preview}.rs, tui-approval and tui-user-input overlays,
//! crates/vw-tui/src/{onboarding,chatwidget,bottom_pane}/snapshots (including title preview).
//! No OSC 7501 or OSC 0/2 emitter or opt-in status environment variable found in the
//! vw-tui / cli-interaction path. Consume explicit reports when supplied by the host.

use super::{ProgramStatus, Snapshot, screen::ScreenHandle};
use ProgramStatus::{Blocked, Idle, Working};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if app_id != "shiju" {
        return None;
    }
    if let Some(status) = snapshot.osc7501().and_then(|state| state.status()) {
        return Some(status);
    }
    let title = snapshot.title().and_then(|title| {
        if title.starts_with("[ ! ] Action Required") {
            Some(Blocked)
        } else if title.split(" | ").any(|part| part == "Working") {
            Some(Working)
        } else {
            None
        }
    });
    match screen_status(snapshot) {
        Some(Blocked) => Some(Blocked),
        status => title.or(status),
    }
}

// Skip a replay consisting only of OSC records, including a partial last record.
fn osc_only(replay: &std::collections::VecDeque<u8>) -> bool {
    let mut bytes = replay.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte != 0x1b {
            return false;
        }
        match bytes.next() {
            None => return true,
            Some(b']') => {}
            _ => return false,
        }
        while let Some(byte) = bytes.next() {
            if byte == 7 || (byte == 0x1b && bytes.next_if_eq(&b'\\').is_some()) {
                break;
            }
        }
    }
    true
}

fn screen_status(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let ScreenHandle::Lazy { replay, .. } = &snapshot.screen
        && osc_only(replay)
    {
        return None;
    }
    let screen = snapshot.screen()?;
    let (rows, cols) = screen.size();
    // Inline mode can leave blank rows below the composer. Keep soft wraps intact.
    let end = (0..rows).rev().find(|&row| {
        (0..cols).any(|col| screen.cell(row, col).is_some_and(|cell| cell.has_contents()))
    })?;
    let text = screen.contents_between(end.saturating_sub(23), 0, end, cols).to_ascii_lowercase();
    let lines: Vec<_> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let last = *lines.last()?;
    let footer = lines[lines.len().saturating_sub(3)..].join(" ");
    if text.contains("t r a n s c r i p t")
        || footer.contains("reverse-i-search:")
        || last.contains("esc restore")
    {
        return None;
    }
    if footer.ends_with("enter to proceed | esc to go back")
        && footer.contains("unanswered question(s)")
    {
        return Some(Blocked);
    }
    if last.contains("esc to go back") {
        return None;
    }
    if last.contains("to submit answer")
        || (footer.contains("to submit answer") && last.ends_with("to interrupt"))
        || footer.ends_with("press enter to confirm or esc to cancel")
        || (footer.ends_with("esc to cancel")
            && (footer.contains("enter to submit")
                || text.contains("finish signing in via your browser")))
        || (footer.ends_with("press enter to continue")
            && text.contains("do you trust the contents of this directory?"))
    {
        return Some(Blocked);
    }

    let tail = &lines[lines.len().saturating_sub(8)..];
    if tail.iter().any(|line| {
        matches!(
            *line,
            "command"
                | "file change"
                | "network access"
                | "additional permissions"
                | "external question"
        )
    }) && tail.iter().any(|line| line.starts_with("› ") && line.contains(". "))
        && (last.ends_with(". cancel")
            || last.ends_with(". deny")
            || last.ends_with(". reject edits"))
    {
        return Some(Blocked);
    }

    let prompt = tail.iter().rposition(|line| line.starts_with("› ") || *line == "›");
    let before = prompt.map_or(tail, |idx| &tail[..idx]);
    let header_end =
        before.iter().rposition(|line| !line.starts_with("↳ ")).map_or(0, |idx| idx + 1);
    if before.last().is_some_and(|line| is_indicator(line))
        || before[..header_end].join(" ").ends_with("(press esc to interrupt and send immediately)")
    {
        return Some(Working);
    }
    if tail.len() - prompt? > 5 {
        return None;
    }
    if last.starts_with("esc interrupt") || last.starts_with("tab queue") {
        return Some(Working);
    }
    if last.starts_with("? shortcuts")
        || last.starts_with("? for shortcuts")
        || last.starts_with("enter send")
        || last == "› compose a shiju task"
    {
        return Some(Idle);
    }
    None
}

fn is_indicator(line: &str) -> bool {
    line.starts_with("• ")
        && line
            .strip_suffix("s • esc to interrupt)")
            .and_then(|prefix| prefix.rsplit_once(" ("))
            .is_some_and(|(_, seconds)| seconds.parse::<u64>().is_ok())
}

#[cfg(test)]
#[path = "shiju_cli_tests.rs"]
mod tests;
