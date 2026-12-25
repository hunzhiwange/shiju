//! Terminal status detection for `pi` (`@earendil-works/pi-coding-agent`) and
//! `kimi` (`@moonshot-ai/kimi-code`).
//!
//! Task 8 environment hand-off:
//! - Both `pi` (verified v1.5.2 / v1.7.0, `@earendil-works/pi-tui`) and `kimi`
//!   (verified v2.7.3, `@moonshot-ai/pi-tui`) implement native OSC 7501 Program
//!   Status reporting and enable it unconditionally without a DA1 query round-trip
//!   when `PI_PROGRAM_STATUS=1` is set in their launch environment.
//! - `pi` reports root state under `app=pi`; `kimi` reports root state under
//!   `app=kimi-code` (subagent child records carry `id=agent-...` and are already
//!   filtered out by `osc.rs`).

use super::{OscProgress, ProgramStatus, Snapshot, indicators};

const MAX_ACTIVE_DOCK_ROWS: usize = 28;

pub(super) fn detect_pi(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }

    let Some(rows) = active_bottom_rows(snapshot, MAX_ACTIVE_DOCK_ROWS) else {
        return osc_in_progress(snapshot);
    };

    let has_pi_footer =
        rows[rows.len().saturating_sub(3)..].iter().any(|line| is_pi_footer_stats_line(line));
    let has_pi_title = snapshot.title().is_some_and(is_pi_title);

    let tail_allowance = if has_pi_footer { 9 } else { 4 };
    let search_floor = rows.len().saturating_sub(tail_allowance);
    let mut bottom_border_idx = None;
    for idx in (search_floor..rows.len()).rev() {
        let trimmed = rows[idx].trim();
        if is_rounded_border_or_side(trimmed) {
            break;
        }
        if is_pi_plain_or_scroll_border(trimmed) {
            bottom_border_idx = Some(idx);
            break;
        }
    }

    let Some(bottom_idx) = bottom_border_idx else {
        return osc_in_progress(snapshot);
    };

    let mut top_border_idx = None;
    for idx in (0..bottom_idx).rev() {
        let trimmed = rows[idx].trim();
        if is_rounded_border_or_side(trimmed) {
            break;
        }
        if is_pi_plain_or_scroll_border(trimmed) || is_pi_embedded_working_border(trimmed) {
            top_border_idx = Some(idx);
            break;
        }
    }

    let box_start = top_border_idx.map_or(0, |top| top + 1);
    let unboxed_slot =
        !rows[box_start..bottom_idx].iter().any(|line| is_rounded_border_or_side(line.trim()));

    if unboxed_slot
        && (top_border_idx.is_some() || rows.len() < 24)
        && is_pi_blocking_dialog(&rows[box_start..bottom_idx])
    {
        return Some(ProgramStatus::Blocked);
    }

    if let Some(top) = top_border_idx {
        let top_trimmed = rows[top].trim();
        if is_pi_embedded_working_border(top_trimmed) {
            return Some(ProgramStatus::Working);
        }

        for idx in (top.saturating_sub(3)..top).rev() {
            let trimmed = rows[idx].trim();
            if trimmed.is_empty() {
                continue;
            }
            if is_any_border(trimmed) {
                break;
            }
            if trimmed == "Working..." && idx + 1 == top && has_pi_footer {
                return Some(ProgramStatus::Working);
            }
            if is_pi_standalone_working_line(trimmed)
                && (has_pi_footer
                    || has_pi_title
                    || trimmed.contains("escape to ")
                    || trimmed.contains("esc to "))
            {
                return Some(ProgramStatus::Working);
            }
        }
    }

    if let Some(working) = osc_in_progress(snapshot) {
        return Some(working);
    }

    if let Some(top) = top_border_idx
        && unboxed_slot
        && is_pi_plain_or_scroll_border(rows[top].trim())
        && (has_pi_footer || has_pi_title)
    {
        return Some(ProgramStatus::Idle);
    }

    None
}

pub(super) fn detect_kimi(
    snapshot: &Snapshot<'_>,
    moon: &mut Option<char>,
) -> Option<ProgramStatus> {
    let previous_moon = moon.take();
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }

    let Some(rows) = active_bottom_rows(snapshot, MAX_ACTIVE_DOCK_ROWS) else {
        return osc_in_progress(snapshot);
    };

    let bottom_tail = &rows[rows.len().saturating_sub(3)..];
    if bottom_tail.iter().any(|line| line.contains("Trust this folder?"))
        && bottom_tail.iter().any(|line| line.contains("Enlarge terminal"))
    {
        return Some(ProgramStatus::Blocked);
    }

    let has_kimi_footer = bottom_tail.iter().any(|line| is_kimi_footer_line(line));
    let has_kimi_title = snapshot.title().is_some_and(|title| {
        title.eq_ignore_ascii_case("kimi code") || title.starts_with("Kimi Code")
    });
    let has_kimi_chrome = has_kimi_footer
        || has_kimi_title
        || rows.iter().any(|line| {
            line.contains("Welcome to Kimi Code") || line.trim_start().starts_with("Worked for ")
        });

    match find_kimi_bottom_slot(&rows) {
        Some(KimiBottomSlot::Rule(panel_bottom)) => {
            let mut panel_top = None;
            let mut boundary_after_box = 0usize;
            for idx in (0..panel_bottom).rev() {
                let trimmed = rows[idx].trim();
                if is_rounded_border_or_side(trimmed) {
                    boundary_after_box = idx + 1;
                    break;
                }
                if is_plain_rule(trimmed) {
                    panel_top = Some(idx);
                    break;
                }
            }
            let panel_start = panel_top.map_or(boundary_after_box, |top| top + 1);
            if (panel_top.is_some() || rows.len() < 24)
                && is_kimi_rule_blocking_panel(&rows[panel_start..panel_bottom])
            {
                return Some(ProgramStatus::Blocked);
            }
            osc_in_progress(snapshot)
        }
        Some(KimiBottomSlot::Rounded(box_bottom)) => {
            let Some(box_top) = find_matching_rounded_top(&rows, box_bottom) else {
                return osc_in_progress(snapshot);
            };
            let inner = &rows[box_top + 1..box_bottom];
            if is_kimi_rounded_blocking_dialog(inner) {
                return Some(ProgramStatus::Blocked);
            }
            if inner.first().is_some_and(|line| is_kimi_editor_prompt_row(line.trim())) {
                if has_active_kimi_oauth_wait(&rows[..box_top]) {
                    return Some(ProgramStatus::Blocked);
                }
                if rows[box_bottom + 1..]
                    .iter()
                    .rev()
                    .take(3)
                    .any(|line| indicators::kimi_agents(line))
                {
                    return Some(ProgramStatus::Working);
                }
                for idx in (box_top.saturating_sub(6)..box_top).rev() {
                    let trimmed = rows[idx].trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if is_any_border(trimmed) {
                        break;
                    }
                    // A lone moon needs a phase change or the compact turn layout.
                    if idx + 1 == box_top
                        && has_kimi_footer
                        && let Some(phase) =
                            trimmed.chars().next().filter(|ch| is_kimi_moon_frame(*ch))
                        && trimmed.len() == phase.len_utf8()
                    {
                        *moon = Some(phase);
                        let compact_turn =
                            snapshot.screen().is_some_and(|screen| screen.size().1 <= 30)
                                && rows[..idx]
                                    .iter()
                                    .rev()
                                    .find(|line| !line.trim().is_empty())
                                    .is_some_and(|line| line.trim_start().starts_with("❯ "));
                        if compact_turn || previous_moon.is_some_and(|old| old != phase) {
                            return Some(ProgramStatus::Working);
                        }
                        return osc_in_progress(snapshot);
                    }
                    if is_kimi_working_activity_line(trimmed) {
                        return Some(ProgramStatus::Working);
                    }
                }
                if let Some(working) = osc_in_progress(snapshot) {
                    return Some(working);
                }
                if has_kimi_chrome {
                    return Some(ProgramStatus::Idle);
                }
            }
            None
        }
        None => osc_in_progress(snapshot),
    }
}

fn osc_in_progress(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    matches!(snapshot.osc9_4(), Some(OscProgress::InProgress)).then_some(ProgramStatus::Working)
}

fn active_bottom_rows(snapshot: &Snapshot<'_>, max_rows: usize) -> Option<Vec<String>> {
    if lazy_replay_lacks_dock_markers(snapshot) {
        return None;
    }
    let screen = snapshot.screen()?;
    let (_, cols) = screen.size();
    let mut rows: Vec<String> =
        screen.rows(0, cols).map(|line| line.trim_end_matches(' ').to_owned()).collect();
    while rows.last().is_some_and(|line| line.trim().is_empty()) {
        rows.pop();
    }
    if rows.is_empty() {
        return None;
    }
    let start = rows.len().saturating_sub(max_rows);
    Some(rows.split_off(start))
}

fn lazy_replay_lacks_dock_markers(snapshot: &Snapshot<'_>) -> bool {
    let super::screen::ScreenHandle::Lazy { replay, .. } = &snapshot.screen else {
        return false;
    };
    const DASH: &[u8] = "─".as_bytes();
    const TRUST: &[u8] = b"Trust this folder?";
    let (first, second) = replay.as_slices();
    if contains_subslice(first, DASH)
        || contains_subslice(second, DASH)
        || contains_subslice(first, TRUST)
        || contains_subslice(second, TRUST)
    {
        return false;
    }
    if first.is_empty() || second.is_empty() {
        return true;
    }
    let tail = &first[first.len().saturating_sub(TRUST.len())..];
    let head = &second[..second.len().min(TRUST.len())];
    let mut seam = Vec::with_capacity(tail.len() + head.len());
    seam.extend_from_slice(tail);
    seam.extend_from_slice(head);
    !(contains_subslice(&seam, DASH) || contains_subslice(&seam, TRUST))
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack.windows(needle.len()).any(|window| window == needle)
}

fn is_pi_title(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed == "π" || trimmed.starts_with("π - ") || trimmed.starts_with("pi - ")
}

fn is_pi_footer_stats_line(line: &str) -> bool {
    line.split_whitespace().any(|token| {
        let Some((pct, window)) = token.split_once('/') else {
            return false;
        };
        if !window.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return false;
        }
        if pct == "?" {
            return true;
        }
        let Some(number) = pct.strip_suffix('%') else {
            return false;
        };
        number.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    })
}

fn is_plain_rule(trimmed: &str) -> bool {
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch != '─' {
            return false;
        }
        count += 1;
    }
    count >= 6
}

fn is_scroll_border_body(inner: &str) -> bool {
    (inner.contains(" ↑ ") || inner.contains(" ↓ "))
        && inner.contains(" more")
        && inner.contains("──")
}

fn is_pi_plain_or_scroll_border(trimmed: &str) -> bool {
    is_plain_rule(trimmed)
        || (trimmed.starts_with("──")
            && (trimmed.ends_with("──") || trimmed.ends_with("..."))
            && is_scroll_border_body(trimmed))
}

fn is_braille_spinner(ch: char) -> bool {
    ('\u{2801}'..='\u{28ff}').contains(&ch)
}

fn is_pi_working_phrase(text: &str) -> bool {
    text.starts_with("Working")
        || text.starts_with("Compacting ")
        || text.starts_with("Auto-compacting")
        || text.starts_with("Context overflow ")
        || text.starts_with("Summarizing branch")
        || text.starts_with("Retrying (")
        || text.contains("to interrupt)")
        || text.contains("to cancel)")
}

fn is_pi_embedded_working_border(trimmed: &str) -> bool {
    if !trimmed.starts_with('─')
        || !(trimmed.ends_with('─') || trimmed.ends_with("..."))
        || trimmed.chars().filter(|&ch| ch == '─').count() < 4
    {
        return false;
    }
    let without_lead = trimmed.trim_start_matches('─');
    let leading_dashes = trimmed.len() - without_lead.len();
    if leading_dashes > 4 * '─'.len_utf8() {
        return false;
    }
    let after_space = without_lead.strip_prefix(' ').unwrap_or(without_lead);
    let Some(spinner) = after_space.chars().next() else {
        return false;
    };
    if !is_braille_spinner(spinner) {
        return false;
    }
    let rest = &after_space[spinner.len_utf8()..];
    if !rest.is_empty() && rest.chars().all(|ch| ch == '─') {
        return true;
    }
    let Some(label_and_tail) = rest.strip_prefix(' ') else {
        return false;
    };
    is_pi_working_phrase(label_and_tail)
}

fn is_pi_standalone_working_line(trimmed: &str) -> bool {
    let Some(spinner) = trimmed.chars().next() else {
        return false;
    };
    if !is_braille_spinner(spinner) {
        return false;
    }
    let Some(rest) = trimmed[spinner.len_utf8()..].strip_prefix(' ') else {
        return false;
    };
    is_pi_working_phrase(rest)
}

fn is_pi_blocking_dialog(inner: &[String]) -> bool {
    if inner.is_empty() {
        return false;
    }
    let hint_tail: String = inner
        .iter()
        .rev()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();

    if !hint_tail.contains(" · ") {
        if hint_tail.contains("↑↓ navigate")
            && [
                "enter select",
                "enter save",
                "enter finish",
                "skip setup",
                "escape/ctrl+c cancel",
                "esc cancel",
            ]
            .iter()
            .any(|pat| hint_tail.contains(pat))
        {
            return true;
        }
        if hint_tail.contains("submit")
            && hint_tail.contains("cancel")
            && ["enter submit", "escape/ctrl+c", "newline", "external editor"]
                .iter()
                .any(|pat| hint_tail.contains(pat))
        {
            return true;
        }
    }

    let body = inner.join("\n").to_ascii_lowercase();
    (body.contains("login to ") || body.contains(" setup"))
        && ["waiting for authentication", "enter code:", "to cancel)", "to close)", "to submit)"]
            .iter()
            .any(|pat| body.contains(pat))
}

enum KimiBottomSlot {
    Rule(usize),
    Rounded(usize),
}

fn find_kimi_bottom_slot(rows: &[String]) -> Option<KimiBottomSlot> {
    let floor = rows.len().saturating_sub(9);
    let rule_floor = rows.len().saturating_sub(4);
    for idx in (floor..rows.len()).rev() {
        let trimmed = rows[idx].trim();
        if is_rounded_bottom(trimmed) {
            return Some(KimiBottomSlot::Rounded(idx));
        }
        if idx >= rule_floor && is_plain_rule(trimmed) {
            return Some(KimiBottomSlot::Rule(idx));
        }
    }
    None
}

fn find_matching_rounded_top(rows: &[String], box_bottom: usize) -> Option<usize> {
    for idx in (0..box_bottom).rev() {
        let trimmed = rows[idx].trim();
        if is_rounded_top(trimmed) {
            return (idx + 1 < box_bottom).then_some(idx);
        }
        if !is_rounded_side(trimmed) {
            return None;
        }
    }
    None
}

fn is_rounded_top(trimmed: &str) -> bool {
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    let Some(last) = trimmed.chars().next_back() else {
        return false;
    };
    matches!((first, last), ('╭', '╮') | ('├', '┤'))
        && trimmed.chars().filter(|&ch| ch == '─').count() >= 4
}

fn is_rounded_bottom(trimmed: &str) -> bool {
    let Some(inner) = trimmed.strip_prefix('╰').and_then(|s| s.strip_suffix('╯')) else {
        return false;
    };
    let dash_count = inner.chars().filter(|&ch| ch == '─').count();
    dash_count >= 4 && (inner.chars().all(|ch| ch == '─') || is_scroll_border_body(inner))
}

fn is_rounded_side(trimmed: &str) -> bool {
    trimmed.starts_with('│') && trimmed.ends_with('│') && trimmed.len() >= 2 * '│'.len_utf8()
}

fn is_rounded_border_or_side(trimmed: &str) -> bool {
    is_rounded_top(trimmed) || is_rounded_bottom(trimmed) || is_rounded_side(trimmed)
}

fn is_any_border(trimmed: &str) -> bool {
    is_rounded_border_or_side(trimmed)
        || is_pi_plain_or_scroll_border(trimmed)
        || is_pi_embedded_working_border(trimmed)
}

fn is_kimi_footer_line(line: &str) -> bool {
    line.contains("context:") && (line.contains('%') || line.ends_with('…'))
}

fn is_kimi_editor_prompt_row(trimmed: &str) -> bool {
    let Some(inner) = trimmed.strip_prefix('│').and_then(|s| s.strip_suffix('│')) else {
        return false;
    };
    let Some(after_pad) = inner.strip_prefix(' ') else {
        return false;
    };
    let rest = after_pad.trim_start();
    rest.starts_with('>') || rest.starts_with('!')
}

fn is_kimi_rounded_blocking_dialog(inner: &[String]) -> bool {
    let joined = inner.join("\n");
    (joined.contains("Enter to submit") && joined.contains("Esc to cancel"))
        || joined.contains("Sign in to Kimi Code")
        || (joined.contains("Verification code:") && joined.contains("Visit the URL below"))
}

fn has_active_kimi_oauth_wait(above_editor: &[String]) -> bool {
    let recent = &above_editor[above_editor.len().saturating_sub(14)..];
    let has_wait_spinner = recent[recent.len().saturating_sub(4)..].iter().any(|line| {
        let trimmed = line.trim();
        trimmed.chars().next().is_some_and(is_braille_spinner)
            && trimmed.contains("Waiting for authorization")
    });
    has_wait_spinner
        && recent.iter().any(|line| {
            line.contains("Sign in to Kimi Code") || line.contains("Verification code:")
        })
}

fn is_kimi_moon_frame(ch: char) -> bool {
    matches!(ch, '🌑' | '🌒' | '🌓' | '🌔' | '🌕' | '🌖' | '🌗' | '🌘')
}

fn is_kimi_working_activity_line(trimmed: &str) -> bool {
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    let rest = trimmed[first.len_utf8()..].trim_start();
    if is_kimi_moon_frame(first) {
        if rest.starts_with("· Tip:")
            || rest.starts_with("· Press Ctrl+B")
            || rest.starts_with("Working")
            || rest.starts_with("Thinking")
            || rest.starts_with("Compacting")
            || rest.starts_with("Retrying (")
        {
            return true;
        }
        let lower = rest.to_ascii_lowercase();
        return lower.contains("to interrupt")
            || lower.contains("ctrl+c")
            || lower.contains("press ctrl+b");
    }

    if is_braille_spinner(first) {
        let rest = trimmed.trim_start_matches(is_braille_spinner).trim_start();
        if rest.starts_with("Using ")
            || rest.starts_with("using ")
            || rest == "Working"
            || rest.starts_with("Working…")
            || rest.starts_with("Working...")
            || rest.starts_with("Working for ")
            || rest.starts_with("Compacting")
            || rest.starts_with("Retrying (")
            || rest.starts_with("Thinking")
        {
            return true;
        }
        let lower = rest.to_ascii_lowercase();
        return lower.contains("to interrupt") || lower.contains("press ctrl+b");
    }

    false
}

fn is_kimi_rule_blocking_panel(inner: &[String]) -> bool {
    if inner.is_empty() {
        return false;
    }
    let body = inner.join("\n");
    let lower = body.to_ascii_lowercase();

    if indicators::kimi_panel(inner) {
        return true;
    }
    let is_approval = (lower.contains("↑/↓ select")
        || lower.contains("type feedback ·")
        || lower.contains("esc back to approval"))
        && (body.contains("▶ ") || body.contains('?'));
    if is_approval {
        return true;
    }

    let has_question_header =
        inner.iter().take(3).any(|line| line.trim().eq_ignore_ascii_case("question"))
            || body.contains("Ready to submit your answers?")
            || body.contains("Review your answer before submit");
    let is_question = has_question_header
        && (lower.contains("↑↓ select")
            || lower.contains("type answer")
            || lower.contains("esc back to question")
            || body.contains("→ [")
            || body.contains("[✓]")
            || body.contains("[ ]"));
    if is_question {
        return true;
    }

    let is_trust = body.contains("Trust this folder?")
        && (body.contains("Trust and continue")
            || lower.contains("↑↓ navigate · enter select")
            || body.contains("Enlarge terminal"));
    if is_trust {
        return true;
    }

    lower.contains("↑↓ navigate · enter select · esc cancel") && body.contains("❯ ")
}

#[cfg(test)]
#[path = "pi_kimi_tests.rs"]
mod tests;
