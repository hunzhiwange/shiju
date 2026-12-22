//! Copilot 1.0.105, copilot.tgz cli-main.js: setProgramStatus (7501 on TTY),
//! PROGRESS_INDETERMINATE (9;4;3;0), enqueue shortcut and commands/help footer.
//! Cursor 2026.11.11-b912975, *.index.js: composer rightPlaceholder and
//! operation approval options. No native 7501 or 9;4 reporter found.
//! Factory Droid 1.9.0, embedded @factory/cli: hp1/xp1 emit 7501 after a
//! capability probe, Ghostty progress uses 9;4;3; (GHOSTTY_ENABLE_ST only
//! duplicates the terminator). Yd1, folderTrust, askUser and placeholders
//! supply the grid signals. Titles name sessions, not activity. No environment
//! opt-in needed for task 9. Shared progress_for currently excludes these IDs,
//! so only consume exact progress records in metadata-only replay.

use super::{ProgramStatus, Snapshot, screen::ScreenHandle};
use ProgramStatus::{Blocked, Idle, Working};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(report) = snapshot.osc7501() {
        return report.status();
    }
    if let ScreenHandle::Lazy { replay, .. } = &snapshot.screen
        && let Some(progress) = metadata_only(app_id, replay)
    {
        return progress.then_some(Working);
    }
    let text = snapshot.bottom_text(24)?;
    let mut rows =
        text.lines().map(str::trim).filter(|line| line.chars().any(char::is_alphanumeric)).rev();
    let last = rows.next()?;
    let above: Vec<_> = rows.take(8).collect();
    match app_id {
        "copilot" => {
            if last.ends_with("enter to select · esc to cancel")
                && above.iter().any(|s| s.ends_with("No, and tell Copilot what to do differently"))
                || last.ends_with("enter to submit · esc to cancel")
                    && above.iter().any(|s| {
                        s.ends_with(" needs your input") || s.ends_with(" needs a password")
                    })
            {
                return Some(Blocked);
            }
            if ["ctrl+q enqueue", "ctrl+enter enqueue"].iter().any(|hint| last.ends_with(hint))
                && (last.contains("interrupt · ")
                    || last.contains("cancel · ")
                    || last.starts_with("ctrl+"))
            {
                return Some(Working);
            }
            (matches!(last, "/ commands · ? help" | "/ commands · ? help · tab next tab"))
                .then_some(Idle)
        }
        "cursor" => {
            if last.ends_with("(esc or n)")
                && last.contains("Skip")
                && above.iter().any(|s| {
                    s.contains("(y)")
                        && (s.contains("Allow once")
                            || s.contains("Run (once)")
                            || s.contains("Run outside sandbox (once)"))
                })
                && above.iter().any(|s| {
                    s.ends_with("Read this file?")
                        || s.ends_with("Run this command?")
                        || s.ends_with("Run this command outside the sandbox?")
                })
            {
                return Some(Blocked);
            }
            let input = if matches!(
                last,
                "Plan (shift+tab to cycle)"
                    | "Ask (shift+tab to cycle)"
                    | "Debug (shift+tab to cycle)"
            ) {
                *above.first()?
            } else {
                last
            };
            let prompt = input.trim_start_matches(|c: char| !c.is_alphanumeric());
            if prompt.ends_with("ctrl+c to stop")
                && (prompt == "ctrl+c to stop"
                    || prompt.starts_with("Add a follow-up")
                    || prompt.contains("  ctrl+c to stop"))
            {
                return Some(Working);
            }
            matches!(
                prompt,
                "Plan, search, build anything"
                    | "Add a follow-up"
                    | "Add a follow-up — /plan to review and build"
            )
            .then_some(Idle)
        }
        "droid" => {
            if matches!(last, "Enter to confirm · Esc to exit" | "Enter to confirm · Esc to cancel")
                && above.iter().any(|s| s.ends_with("1. Trust this folder"))
                && above.iter().any(|s| {
                    s.ends_with("2. Exit without trusting")
                        || s.ends_with("2. Don't trust (cancel)")
                })
                || matches!(last, "ESC to stop" | "ESC stop agent")
                    && above.iter().any(|s| s.contains("ASK USER"))
            {
                return Some(Blocked);
            }
            if last.ends_with("(Press ESC to stop)") {
                let label = last.trim_start_matches(|c: char| !c.is_alphanumeric());
                if label.starts_with("Waiting for tool confirmation...") {
                    return Some(Blocked);
                }
                if [
                    "Thinking...",
                    "Streaming...",
                    "Invoking tools...",
                    "Executing...",
                    "Compressing history...",
                ]
                .iter()
                .any(|hint| label.starts_with(hint))
                {
                    return Some(Working);
                }
            }
            let prompt = last.trim_start_matches(|c: char| !c.is_alphanumeric());
            matches!(
                prompt,
                r#"Try "How do I handle errors in async functions?""#
                    | r#"Try "Write unit tests for this file""#
                    | r#"Try "Search the documentation for this library""#
                    | r#"Try "Optimize the performance of this component""#
                    | r#"Try "Debug why users can't login""#
                    | r#"Try "Implement a REST endpoint for user data""#
                    | r#"Try "Add proper error handling to API calls""#
                    | r#"Try "Set up GitHub Actions for CI/CD""#
                    | r#"Try "Fix all lint warnings""#
                    | r#"Try "Create a PR with these changes""#
                    | r#"Try "Review the changes in my current branch""#
                    | r#"Try "Explain how the codebase is organized""#
                    | r#"Type "Review this code for security issues""#
            )
            .then_some(Idle)
        }
        _ => None,
    }
}

// None means the replay contains non-OSC bytes and needs the grid. Do not
// allocate a parser for titles, foreign reporters or a split last sequence.
fn metadata_only(app: &str, replay: &std::collections::VecDeque<u8>) -> Option<bool> {
    let mut working = false;
    let mut i = 0;
    while i < replay.len() {
        if replay[i] != 0x1b {
            return None;
        }
        if i + 1 == replay.len() {
            break;
        }
        if replay[i + 1] != b']' {
            return None;
        }
        i += 2;
        let start = i;
        while i < replay.len() && !matches!(replay[i], 7 | 0x1b) {
            i += 1;
        }
        if i == replay.len() {
            break;
        }
        let end = i;
        if replay[i] == 0x1b {
            if replay.get(i + 1) != Some(&b'\\') {
                continue;
            }
            i += 1;
        }
        i += 1;
        let payload = replay.range(start..end).copied();
        if payload.clone().take(4).eq(*b"9;4;") {
            working = match app {
                "copilot" => payload.eq(*b"9;4;3;0"),
                "droid" => payload.eq(*b"9;4;3;"),
                _ => false,
            };
        }
    }
    Some(working)
}

#[cfg(test)]
#[path = "copilot_cursor_droid_tests.rs"]
mod tests;
