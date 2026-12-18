//! Native terminal activity detection for Oh My Pi (`omp`) and OpenClaw (`openclaw`).
//!
//! Verified package evidence & Task 8 launch-environment notes:
//! - `omp` (`@oh-my-pi/pi-coding-agent` v18.22.0):
//!   - `terminal.programStatus` (`OSC 7501` root record with `app=omp`) and
//!     `tui.titleState` (`π >` / `π <spinner>` / `π !`) are both enabled by
//!     default (`default: true` in `src/modes/settings.ts`) with no environment
//!     variable switch needed. Do NOT inject `TERM_PROGRAM=tern` (triggers TSP
//!     `ESC _ tsp;hello` surface negotiation); `WARP_CLI_AGENT_PROTOCOL_VERSION`
//!     emits `OSC 777` rather than `OSC 7501`.
//! - `openclaw` (`openclaw` v2026.10.10 & v2026.11.1):
//!   - `openclaw tui` (and bare `openclaw` when configured, via `runTui` in
//!     `src/tui/tui.ts`) does not emit `OSC 7501` or `OSC 0/2` titles.
//!   - `packages/terminal-core/src/osc-progress.ts` (`OSC 9;4`) is only wired to
//!     non-TUI CLI diagnostic/health commands (`openclaw health`, `gateway status`,
//!     `probe`), never to `openclaw tui`; `OSC 9;4` is intentionally ignored for
//!     `"openclaw"` so gateway probes never false-report `Working`. No status
//!     environment variable should be injected for `"openclaw"`.

use std::collections::VecDeque;

use super::{OscProgress, ProgramStatus, Snapshot, screen::ScreenHandle};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    match app_id {
        "omp" => detect_omp(snapshot),
        "openclaw" => detect_openclaw(snapshot),
        _ => None,
    }
}

fn detect_omp(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }
    if let Some(title) = snapshot.title()
        && let Some(status) = detect_omp_title(title)
    {
        return Some(status);
    }

    let has_omp_title = snapshot.title().is_some_and(omp_title_has_brand);
    if let Some(lines) = active_screen_lines(snapshot) {
        let tail = &lines[lines.len().saturating_sub(10)..];
        if omp_screen_is_blocked(tail) {
            return Some(ProgramStatus::Blocked);
        }
        if let Some(status) = detect_omp_screen_turn(tail) {
            if status == ProgramStatus::Idle
                && matches!(snapshot.osc9_4(), Some(OscProgress::InProgress))
            {
                return Some(ProgramStatus::Working);
            }
            return Some(status);
        }
        if has_omp_title && matches!(snapshot.osc9_4(), Some(OscProgress::InProgress)) {
            return Some(ProgramStatus::Working);
        }
        return None;
    }

    (has_omp_title && matches!(snapshot.osc9_4(), Some(OscProgress::InProgress)))
        .then_some(ProgramStatus::Working)
}

fn omp_title_has_brand(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed == "π" || trimmed.starts_with("π:") || trimmed.starts_with("π ")
}

fn detect_omp_title(title: &str) -> Option<ProgramStatus> {
    let rest = title.trim().strip_prefix("π ")?;
    let separator = rest.split_whitespace().next()?;
    match separator {
        ">" => Some(ProgramStatus::Idle),
        "!" => Some(ProgramStatus::Blocked),
        ":"
        | "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏"
        | "○" | "◔" | "◑" | "◕" | "●"
        | "⠁" | "⠂" | "⠄" | "⠠" | "⠐" | "⠈"
        | "-" | "\\" | "|" | "/" => Some(ProgramStatus::Working),
        _ => None,
    }
}

fn omp_screen_is_blocked(tail: &[String]) -> bool {
    let recent = &tail[tail.len().saturating_sub(6)..];
    if recent.iter().any(|line| {
        let trimmed = line.trim();
        (trimmed.contains(" approve · ") && trimmed.contains(" deny"))
            || (trimmed.starts_with("Ask")
                && trimmed.contains("hidden:")
                && trimmed.contains(" show")
                && trimmed.contains(" cancel"))
    }) {
        return true;
    }

    let has_panel_border = tail.iter().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("╭─")
            || trimmed.starts_with("┌─")
            || trimmed.starts_with("╰─")
            || trimmed.starts_with("└─")
    });
    has_panel_border
        && recent.iter().any(|line| {
            let trimmed = line.trim();
            trimmed.contains(" cancel")
                && [" select · ", " toggle · ", " submit · ", " choose · ", " save · ", " move"]
                    .iter()
                    .any(|marker| trimmed.contains(marker))
        })
}

fn detect_omp_screen_turn(tail: &[String]) -> Option<ProgramStatus> {
    let dock = &tail[tail.len().saturating_sub(6)..];
    let has_idle_brand_status = dock.iter().any(|line| omp_status_line_is_idle_brand(line));
    let has_active_brand_timer = dock.iter().any(|line| omp_status_line_has_turn_timer(line));

    if has_active_brand_timer {
        return Some(ProgramStatus::Working);
    }

    if !has_idle_brand_status && dock.iter().any(|line| is_omp_working_loader_row(line)) {
        return Some(ProgramStatus::Working);
    }

    let has_composer_prompt = dock.iter().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("╰─")
            || trimmed.starts_with("└─")
            || trimmed.starts_with("❯")
            || trimmed.ends_with("─╯")
            || trimmed.ends_with("─┘")
    });
    if has_composer_prompt && (has_idle_brand_status || dock.iter().any(|l| omp_has_box_status(l)))
    {
        return Some(ProgramStatus::Idle);
    }

    None
}

fn strip_omp_status_prefix(line: &str) -> &str {
    let trimmed = line.trim_start();
    let inner = trimmed
        .strip_prefix("╭")
        .or_else(|| trimmed.strip_prefix("┌"))
        .map_or(trimmed, |rest| rest.trim_start_matches('─').trim_start());
    inner
}

fn has_omp_status_separator(text: &str) -> bool {
    text.contains("  ") || text.contains(" │ ") || text.contains("  ") || text.contains(" / ")
}

fn omp_status_line_is_idle_brand(line: &str) -> bool {
    if !has_omp_status_separator(line) {
        return false;
    }
    let inner = strip_omp_status_prefix(line);
    let Some(first) = inner.split_whitespace().next() else {
        return false;
    };
    let brand = first.split('-').next().unwrap_or(first);
    matches!(brand, "π" | "\u{f0d57}" | "pi")
}

fn omp_status_line_has_turn_timer(line: &str) -> bool {
    if !has_omp_status_separator(line) {
        return false;
    }
    let inner = strip_omp_status_prefix(line);
    let mut parts = inner.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(second) = parts.next() else {
        return false;
    };
    let glyph = first.split('-').next().unwrap_or(first);
    is_omp_spinner_token(glyph) && is_compact_duration(second)
}

fn omp_has_box_status(line: &str) -> bool {
    let trimmed = line.trim();
    (trimmed.starts_with("╭─") && trimmed.ends_with("─╮") && trimmed.contains("π"))
        || (trimmed.starts_with("┌─") && trimmed.ends_with("─┐") && trimmed.contains("pi"))
}

fn is_omp_working_loader_row(line: &str) -> bool {
    let Some(body) = line.strip_prefix("  ") else {
        return false;
    };
    let trimmed = body.trim_start();
    if let Some(rest) = trimmed
        .strip_prefix("⎋ ")
        .or_else(|| trimmed.strip_prefix("Esc "))
        .or_else(|| trimmed.strip_prefix("\u{f12b7} "))
    {
        return rest.starts_with("Working…") || rest.starts_with("Working...");
    }
    let mut parts = trimmed.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    if !is_omp_spinner_token(first) {
        return false;
    }
    let rest = trimmed[first.len()..].trim_start();
    rest.starts_with("Retrying (")
        || ((rest.starts_with("Auto ") || rest.starts_with("Auto-"))
            && (rest.contains("compaction")
                || rest.contains("handoff")
                || rest.contains("shake")
                || rest.contains("snapcompact")
                || rest.contains("maintenance")))
}

fn is_omp_spinner_token(token: &str) -> bool {
    matches!(
        token,
        "⠋" | "⠙"
            | "⠹"
            | "⠸"
            | "⠼"
            | "⠴"
            | "⠦"
            | "⠧"
            | "⠇"
            | "⠏"
            | "⣾"
            | "⣽"
            | "⣻"
            | "⢿"
            | "⡿"
            | "⣟"
            | "⣯"
            | "⣷"
            | "[|]"
            | "[/]"
            | "[-]"
            | "[\\]"
            | "-"
            | "\\"
            | "|"
            | "/"
    )
}

fn is_compact_duration(token: &str) -> bool {
    let Some((digits, unit)) = token.split_at_checked(token.len().saturating_sub(1)) else {
        return false;
    };
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && matches!(unit, "s" | "m" | "h")
}

fn detect_openclaw(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }

    let lines = active_screen_lines(snapshot)?;
    let viewport = &lines[lines.len().saturating_sub(24)..];
    if openclaw_overlay_is_blocked(viewport) {
        return Some(ProgramStatus::Blocked);
    }

    let dock_offset = lines.len().saturating_sub(16);
    let dock = &lines[dock_offset..];
    if let Some((top_border_idx, _bottom_border_idx)) = find_openclaw_editor_borders(dock) {
        let above_editor = &dock[..top_border_idx];
        let mut footer_end = above_editor.len();
        for idx in (0..above_editor.len()).rev() {
            let trimmed = above_editor[idx].trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with("Question pending")
                || trimmed.starts_with("Answer confirmation unavailable")
                || trimmed.ends_with("/question to open")
                || trimmed.ends_with("/question to check")
            {
                footer_end = idx;
                continue;
            }
            break;
        }

        let question_tail = join_trimmed(&above_editor[footer_end..]);
        let has_pending_question = question_tail.contains("Question pending")
            && question_tail.contains("/question to open");

        let footer_start = (0..footer_end)
            .rev()
            .find(|&idx| above_editor[idx].trim_start().starts_with("agent "))?;
        let footer_text = join_trimmed(&above_editor[footer_start..footer_end]);
        if !is_openclaw_tui_footer(&footer_text) {
            return None;
        }
        if has_pending_question {
            return Some(ProgramStatus::Blocked);
        }

        let abs_footer_idx = dock_offset + footer_start;
        return detect_openclaw_status_above_footer(&lines[..abs_footer_idx]);
    }

    if openclaw_onboarding_is_blocked(&lines[lines.len().saturating_sub(8)..]) {
        return Some(ProgramStatus::Blocked);
    }

    None
}

fn openclaw_overlay_is_blocked(viewport: &[String]) -> bool {
    let joined = join_trimmed(viewport);
    let question_overlay = joined.contains("Question ")
        && joined.contains(" · ")
        && joined.contains("Expires in ")
        && joined.contains("Esc collapse")
        && (joined.contains("Enter confirm") || joined.contains("Enter next/submit"));
    if question_overlay {
        return true;
    }

    joined.contains("plugin approval: ")
        && (joined.contains("Severity: Warning")
            || joined.contains("Severity: Critical")
            || joined.contains("Severity: Info"))
        && (joined.contains("Allow once")
            || joined.contains("Always allow")
            || joined.contains("Do not apply this change")
            || joined.contains("Press Enter again to confirm "))
}

fn openclaw_onboarding_is_blocked(tail: &[String]) -> bool {
    let Some(last) = tail.last().map(|line| line.trim()) else {
        return false;
    };
    if !last.starts_with('└') {
        return false;
    }
    let has_guide = tail.iter().any(|line| line.trim_start().starts_with('│'));
    let joined = join_trimmed(tail);
    has_guide
        && (joined.contains("↑/↓ option")
            || (joined.contains("↑/↓ to ") && joined.contains("Enter: confirm")))
}

fn find_openclaw_editor_borders(dock: &[String]) -> Option<(usize, usize)> {
    let bottom_idx = (1..dock.len()).rev().find(|&idx| is_openclaw_editor_border(&dock[idx]))?;
    let min_top = bottom_idx.saturating_sub(9);
    let top_idx = (min_top..bottom_idx).rev().find(|&idx| is_openclaw_editor_border(&dock[idx]))?;
    Some((top_idx, bottom_idx))
}

fn is_openclaw_editor_border(line: &str) -> bool {
    let trimmed = line.trim();
    let char_count = trimmed.chars().count();
    if char_count < 10 {
        return false;
    }
    if trimmed.chars().all(|ch| ch == '─') {
        return true;
    }
    trimmed.starts_with("─── ")
        && trimmed.ends_with(" ───")
        && (trimmed.contains("↑ ") || trimmed.contains("↓ "))
        && trimmed.contains(" more ")
}

fn is_openclaw_tui_footer(footer: &str) -> bool {
    footer.starts_with("agent ")
        && footer.contains("| session ")
        && (footer.contains("| deliver:off") || footer.contains("| deliver:on"))
        && footer.contains("| tokens ")
}

fn detect_openclaw_status_above_footer(above_footer: &[String]) -> Option<ProgramStatus> {
    let line1 = above_footer.last()?.trim();
    if line1.is_empty() {
        return None;
    }
    if let Some(status) = classify_openclaw_status_line(line1) {
        return Some(status);
    }
    if line1.contains(" | ") {
        return None;
    }

    let mut combined = line1.to_owned();
    for prev in above_footer[..above_footer.len() - 1].iter().rev().take(2) {
        let trimmed = prev.trim();
        if trimmed.is_empty() {
            break;
        }
        combined = format!("{trimmed} {combined}");
        if let Some(status) = classify_openclaw_status_line(&combined) {
            return Some(status);
        }
        if combined.contains(" | ") && (combined.contains(" • ") || !starts_with_braille(&combined))
        {
            break;
        }
    }
    None
}

fn classify_openclaw_status_line(line: &str) -> Option<ProgramStatus> {
    if let Some(rest) = strip_leading_braille_spinner(line) {
        let (activity, tail) = rest.split_once(" • ")?;
        let (elapsed, _connection) = tail.split_once(" | ")?;
        if !is_openclaw_elapsed(elapsed.trim()) {
            return None;
        }
        let activity = activity.trim();
        if activity == "starting up" {
            return None;
        }
        if matches!(activity, "sending" | "running" | "streaming" | "finishing context")
            || activity.ends_with('…')
        {
            return Some(ProgramStatus::Working);
        }
        return None;
    }

    let (connection, activity) = line.split_once(" | ")?;
    let connection = connection.trim();
    let activity = activity.trim();
    let ready_connection = matches!(
        connection,
        "connected" | "gateway connected" | "gateway reconnected" | "local ready"
    ) || connection.starts_with("event gap: ");
    if !ready_connection {
        return None;
    }
    matches!(
        activity,
        "idle" | "aborted" | "error" | "abort failed" | "tools expanded" | "tools collapsed"
    )
    .then_some(ProgramStatus::Idle)
}

fn starts_with_braille(text: &str) -> bool {
    strip_leading_braille_spinner(text).is_some()
}

fn strip_leading_braille_spinner(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if !matches!(first, '⠋' | '⠙' | '⠹' | '⠸' | '⠼' | '⠴' | '⠦' | '⠧' | '⠇' | '⠏') {
        return None;
    }
    chars.as_str().strip_prefix(' ')
}

fn is_openclaw_elapsed(elapsed: &str) -> bool {
    if let Some(seconds) = elapsed.strip_suffix('s') {
        if let Some((mins, secs)) = seconds.split_once("m ") {
            return !mins.is_empty()
                && mins.bytes().all(|b| b.is_ascii_digit())
                && !secs.is_empty()
                && secs.bytes().all(|b| b.is_ascii_digit());
        }
        return !seconds.is_empty() && seconds.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn join_trimmed(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out
}

fn active_screen_lines(snapshot: &Snapshot<'_>) -> Option<Vec<String>> {
    let screen = match &snapshot.screen {
        ScreenHandle::Unavailable => return None,
        ScreenHandle::Existing(screen) => *screen,
        ScreenHandle::Lazy { replay, .. } => {
            if !has_non_osc_screen_bytes(replay) {
                return None;
            }
            snapshot.screen()?
        }
    };
    let (_, cols) = screen.size();
    let mut rows: Vec<String> =
        screen.rows(0, cols).map(|line| line.trim_end_matches(' ').to_owned()).collect();
    while rows.last().is_some_and(|line| line.trim().is_empty()) {
        rows.pop();
    }
    (!rows.is_empty()).then_some(rows)
}

fn has_non_osc_screen_bytes(replay: &VecDeque<u8>) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        Text,
        Esc,
        Osc,
        OscEsc,
    }

    let mut state = State::Text;
    let (first, second) = replay.as_slices();
    for &byte in first.iter().chain(second.iter()) {
        state = match (state, byte) {
            (State::Text, 0x1b) => State::Esc,
            (State::Text, b) if b > 0x20 => return true,
            (State::Text, _) => State::Text,
            (State::Esc, b']') => State::Osc,
            (State::Esc, 0x1b) => State::Esc,
            (State::Esc, b) if b > 0x20 => return true,
            (State::Esc, _) => State::Text,
            (State::Osc, 0x07 | 0x18 | 0x1a) => State::Text,
            (State::Osc, 0x1b) => State::OscEsc,
            (State::Osc, _) => State::Osc,
            (State::OscEsc, b'\\') => State::Text,
            (State::OscEsc, b']') => State::Osc,
            (State::OscEsc, 0x1b) => State::Esc,
            (State::OscEsc, b) if b > 0x20 => return true,
            (State::OscEsc, _) => State::Text,
        };
    }
    false
}

#[cfg(test)]
#[path = "omp_openclaw_tests.rs"]
mod tests;
