//! dimcode 0.5.28 (dimcode-darwin-arm64/bin/dimcode, embedded TUI):
//! createProgramStatusReporter sends OSC 7501 app=dim by default. Respect
//! DIM_TERMINAL_STATUS=off. DIM_TERMINAL_PROGRESS=on enables optional OSC 9;4
//! (3 running, 4;100 waiting, 0 clear), task 9 must allow dimcode in
//! OscTracker::progress_for before this optional fallback can reach detect.
//! No environment injection needed. OSC 0/2 carries the session name.
//! dirac-cli 0.5.24 (dist/source/cli/src): ChatView sets OSC 0 from user input.
//! No 7501, 9;4 or status opt-in found. ChatFooter uses shared/taskStatusProjection.

use super::{OscProgress, ProgramStatus, Snapshot, screen::ScreenHandle};
use ProgramStatus::{Blocked, Idle, Working};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if !matches!(app_id, "dimcode" | "dirac") {
        return None;
    }
    if let Some(state) = snapshot.osc7501() {
        return state.status();
    }
    if app_id == "dimcode" {
        match snapshot.osc9_4() {
            Some(OscProgress::InProgress) => return Some(Working),
            Some(OscProgress::Paused) => return Some(Blocked),
            _ => {}
        }
    }
    if let ScreenHandle::Lazy { replay, .. } = &snapshot.screen
        && osc_only(replay)
    {
        return None;
    }
    // contents_between rejoins soft wraps, including the elapsed-time hint.
    let text = snapshot.bottom_text(32)?;
    let rows: Vec<_> = text.trim_end().lines().map(str::trim).collect();
    if app_id == "dimcode" { dim_status(&rows) } else { dirac_status(&rows) }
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

// Scrollback renderComposer precedes interaction panels and buildStatusLine.
fn dim_status(rows: &[&str]) -> Option<ProgramStatus> {
    let (footer, body) = rows.split_last()?;
    let (_, status) = footer.split_once("⏵⏵ ")?;
    let prompt = body.iter().rposition(|row| row.starts_with("│ › "))?;
    let fields = status.split("  ").map(str::trim);
    for field in fields {
        match field.split(" · ").next()? {
            "answer required" | "permission required" | "需要回答" | "需要授权" => {
                return Some(Blocked);
            }
            "esc interrupt" | "Esc 中断" | "compacting…" | "正在压缩…" => {
                return Some(Working);
            }
            _ => {}
        }
    }
    let panel = &body[prompt + 1..];
    if panel.iter().any(|row| {
        matches!(
            row.trim_matches('│').trim(),
            "Permission required" | "需要权限" | "? AskUserQuestion"
        )
    }) && panel.iter().any(|row| {
        row.contains("tab to switch  enter confirm")
            || row.contains("tab 切换  enter 确认")
            || row.contains("Esc cancel")
    }) {
        return Some(Blocked);
    }
    let placeholder = body[prompt].trim_matches('│').trim();
    (matches!(placeholder, "› Ask anything..." | "› 输入任何内容..." | "› 輸入任何問題...")
        && panel.last()?.starts_with("╰─"))
    .then_some(Idle)
}

fn dirac_status(rows: &[&str]) -> Option<ProgramStatus> {
    // ChatInputBar followed by the four ChatFooter rows. Only inspect the
    // status next to the model, never a label in the transcript or repo name.
    let input = rows.iter().rposition(|row| row.starts_with("╭─"))?;
    let (activity, composer) = rows.split_at(input);
    let end = composer.iter().position(|row| row.starts_with("╰─"))?;
    let [hint, model, _, settings] = &composer[end + 1..] else {
        return None;
    };
    if !hint.contains("Ctrl+↑") || !settings.trim_start_matches("⏵⏵ ").starts_with("Auto-approve")
    {
        return None;
    }
    let activity = activity.iter().rev().copied().filter(|row| !row.is_empty());
    let mut tail = activity.take(2);
    let last = tail.next().unwrap_or_default();
    if ["Ready", "Done", "Cancelled"].iter().any(|&label| model.ends_with(label)) {
        return Some(Idle);
    }
    if model.ends_with("Needs input")
        || composer[1..end].iter().any(|row| {
            row.trim_start_matches('│').trim_start().starts_with("(1-") && row.contains(" or type)")
        })
        || (last.starts_with("╰─")
            && tail.clone().next().is_some_and(|row| {
                let hint = row.trim_matches('│').split_whitespace().collect::<Vec<_>>().join(" ");
                matches!(hint.as_str(), "y approve n deny" | "Type response and press Enter")
            }))
    {
        return Some(Blocked);
    }
    if [
        "Preparing",
        "Sending",
        "Reasoning",
        "Writing",
        "Streaming toolcall",
        "Running tool",
        "Composing",
        "Stopping",
    ]
    .iter()
    .any(|&label| {
        model
            .strip_suffix(label)
            .is_some_and(|prefix| prefix.trim_end().ends_with(['|', '/', '-', '\\']))
    }) {
        return Some(Working);
    }
    // ThinkingIndicator may append one breadcrumb below the spinner.
    let spinner = if last.starts_with("└ Last:") { tail.next()? } else { last };
    let (glyph, message) = spinner.split_once(' ')?;
    (matches!(glyph, "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏")
        && (message.starts_with("Acting... (") || message.starts_with("Planning... ("))
        && message.ends_with("s · esc to interrupt)"))
    .then_some(Working)
}

#[cfg(test)]
#[path = "dim_dirac_tests.rs"]
mod tests;
