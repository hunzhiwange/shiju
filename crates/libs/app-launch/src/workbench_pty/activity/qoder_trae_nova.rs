// Static evidence from installed builds. No status-reporting environment switch
// or stateful OSC 9;4 found for task 9. OSC 7501 is the shared host protocol
// (including traecli), not Qoder's 7501 capability query.
// Qoder CLI 1.1.88 bundle/qodercli.js: ryt dynamic OSC 0, loading.cancelAndTimer
// and the submit review. CLI_TITLE changes the label only.
// TRAE 0.121.3 (Go conf.Version): AskUserQuestionRenderer review strings.
// No distinct busy/idle boundary verified in the binary.
// Nova 1.1.65 dist/cli.js: s9s/odi question hints and IVe active timer.
// The input and shortcut tips alone do not establish idle.
use super::{ProgramStatus, Snapshot, screen::ScreenHandle};
use ProgramStatus::{Blocked, Idle, Working};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(status) = snapshot.osc7501().and_then(|state| state.status()) {
        return Some(status);
    }
    if app_id == "qoder"
        && let Some(title) = snapshot.title()
        && let Some((label, state)) = title.trim_end().rsplit_once(" | ")
        && let Some((icon, session)) = label.split_once(' ')
        && !session.trim().is_empty()
    {
        match (icon, state) {
            ("✦", "Working") => return Some(Working),
            ("▲", "Action Required") => return Some(Blocked),
            ("◇", "Ready") => return Some(Idle),
            _ => {}
        }
    }

    // Skip metadata-only replays before asking the lazy handle for a grid.
    if let ScreenHandle::Lazy { replay, .. } = &snapshot.screen {
        let mut bytes = replay.iter().copied();
        loop {
            match bytes.next()? {
                0x1b => {
                    if bytes.next()? != b']' {
                        break;
                    }
                    let mut esc = false;
                    loop {
                        let byte = bytes.next()?;
                        if matches!(byte, 7 | 0x18 | 0x1a) || (esc && byte == b'\\') {
                            break;
                        }
                        esc = byte == 0x1b;
                    }
                }
                0..=32 => continue,
                _ => break,
            }
        }
    }

    // contents_between rejoins soft wraps while keeping separate logical rows.
    let tail = snapshot.bottom_text(10)?;
    let mut lines = tail.lines().rev().map(str::trim).filter(|s| !s.is_empty());
    let last = lines.next()?;
    match app_id {
        "qoder" => {
            if matches!(last, "Cancel" | "❯ Cancel")
                && matches!(
                    (last, lines.next()),
                    ("Cancel", Some("❯ Submit answers")) | ("❯ Cancel", Some("Submit answers"))
                )
                && lines.next() == Some("Ready to submit your answers?")
            {
                return Some(Blocked);
            }
            let (spinner, rest) = last.split_once(' ')?;
            if spinner.chars().count() != 1 || !"⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(spinner) {
                return None;
            }
            let duration = rest
                .strip_suffix(')')
                .and_then(|s| s.rsplit_once("(esc to cancel, "))
                .or_else(|| rest.strip_suffix('）')?.rsplit_once("（按 esc 取消，"))?
                .1;
            elapsed(duration).then_some(Working)
        }
        "trae" => {
            let cancel = if last == "Enter to select · Tab/Arrow keys to navigate · Esc to cancel"
            {
                lines.next()?
            } else {
                last
            };
            (cancel.ends_with("2. Cancel")
                && lines.next()?.ends_with("1. Submit answers")
                && lines.next()? == "Ready to submit your answers?")
                .then_some(Blocked)
        }
        "nova" => {
            // zWs appends an optional countdown below the navigation row.
            let last = if last == "⏱ Auto-select paused · waiting for your answer"
                || (last.starts_with("⏱ Auto-selects (Recommended) in ")
                    && last.ends_with(" · any key pauses"))
            {
                lines.next()?
            } else {
                last
            };
            if matches!(
                last,
                "Esc cancel & stop • ←/→ steps • ↑/↓ focus"
                    | "Esc cancel & stop • ←/→ cursor at edges; Shift+←/→ steps"
                    | "Esc choices • ←/→ cursor at edges; Shift+←/→ steps"
            ) {
                let hint = lines.next()?;
                return (hint.starts_with("Press Enter to ")
                    || hint.starts_with("Space to toggle")
                    || hint.starts_with("Tab to confirm")
                    || hint.starts_with("Enter to "))
                .then_some(Blocked);
            }
            let line = last.strip_prefix("● ").or_else(|| last.strip_prefix("○ "))?;
            let line = line.split_once(" · Tip: ").map_or(line, |(main, _)| main);
            let (word, duration) = line.strip_suffix(')')?.rsplit_once(" (")?;
            if !matches!(
                word,
                "Thinking..."
                    | "Running tool..."
                    | "Compassing"
                    | "Orienting"
                    | "Vibing"
                    | "Iterating"
                    | "Synthesizing"
                    | "Formulating"
                    | "Ascending"
                    | "Innovating"
                    | "Azimuthing"
                    | "Triangulating"
                    | "Orienteering"
                    | "Trajectoring"
                    | "Navigating"
                    | "Resolving"
                    | "Cartographing"
                    | "Illuminating"
                    | "Forging"
                    | "Orchestrating"
                    | "Working"
                    | "Crafting"
                    | "Polishing"
                    | "Refining"
                    | "Untangling"
                    | "Aligning"
                    | "Progressing"
            ) {
                return None;
            }
            (duration == "1 second"
                || duration.strip_suffix(" seconds").is_some_and(number)
                || elapsed(duration))
            .then_some(Working)
        }
        _ => None,
    }
}

fn number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn elapsed(s: &str) -> bool {
    let mut units = "dhms".chars();
    !s.is_empty()
        && s.split(' ').all(|part| {
            let Some(unit) = part.chars().last() else { return false };
            units.any(|u| u == unit) && part.strip_suffix(unit).is_some_and(number)
        })
}

#[cfg(test)]
#[path = "qoder_trae_nova_tests.rs"]
mod tests;
