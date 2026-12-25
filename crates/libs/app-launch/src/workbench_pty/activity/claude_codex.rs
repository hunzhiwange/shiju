//! Layered terminal status detection for Claude Code (`claude`) and OpenAI Codex (`codex`).
//!
//! Verified sources:
//! - Claude Code v2.1.332 (`@anthropic-ai/claude-code`): OSC 0/2 title markers (`✳` idle,
//!   single-char Braille/half-circle working spinners), Ink inline composer (`───` + `❯` +
//!   `? for shortcuts` / `bypass permissions on`), active spinner/footer `esc to interrupt`,
//!   blocking dialogs (`Yes, I trust this folder`, `Bypass Permissions mode`,
//!   `Do you want to proceed?`, `AskUserQuestion` with `Enter to select` / `Chat about this` /
//!   `Submit answers`), and non-blocking overlays (`Showing detailed transcript`, `Select model`).
//!   OSC 7501 requires terminal query reply (`OSC 7501 ; ?`), so no extra `workbench_native_env`
//!   switch is required in `launch.rs`.
//! - Codex CLI v0.171.0 / v0.179.0-alpha.5.1 & `crates/vw-tui` snapshots (`--no-alt-screen`):
//!   OSC 0/2 title markers (`Action Required`, Braille spinners `⠋..⠏`, `✳`), inline `bottom_pane`
//!   composer (`› ...` + `? for shortcuts` / `% context left`), `StatusIndicatorWidget`
//!   (`• Working (Ns • esc to interrupt)`), blocking overlays (`Do you trust the contents of this
//!   directory?`, `Press enter to confirm or esc to cancel`, `request_user_input` `to submit
//!   answer`, `mcp_server_elicitation` `enter to submit | esc to cancel`, `Action required` link
//!   view), and non-blocking overlays (`T R A N S C R I P T`, `reverse-i-search:`,
//!   `Select Model and Effort` / `esc to go back`). No extra `workbench_native_env` switch needed.

use std::collections::VecDeque;

use super::titles::{claude_title_status, codex_title_status};
use super::{ProgramStatus, Snapshot, screen::ScreenHandle};

const MAX_TAIL_LINES: usize = 16;

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    match app_id {
        "claude" => detect_claude(snapshot),
        "codex" => detect_codex(snapshot),
        _ => None,
    }
}

fn detect_claude(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    let osc_status = snapshot.osc7501().and_then(|state| state.status());
    if osc_status == Some(ProgramStatus::Blocked) {
        return Some(ProgramStatus::Blocked);
    }

    let lines = rendered_tail_lines(snapshot);
    let history_or_menu = lines
        .as_deref()
        .is_some_and(|rows| claude_is_history_browse(rows) || claude_is_ordinary_menu(rows));
    let composer =
        if history_or_menu { None } else { lines.as_deref().and_then(claude_find_composer) };

    if !history_or_menu && composer.is_none() && lines.as_deref().is_some_and(claude_screen_blocked)
    {
        return Some(ProgramStatus::Blocked);
    }

    if let Some(status) = osc_status {
        return Some(status);
    }
    let title = snapshot.title().and_then(claude_title_status);
    // A live turn may begin before the previous idle title is replaced.
    if history_or_menu || title == Some(ProgramStatus::Working) {
        return title;
    }
    if lines.as_deref().is_some_and(|rows| claude_screen_working(rows, composer.as_ref())) {
        return Some(ProgramStatus::Working);
    }
    title.or_else(|| composer.map(|_| ProgramStatus::Idle))
}

fn detect_codex(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    let osc_status = snapshot.osc7501().and_then(|state| state.status());
    if osc_status == Some(ProgramStatus::Blocked) {
        return Some(ProgramStatus::Blocked);
    }

    let lines = rendered_tail_lines(snapshot);
    let history_or_menu = lines.as_deref().is_some_and(codex_is_history_or_ordinary_menu);
    let composer =
        if history_or_menu { None } else { lines.as_deref().and_then(codex_find_composer) };

    if (!history_or_menu
        && composer.is_none()
        && lines.as_deref().is_some_and(codex_screen_blocked))
        || snapshot.title().and_then(codex_title_status) == Some(ProgramStatus::Blocked)
    {
        return Some(ProgramStatus::Blocked);
    }

    if let Some(status) = osc_status {
        return Some(status);
    }
    let title = snapshot.title().and_then(codex_title_status);
    // A live turn may begin before the previous idle title is replaced.
    if history_or_menu || title == Some(ProgramStatus::Working) {
        return title;
    }
    if lines.as_deref().is_some_and(|rows| codex_screen_working(rows, composer.as_ref())) {
        return Some(ProgramStatus::Working);
    }
    title.or_else(|| composer.map(|_| ProgramStatus::Idle))
}

fn rendered_tail_lines(snapshot: &Snapshot<'_>) -> Option<Vec<String>> {
    let screen = match &snapshot.screen {
        ScreenHandle::Unavailable => return None,
        ScreenHandle::Existing(screen) => *screen,
        ScreenHandle::Lazy { replay, .. } => {
            if !replay_has_visible_bytes(replay) {
                return None;
            }
            snapshot.screen()?
        }
    };
    let (_, cols) = screen.size();
    let mut lines: Vec<String> =
        screen.rows(0, cols).map(|line| line.trim_end_matches(' ').to_owned()).collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    if lines.len() > MAX_TAIL_LINES {
        lines.drain(..lines.len() - MAX_TAIL_LINES);
    }
    Some(lines)
}

fn replay_has_visible_bytes(replay: &VecDeque<u8>) -> bool {
    #[derive(Clone, Copy)]
    enum State {
        Text,
        Esc,
        Csi,
        Osc,
        OscEsc,
    }

    let mut state = State::Text;
    for &byte in replay {
        state = match (state, byte) {
            (State::Osc, 0x07 | 0x18 | 0x1a) | (State::OscEsc, b'\\') => State::Text,
            (State::Osc, 0x1b) | (State::OscEsc, 0x1b) => State::OscEsc,
            (State::Osc, _) => State::Osc,
            (State::OscEsc, b']') => State::Osc,
            (State::OscEsc, _) => State::Text,
            (_, 0x1b) => State::Esc,
            (State::Esc, b']') => State::Osc,
            (State::Esc, b'[') => State::Csi,
            (State::Esc, _) => State::Text,
            (State::Csi, 0x20..=0x3f) => State::Csi,
            (State::Csi, _) => State::Text,
            (State::Text, 0x00..=0x20) => State::Text,
            (State::Text, _) => return true,
        };
    }
    false
}

struct ClaudeComposer {
    top_idx: usize,
    prompt_idx: usize,
}

fn claude_find_composer(lines: &[String]) -> Option<ClaudeComposer> {
    let start = lines.len().saturating_sub(6);
    for idx in (start..lines.len()).rev() {
        let trimmed = lines[idx].trim();
        let Some(rest) = strip_pointer_prefix(trimmed, '❯') else {
            continue;
        };
        if is_menu_choice_label(rest) {
            continue;
        }
        let below = &lines[idx + 1..];
        let has_bottom_rule = below.iter().any(|line| is_horizontal_rule(line));
        let below_joined = join_non_empty_lower(below, 4);
        let has_composer_footer = [
            "? for shortcuts",
            "bypass permissions",
            "accept edits on",
            "plan mode on",
            "auto mode on",
            "shift+tab to cycle",
            "! for shell mode",
            "esc×2 to clear",
            "esc to clear",
            "esc to interrupt",
            "ctrl+c to interrupt",
        ]
        .iter()
        .any(|needle| below_joined.contains(needle));

        let top_rule = idx > 0 && is_horizontal_rule(&lines[idx - 1]);
        if has_bottom_rule || has_composer_footer || top_rule && below.is_empty() {
            let mut top_idx = idx;
            for prev in (idx.saturating_sub(2)..idx).rev() {
                if is_horizontal_rule(&lines[prev]) {
                    top_idx = prev;
                    break;
                }
            }
            return Some(ClaudeComposer { top_idx, prompt_idx: idx });
        }
    }
    None
}

fn claude_is_history_browse(lines: &[String]) -> bool {
    let footer = join_non_empty_lower(lines, 4);
    footer.contains("showing detailed transcript")
        || (footer.contains("to scroll")
            && ["to toggle", "open in", "n/n to navigate"].iter().any(|hint| footer.contains(hint)))
}

fn claude_is_ordinary_menu(lines: &[String]) -> bool {
    let panel = dialog_slice_lower(lines);
    let footer = join_non_empty_lower(lines, 3);
    panel.contains("select model")
        || panel.contains("your pick is the default for new sessions")
        || (footer.contains("type to search") && footer.contains("to list"))
        || (footer.contains("type to filter") && footer.contains("to clear"))
}

fn claude_screen_blocked(lines: &[String]) -> bool {
    let panel = dialog_slice_lower(lines);
    let footer = join_non_empty_lower(lines, 5);

    let trust_folder = lines.iter().any(|line| {
        line.trim().trim_start_matches('❯').trim().eq_ignore_ascii_case("yes, i trust this folder")
    }) || ((panel.contains("quick safety check")
        || panel.contains("trust this folder")
        || panel.contains("do you trust the files in this folder"))
        && ["no, exit", "no, continue", "enter to confirm"]
            .iter()
            .any(|hint| footer.contains(hint)));

    let bypass_confirm = panel.contains("running in bypass permissions mode")
        && (footer.contains("yes, i accept") || footer.contains("no, exit"));

    let permission_confirm = [
        "do you want to proceed?",
        "do you want to make this edit",
        "do you want to create",
        "do you want to run",
    ]
    .iter()
    .any(|prompt| panel.contains(prompt))
        && [
            "1. yes",
            "yes, ",
            "allow once",
            "esc to cancel",
            "tab to amend",
            "tell claude what to do",
        ]
        .iter()
        .any(|choice| footer.contains(choice));

    let ask_question = (footer.contains("enter to select")
        && (footer.contains("to navigate") || footer.contains("esc to cancel")))
        || (panel.contains("chat about this")
            && (footer.contains("esc to cancel")
                || footer.contains("to navigate")
                || panel.contains("type something")))
        || (panel.contains("review your answers") && footer.contains("submit answers"));

    let mcp = lines.iter().any(|line| {
        let line = line.trim();
        (line.starts_with("MCP server \"") || line.starts_with("MCP server “"))
            && (line.ends_with("\" requests your input") || line.ends_with("” requests your input"))
    }) && lines
        .iter()
        .any(|line| matches!(line.trim().trim_start_matches('❯').trim(), "Accept" | "Decline"))
        && footer.contains("esc to cancel");
    let form = lines.iter().any(|line| is_horizontal_rule(line))
        && footer.contains("enter to confirm")
        && footer.contains("esc to cancel");

    trust_folder || bypass_confirm || permission_confirm || ask_question || mcp || form
}

fn claude_screen_working(lines: &[String], composer: Option<&ClaudeComposer>) -> bool {
    if let Some(comp) = composer {
        let footer = join_non_empty_lower(&lines[comp.prompt_idx + 1..], 4);
        if contains_unquoted_interrupt(&footer) {
            return true;
        }
        let above = recent_non_empty(&lines[..comp.top_idx], 4);
        if claude_live_spinner(&above) {
            return true;
        }
        return above.iter().enumerate().any(|(i, line)| {
            if !is_claude_spinner_line(line) {
                return false;
            }
            let mut combined = (*line).to_ascii_lowercase();
            if let Some(next) = above.get(i + 1)
                && !is_claude_spinner_line(next)
            {
                combined.push(' ');
                combined.push_str(&next.trim().to_ascii_lowercase());
            }
            contains_unquoted_interrupt(&combined)
        });
    }

    if codex_find_composer(lines).is_some() {
        return false;
    }

    let bottom = recent_non_empty(lines, 3);
    if let Some(last) = bottom.last()
        && last.trim_start().starts_with(['⏸', '⏵'])
        && contains_unquoted_interrupt(&last.to_ascii_lowercase())
    {
        return true;
    }
    bottom.iter().enumerate().any(|(i, line)| {
        let trimmed = line.trim_start();
        if trimmed.starts_with(['⏺', '●', '•', '>']) {
            return false;
        }
        let mut combined = trimmed.to_ascii_lowercase();
        if let Some(next) = bottom.get(i + 1) {
            combined.push(' ');
            combined.push_str(&next.trim().to_ascii_lowercase());
        }
        is_claude_spinner_line(trimmed) && contains_unquoted_interrupt(&combined)
            || (i + 1 == bottom.len()
                && !trimmed.contains('"')
                && !trimmed.contains('`')
                && (trimmed.eq_ignore_ascii_case("esc to interrupt")
                    || (combined.contains("esc to interrupt")
                        && (combined.contains('·') || combined.contains('(')))))
    })
}

// Background summaries are evidence only immediately above the live input box.
fn claude_live_spinner(above: &[&str]) -> bool {
    let Some(start) = above.iter().rposition(|line| is_claude_spinner_line(line)) else {
        return false;
    };
    let summary = above[start..].iter().map(|line| line.trim()).collect::<Vec<_>>().join(" ");
    let Some((marker, text)) = summary.split_once(' ') else {
        return false;
    };
    if marker.chars().count() != 1 || text.contains(['"', '`']) {
        return false;
    }
    let positive_count = |s: &str| s.parse::<usize>().is_ok_and(|n| n > 0);
    let words: Vec<_> = text.split_whitespace().collect();
    if let ["Waiting", "for", count, "background", "agent" | "agents", "to", "finish"] =
        words.as_slice()
    {
        return positive_count(count);
    }
    if let [.., "·", count, "MCP", "task" | "tasks", "still", "running"] = words.as_slice() {
        return positive_count(count);
    }
    text.ends_with('…')
        || text.split_once("… (").is_some_and(|(_, rest)| {
            rest.split([' ', '·', ')']).next().is_some_and(|time| {
                time.strip_suffix(['s', 'm', 'h']).is_some_and(|n| n.parse::<u64>().is_ok())
            })
        })
}

fn is_claude_spinner_line(line: &str) -> bool {
    line.trim_start().chars().next().is_some_and(|ch| {
        matches!(
            ch,
            '·' | '✢' | '✳' | '✶' | '✻' | '✽' | '*' | '◐'..='◓' | '\u{2800}'..='\u{28ff}'
        )
    })
}

struct CodexComposer {
    prompt_idx: usize,
}

fn codex_find_composer(lines: &[String]) -> Option<CodexComposer> {
    let start = lines.len().saturating_sub(6);
    for idx in (start..lines.len()).rev() {
        let trimmed = lines[idx].trim();
        let Some(rest) = strip_pointer_prefix(trimmed, '›') else {
            continue;
        };
        if is_menu_choice_label(rest) {
            continue;
        }
        if has_adjacent_menu_choices(&lines[idx..]) {
            continue;
        }
        let footer = join_non_empty_lower(&lines[idx + 1..], 4);
        if [
            "? for shortcuts",
            "% context left",
            "tab to queue message",
            "to interrupt",
            "esc interrupt",
        ]
        .iter()
        .any(|hint| footer.contains(hint))
            || rest == "Ask Codex to do anything"
        {
            return Some(CodexComposer { prompt_idx: idx });
        }
    }
    None
}

fn codex_is_history_or_ordinary_menu(lines: &[String]) -> bool {
    if lines.iter().any(|line| line.to_ascii_lowercase().contains("t r a n s c r i p t")) {
        return true;
    }
    let footer = join_non_empty_lower(lines, 3);
    if footer.contains("reverse-i-search:")
        || footer.contains("esc to go back")
        || (footer.contains("enter resume") && footer.contains("esc start new"))
        || (footer.contains("q to quit")
            && (footer.contains("to scroll") || footer.contains("pgup/pgdn")))
    {
        return true;
    }
    let panel = join_non_empty_lower(lines, 10);
    ["select model and effort", "select approval mode", "select reasoning effort"]
        .iter()
        .any(|menu| panel.contains(menu))
}

fn codex_screen_blocked(lines: &[String]) -> bool {
    let panel = join_non_empty_lower(lines, 12);
    let footer = join_non_empty_lower(lines, 4);

    let trust_dir = (panel.contains("> you are in ")
        && panel.contains("do you trust the contents of this directory?"))
        || (panel.contains("folder access")
            && panel.contains("trust this folder?")
            && panel.contains("codex can read, edit, and run files here")
            && (footer.contains("trust and continue") || footer.contains("enter continue")))
        || (panel.contains("yes, continue")
            && panel.contains("no, quit")
            && footer.contains("press enter to continue"));

    let choices = has_adjacent_menu_choices(lines)
        && lines.iter().any(|line| line.trim_start().starts_with('›'));
    let approval = (choices
        && (panel.contains("allow command?")
            || footer.contains("yes (y)")
            || footer.contains("[y/n]")))
        || footer.ends_with("press enter to confirm or esc to cancel")
        || ((panel.contains("would you like to ") || panel.contains("do you want to approve"))
            && footer.contains("esc to cancel"));

    let user_input = footer.contains("to submit answer")
        || footer.contains("enter to submit all")
        || (footer.contains("navigate questions") && footer.contains("esc to interrupt"))
        || (panel.contains("unanswered)") && panel.contains("question ") && panel.contains("1. "));

    let mcp_elicitation = footer.contains("enter to submit | esc to cancel")
        || (panel.contains("field 1/") && footer.contains("esc to cancel"));

    let app_link = panel.contains("action required")
        && (panel.contains("1. open link") || footer.contains("enter to select, esc to close"));

    trust_dir || approval || user_input || mcp_elicitation || app_link
}

fn codex_screen_working(lines: &[String], composer: Option<&CodexComposer>) -> bool {
    if let Some(comp) = composer {
        let footer = join_non_empty_lower(&lines[comp.prompt_idx + 1..], 4);
        if [
            "esc interrupt",
            "esc to interrupt",
            "ctrl + c to interrupt",
            "ctrl+c to interrupt",
            "tab to queue message",
        ]
        .iter()
        .any(|hint| footer.contains(hint))
        {
            return true;
        }

        let mut candidates: Vec<&str> = Vec::new();
        for line in lines[..comp.prompt_idx].iter().rev() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("press esc to interrupt and send immediately") {
                return true;
            }
            if trimmed.starts_with('↳') || lower.starts_with("• queued follow-up") {
                continue;
            }
            candidates.push(line.as_str());
            if candidates.len() >= 3 {
                break;
            }
        }
        // Compact status indicators omit the interrupt hint on narrow terminals.
        if let Some(line) = candidates.first() {
            let label = line.trim().trim_start_matches(['•', '◦']).trim_start();
            if let Some((verb, elapsed)) = label.split_once(" (")
                && matches!(verb, "Working" | "Analyzing" | "Thinking")
                && elapsed.strip_suffix("s)").is_some_and(|s| s.parse::<u64>().is_ok())
            {
                return true;
            }
        }
        candidates.reverse();
        return has_codex_status_indicator(&candidates);
    }

    let bottom = recent_non_empty(lines, 3);
    has_codex_status_indicator(&bottom)
}

fn has_codex_status_indicator(lines: &[&str]) -> bool {
    lines.iter().enumerate().any(|(i, line)| {
        let trimmed = line.trim_start();
        if trimmed.contains('"') || trimmed.contains('`') {
            return false;
        }
        let starts_like_status = trimmed.starts_with("• ")
            || trimmed.starts_with("◦ ")
            || trimmed.starts_with(|ch| matches!(ch, '⠋'..='⠏'))
            || trimmed.starts_with("Working (")
            || trimmed.starts_with("Analyzing (")
            || trimmed.starts_with("Thinking (");
        if !starts_like_status {
            return false;
        }
        let mut combined = trimmed.to_ascii_lowercase();
        if let Some(next) = lines.get(i + 1) {
            let next_trimmed = next.trim();
            if !next_trimmed.starts_with(['•', '›', '❯', '>'])
                && !next_trimmed.contains('"')
                && !next_trimmed.contains('`')
            {
                combined.push(' ');
                combined.push_str(&next_trimmed.to_ascii_lowercase());
            }
        }
        (combined.contains('(')
            && (combined.contains("esc to interrupt)")
                || combined.contains("• esc to interrupt")
                || combined.contains("· esc to interrupt")
                || combined.contains("s • esc…")
                || combined.contains("m • esc…")))
            || (trimmed
                .trim_start_matches('•')
                .trim_start()
                .starts_with(|ch| matches!(ch, '⠋'..='⠏'))
                && contains_unquoted_interrupt(&combined))
    })
}

fn strip_pointer_prefix(trimmed: &str, pointer: char) -> Option<&str> {
    let rest = trimmed.strip_prefix(pointer)?;
    if rest.is_empty() {
        return Some("");
    }
    (rest.starts_with(' ') || rest.starts_with('\u{a0}')).then(|| rest.trim_start())
}

fn is_menu_choice_label(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && bytes.get(digits) == Some(&b'.') {
        return true;
    }
    let lower = rest.to_ascii_lowercase();
    lower.starts_with("yes,") || lower.starts_with("no,")
}

fn has_adjacent_menu_choices(lines: &[String]) -> bool {
    let numbered = lines
        .iter()
        .filter(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed
                .strip_prefix('❯')
                .or_else(|| trimmed.strip_prefix('›'))
                .map_or(trimmed, str::trim_start);
            let bytes = rest.as_bytes();
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            digits > 0 && bytes.get(digits) == Some(&b'.')
        })
        .count();
    numbered >= 2
}

fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = line.trim();
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch != '─' {
            return false;
        }
        count += 1;
    }
    count >= 6
}

fn dialog_slice_lower(lines: &[String]) -> String {
    let rule_start = lines
        .iter()
        .enumerate()
        .rev()
        .skip(1)
        .find(|(_, line)| is_horizontal_rule(line))
        .map(|(idx, _)| idx + 1);
    let slice = match rule_start {
        Some(idx) if idx < lines.len() => &lines[idx..],
        _ => &lines[lines.len().saturating_sub(12)..],
    };
    join_non_empty_lower(slice, 12)
}

fn recent_non_empty(lines: &[String], max_count: usize) -> Vec<&str> {
    let mut out: Vec<&str> = lines
        .iter()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(max_count)
        .map(String::as_str)
        .collect();
    out.reverse();
    out
}

fn join_non_empty_lower(lines: &[String], max_count: usize) -> String {
    let recent = recent_non_empty(lines, max_count);
    let mut out = String::new();
    for line in recent {
        let trimmed = line.trim();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&trimmed.to_ascii_lowercase());
    }
    out
}

fn contains_unquoted_interrupt(lower: &str) -> bool {
    if lower.contains("\"esc to interrupt\"")
        || lower.contains("`esc to interrupt`")
        || lower.contains("'esc to interrupt'")
    {
        return false;
    }
    lower.contains("esc to interrupt")
        || lower.contains("ctrl+c to interrupt")
        || lower.contains("ctrl + c to interrupt")
        || lower.contains("enter to interrupt and send")
}

#[cfg(test)]
#[path = "claude_codex_tests.rs"]
mod tests;
