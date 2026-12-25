//! Activity detection for `gemini`, `grokbuild` (Grok Build), and `hermes`.
//!
//! Verified against local installations and upstream package artifacts:
//! - `gemini` (`@google/gemini-cli` 0.73.0):
//!   - Dynamic `OSC 0` window titles (`packages/cli/src/utils/windowTitle.ts`):
//!     `✋  Action Required (...)` (`Blocked`), `✦  ...` / `⏲  Working… (...)` (`Working`),
//!     and `◇  Ready (...)` (`Idle`). Static `Gemini CLI (...)` falls through to screen chrome.
//!   - Bounded bottom screen (`LoadingIndicator`, `Composer`/`InputPrompt`, `DialogManager`,
//!     `ToolConfirmationQueue`, `AskUserDialog`, `ExitPlanModeDialog`, `FolderTrustDialog`,
//!     `ConsentPrompt`): `InputPrompt` collapses during blocking confirmations/dialogs, whereas
//!     `StatusRow` renders `<braille> ... (esc to cancel, Ns)` or `! Shell awaiting input`
//!     immediately above `InputPrompt`. Workbench launches with `--approval-mode=yolo --sandbox=false`,
//!     so routine tool approvals are auto-passed unless `ask_user`, `exit_plan_mode`, folder trust,
//!     interactive shell input, or manual mode cycling (`ctrl+y`) intervenes.
//!   - Env audit for `launch.rs` (Task 8): no non-intrusive env var enables `OSC 7501` or `OSC 9;4`
//!     (`CLI_TITLE` only overrides the folder label); no `launch.rs` change required.
//! - `grokbuild` (`grok` 1.0.24 `68e414c661e3`, native key `"grokbuild"`, distinct from ACP `"grok"`):
//!   - `OSC 9;4` progress (`[ui.notifications] progress_bar = true`) and `OSC 0` titles
//!     (`xai-grok-pager/src/notifications/title.rs`: `⚠ Action Required`, braille spinner +
//!     `Responding` / `Running tool` / `Running: ` / `Compacting`, idle `grok`). Note Grok emits
//!     `OSC 9;4;1;-1` on iTerm2/Ghostty/WezTerm and `OSC 9;4;0;0` on turn end; spoofing
//!     `TERM_PROGRAM` would alter keyboard/clipboard protocol negotiation, so `launch.rs` needs no
//!     extra env var.
//!   - Bounded bottom screen (`xai-grok-pager` `status_line`, `prompt_widget`, `permission_view`,
//!     `question_view`, `plan_approval_view`, `xai-grok-pager-minimal`). Workbench launches with
//!     `--always-approve --sandbox=off`, so tool permissions auto-pass by default while
//!     `ask_user_question`, `exit_plan_mode`, auth/folder-trust, or manual mode cycling (`Shift+Tab`)
//!     still reach `Blocked`.
//! - `hermes` (`Hermes Agent` v0.19.0 `2026.7.20`):
//!   - Ink TUI (`hermes chat --tui`, `hermes_cli/tui_dist/entry.js`): `useTerminalTitle` emits
//!     `OSC 0` with leading `⚠` (`Blocked`), `⏳` (`Working`), or `✓` (`Idle`) once model info loads;
//!     `PromptZone` renders `ApprovalPrompt`, `ClarifyPrompt`, `ConfirmPrompt`, and `MaskedPrompt`
//!     while hiding the `❯` composer row (`$isBlocked`), and `ComposerPane` renders `StatusRule`
//!     (`─ <status/FaceTicker> │ <model>...`) plus `❯  Ctrl+C to interrupt…`.
//!   - Classic `prompt_toolkit` REPL (`hermes` without `--tui` when `display.interface` is `"cli"`,
//!     `cli.py`): renders rounded blocking panels (`Dangerous Command`, `Hermes needs your input`,
//!     `🔐 Sudo Password Required`, `🔑 Skill Setup Required`), ` ⚕ ` status bar, and `───`-ruled
//!     stateful prompts (`❯`, `⚕ ❯`, `⚠ ❯`, `? ❯`, `✎ ❯`, `🔐 ❯`, `🔑 ❯`). Credential prompts only
//!     match fixed outer frame/header/hint tokens and never inspect input values.
//!   - Env audit for `launch.rs` (Task 8): no non-intrusive env var enables `OSC 7501` or `OSC 9;4`
//!     (`HERMES_TUI=1` changes the UI mode rather than enabling OSC status reporting, and both UIs
//!     are recognized here); no `launch.rs` change required.

use super::{OscProgress, ProgramStatus, Snapshot, screen::ScreenHandle};

const HERMES_VERBS: &[&str] = &[
    "pondering",
    "contemplating",
    "musing",
    "cogitating",
    "ruminating",
    "deliberating",
    "mulling",
    "reflecting",
    "processing",
    "reasoning",
    "analyzing",
    "computing",
    "synthesizing",
    "formulating",
    "brainstorming",
];

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if !matches!(app_id, "gemini" | "grokbuild" | "hermes") {
        return None;
    }

    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }

    // progress_for exposes only Grok's observed 9;4;1;-1 busy signal.
    let busy = snapshot.osc9_4() == Some(OscProgress::InProgress);
    let title_status = snapshot.title().and_then(|title| detect_title(app_id, title));
    if title_status == Some(ProgramStatus::Blocked) {
        return Some(ProgramStatus::Blocked);
    }

    if !has_screen_content(snapshot) {
        return if busy { Some(ProgramStatus::Working) } else { title_status };
    }

    let screen_status = detect_screen(app_id, snapshot);
    if screen_status == Some(ProgramStatus::Blocked) {
        return Some(ProgramStatus::Blocked);
    }
    if busy
        || title_status == Some(ProgramStatus::Working)
        || screen_status == Some(ProgramStatus::Working)
    {
        return Some(ProgramStatus::Working);
    }
    if title_status == Some(ProgramStatus::Idle) || screen_status == Some(ProgramStatus::Idle) {
        return Some(ProgramStatus::Idle);
    }
    None
}

fn has_screen_content(snapshot: &Snapshot<'_>) -> bool {
    #[derive(Clone, Copy)]
    enum Scan {
        Text,
        Esc,
        Osc,
        OscEsc,
    }

    let replay = match &snapshot.screen {
        ScreenHandle::Unavailable => return false,
        ScreenHandle::Existing(_) => return true,
        ScreenHandle::Lazy { replay, .. } => replay,
    };

    let (first, second) = replay.as_slices();
    let mut state = Scan::Text;
    for &byte in first.iter().chain(second.iter()) {
        state = match (state, byte) {
            (Scan::Text, 0x1b) => Scan::Esc,
            (Scan::Text, _) => return true,
            (Scan::Esc, b']') => Scan::Osc,
            (Scan::Esc, 0x1b) => Scan::Esc,
            (Scan::Esc, _) => return true,
            (Scan::Osc, 0x07 | 0x18 | 0x1a) => Scan::Text,
            (Scan::Osc, 0x1b) => Scan::OscEsc,
            (Scan::Osc, _) => Scan::Osc,
            (Scan::OscEsc, b'\\') => Scan::Text,
            (Scan::OscEsc, b']') => Scan::Osc,
            (Scan::OscEsc, 0x1b) => Scan::Esc,
            (Scan::OscEsc, _) => return true,
        };
    }
    false
}

fn detect_title(app_id: &str, raw_title: &str) -> Option<ProgramStatus> {
    let title = raw_title.trim();
    if title.is_empty() {
        return None;
    }
    match app_id {
        "gemini" => detect_gemini_title(title),
        "grokbuild" => detect_grokbuild_title(title),
        "hermes" => detect_hermes_title(title),
        _ => None,
    }
}

fn detect_gemini_title(title: &str) -> Option<ProgramStatus> {
    if title.starts_with("\u{270b}  Action Required") {
        Some(ProgramStatus::Blocked)
    } else if title.starts_with("\u{2726}  ") || title.starts_with("\u{23f2}  Working") {
        Some(ProgramStatus::Working)
    } else if title.starts_with("\u{25c7}  Ready") {
        Some(ProgramStatus::Idle)
    } else {
        None
    }
}

fn detect_grokbuild_title(title: &str) -> Option<ProgramStatus> {
    let has_grok_brand = contains_ascii_word_ignore_case(title, "grok");
    if title.contains("\u{26a0} Action Required")
        || (has_grok_brand && title.contains("Action Required"))
    {
        return Some(ProgramStatus::Blocked);
    }

    let has_activity = ["Responding", "Running tool", "Running: ", "Compacting"]
        .iter()
        .any(|marker| title.contains(marker));
    let has_braille = title
        .split_whitespace()
        .any(|part| part.chars().count() == 1 && part.starts_with(is_braille_spinner));
    if (has_grok_brand && (has_activity || has_braille)) || (has_braille && has_activity) {
        return Some(ProgramStatus::Working);
    }

    if title.eq_ignore_ascii_case("grok")
        || title.eq_ignore_ascii_case("grok build")
        || has_grok_tail_segment(title)
    {
        return Some(ProgramStatus::Idle);
    }
    None
}

fn detect_hermes_title(title: &str) -> Option<ProgramStatus> {
    let marker = title.split_whitespace().next()?;
    match marker {
        "\u{26a0}" | "\u{26a0}\u{fe0f}" if !title.starts_with("\u{26a0} Action Required") => {
            Some(ProgramStatus::Blocked)
        }
        "\u{23f3}" => Some(ProgramStatus::Working),
        "\u{2713}" if title == "\u{2713}" || title.contains(" \u{00b7} ") => {
            Some(ProgramStatus::Idle)
        }
        _ => None,
    }
}

fn detect_screen(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    let rows = snapshot.bottom_rows(12)?;
    let last_non_empty = rows.iter().rposition(|row| !row.trim().is_empty())?;
    let active = &rows[..=last_non_empty];
    match app_id {
        "gemini" => detect_gemini_screen(active),
        "grokbuild" => detect_grokbuild_screen(active, snapshot.alternate_screen()),
        "hermes" => detect_hermes_screen(active, snapshot.alternate_screen()),
        _ => None,
    }
}

fn detect_gemini_screen(active: &[String]) -> Option<ProgramStatus> {
    let prompt_search_start = active.len().saturating_sub(5);
    let footer_has_chrome = active[prompt_search_start..].iter().any(|row| {
        let trimmed = row.trim();
        trimmed.contains("context left)")
            || trimmed.ends_with("? for shortcuts")
            || trimmed.ends_with("press tab twice for more")
            || trimmed.contains("YOLO mode")
            || trimmed.contains("Accepting edits")
    });

    let prompt_idx = (prompt_search_start..active.len()).rev().find(|&idx| {
        let line = active[idx].trim_start();
        let has_prefix = line.starts_with("> ")
            || line.starts_with("* ")
            || line.starts_with("! ")
            || line.starts_with("(r:) ");
        if !has_prefix {
            return false;
        }
        let has_placeholder = line.contains("Type your message or ")
            || line.contains("Type your shell command")
            || line.contains("Press 'Esc' for NORMAL mode.")
            || line.contains("Press 'i' for INSERT mode.");
        let has_top_border = idx > 0 && is_horizontal_border(active[idx - 1].trim());
        has_placeholder || (footer_has_chrome && (has_top_border || idx + 1 < active.len()))
    });

    if let Some(p_idx) = prompt_idx {
        let status_band = &active[p_idx.saturating_sub(4)..p_idx];
        if status_band.iter().any(|row| is_gemini_shell_waiting_row(row.trim())) {
            return Some(ProgramStatus::Blocked);
        }
        if has_gemini_loading_indicator(status_band) {
            return Some(ProgramStatus::Working);
        }
        return Some(ProgramStatus::Idle);
    }

    let bottom_four = &active[active.len().saturating_sub(4)..];
    if has_gemini_loading_indicator(bottom_four) {
        return Some(ProgramStatus::Working);
    }

    let tail = &active[active.len().saturating_sub(8)..];
    if tail.iter().any(|row| is_gemini_shell_waiting_row(row.trim()))
        || is_gemini_confirmation_tail(tail)
    {
        return Some(ProgramStatus::Blocked);
    }
    None
}

fn is_gemini_shell_waiting_row(trimmed: &str) -> bool {
    trimmed.starts_with("! Shell awaiting input")
        || (trimmed.starts_with('\u{280f}') && trimmed.contains("Shell awaiting input"))
}

fn has_gemini_loading_indicator(band: &[String]) -> bool {
    for (idx, row) in band.iter().enumerate() {
        let trimmed = row.trim();
        if starts_with_braille_label(trimmed) && has_gemini_cancel_timer(trimmed) {
            return true;
        }
        if is_standalone_gemini_cancel_timer(trimmed)
            && idx > 0
            && starts_with_braille_label(band[idx - 1].trim())
        {
            return true;
        }
    }
    false
}

fn has_gemini_cancel_timer(text: &str) -> bool {
    let Some((_, rest)) = text.split_once("(esc to cancel, ") else {
        return false;
    };
    rest.starts_with(|ch: char| ch.is_ascii_digit()) && rest.contains(')')
}

fn is_standalone_gemini_cancel_timer(trimmed: &str) -> bool {
    trimmed.starts_with("(esc to cancel, ")
        && trimmed.ends_with(')')
        && has_gemini_cancel_timer(trimmed)
}

fn is_gemini_confirmation_tail(tail: &[String]) -> bool {
    let last_two = &tail[tail.len().saturating_sub(2)..];
    let change_panel = tail.iter().any(|row| {
        let t = row.trim_start();
        t.starts_with("│ Apply this change") || t.starts_with("│ Allow execution")
    });
    if change_panel
        && tail.iter().any(|row| is_option_item_row(row, "Yes") || is_option_item_row(row, "Allow"))
    {
        return true;
    }
    let has_dialog_footer = last_two.iter().any(|row| {
        let t = row.trim();
        (t.contains("Enter to submit") || t.contains("Enter to select"))
            && (t.contains("to edit answers")
                || t.contains("to edit plan")
                || t.contains("Esc to cancel"))
    });
    if has_dialog_footer {
        return true;
    }

    let has_editor_hold = tail.iter().any(|r| r.contains("Modify in progress:"))
        && tail.iter().any(|r| r.contains("Save and close external editor to continue"));
    if has_editor_hold {
        return true;
    }

    let has_suggest_cancel =
        tail.iter().any(|r| is_option_item_row(r, "No, suggest changes (esc)"));
    let has_allow_option = tail.iter().any(|r| {
        is_option_item_row(r, "Allow once")
            || is_option_item_row(r, "Allow for this session")
            || is_option_item_row(r, "Allow tool for this session")
            || is_option_item_row(r, "Modify with external editor")
    });
    if has_suggest_cancel && has_allow_option {
        return true;
    }

    let has_folder_trust = tail.iter().any(|r| is_option_item_row(r, "Trust folder ("))
        && tail.iter().any(|r| is_option_item_row(r, "Don't trust"));
    if has_folder_trust {
        return true;
    }

    let has_consent = tail.iter().any(|r| r.contains("Do you want to allow"))
        && tail.iter().any(|r| is_option_item_row(r, "Yes"))
        && tail.iter().any(|r| is_option_item_row(r, "No"));
    has_consent
}

fn detect_grokbuild_screen(active: &[String], alt_screen: bool) -> Option<ProgramStatus> {
    let bottom_four = &active[active.len().saturating_sub(4)..];
    let prompt_idx = (active.len().saturating_sub(4)..active.len())
        .rev()
        .find(|&idx| is_grok_prompt_row(active[idx].trim()));
    let idle_strip_idx = (active.len().saturating_sub(4)..active.len())
        .rev()
        .find(|&idx| is_grok_idle_strip(active[idx].trim()));
    let composer_floor = match (prompt_idx, idle_strip_idx) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    // A current shortcuts footer supersedes dialog rows left above the prompt.
    let footer = active.last()?.trim();
    if footer.ends_with("Ctrl+.:shortcuts")
        && footer.split_whitespace().next().is_some_and(|key| key.contains(':'))
    {
        let cancelling =
            footer.split_whitespace().any(|key| matches!(key, "Esc:cancel" | "Ctrl+c:cancel"));
        if cancelling || bottom_four.iter().any(|row| is_grok_working_row(row.trim())) {
            return Some(ProgramStatus::Working);
        }
        return Some(ProgramStatus::Idle);
    }
    if footer.starts_with("Ctrl+c:cancel")
        && footer.contains("Ctrl+Enter:interject")
        && bottom_four.iter().any(|row| row.trim_start().starts_with("Waiting"))
    {
        return Some(ProgramStatus::Working);
    }
    if bottom_four.iter().any(|row| row.trim().starts_with("Waiting on answers for")) {
        return Some(ProgramStatus::Blocked);
    }

    if composer_floor.is_none() {
        let modal_tail = &active[active.len().saturating_sub(7)..];
        if is_grok_blocked_modal(modal_tail) {
            return Some(ProgramStatus::Blocked);
        }
    }

    let working_band = match prompt_idx {
        Some(p_idx) => &active[p_idx.saturating_sub(3)..=p_idx],
        None => bottom_four,
    };
    if working_band.iter().any(|row| is_grok_working_row(row.trim())) {
        return Some(ProgramStatus::Working);
    }

    if composer_floor.is_some()
        || is_grok_minimal_idle_band(bottom_four)
        || (alt_screen && prompt_idx.is_some())
    {
        return Some(ProgramStatus::Idle);
    }
    None
}

fn is_grok_prompt_row(trimmed: &str) -> bool {
    let inner = trimmed.trim_start_matches('\u{2502}').trim_end_matches('\u{2502}').trim();
    inner == "Type a message..."
        || ((inner.starts_with("> ") || inner.starts_with("\u{276f} "))
            && inner.contains("Type a message..."))
}

fn is_grok_idle_strip(trimmed: &str) -> bool {
    trimmed.contains("agent idle")
        && (trimmed.contains('\u{2502}') || trimmed.starts_with("agent idle"))
}

fn is_grok_minimal_idle_band(band: &[String]) -> bool {
    band.iter().any(|row| row.contains("Grok Build"))
        && band.iter().any(|row| row.contains("/help for commands"))
}

fn is_grok_working_row(trimmed: &str) -> bool {
    if trimmed.is_empty() || trimmed.contains('"') || trimmed.starts_with("- ") {
        return false;
    }
    if trimmed.starts_with('\u{25ce}') && trimmed.contains("\u{00b7} send a message to interrupt") {
        return true;
    }
    if trimmed == "Press Ctrl+c to cancel the turn" || trimmed == "Press Ctrl+C to cancel the turn"
    {
        return true;
    }
    if starts_with_braille_label(trimmed) && trimmed.ends_with("[stop]") {
        return true;
    }
    let has_phase = [
        "Responding\u{2026}",
        "Running\u{2026}",
        "Waiting\u{2026}",
        "Compacting\u{2026}",
        "Verifying\u{2026}",
        "Cancelling\u{2026}",
    ]
    .iter()
    .any(|phase| trimmed.contains(phase));
    if !has_phase {
        return false;
    }
    let has_chrome = trimmed.contains('\u{2502}')
        || trimmed.contains("% ctx")
        || trimmed.contains("[stop]")
        || trimmed.contains("[send to bg]")
        || starts_with_braille_label(trimmed);
    has_chrome
}

fn is_grok_blocked_modal(tail: &[String]) -> bool {
    let last_three = &tail[tail.len().saturating_sub(3)..];
    let footer = tail.last().map_or("", |row| row.trim());
    if (footer.split_whitespace().next().is_some_and(|key| {
        key.strip_suffix(":select").is_some_and(|range| {
            !range.is_empty() && range.bytes().all(|b| b.is_ascii_digit() || b == b'/')
        })
    }) && footer.contains("Ctrl+o:yolo")
        && footer.ends_with("Ctrl+c:cancel"))
        || ((footer.starts_with("Esc:unselect") || footer.starts_with("Tab:scrollback"))
            && footer.contains("Tab:scrollback")
            && footer.ends_with("Shift+x:dismiss"))
    {
        return true;
    }
    if (footer.starts_with("←/→:scope")
        || footer.starts_with("Use ← → to choose permission whitelist scope"))
        && tail.iter().any(|r| r.contains("Yes, proceed"))
        && tail.iter().any(|r| r.contains("No, reject"))
    {
        return true;
    }
    let has_nav_bar = last_three.iter().any(|row| {
        let t = row.trim();
        t.contains("\u{2191}/\u{2193} navigate")
            && (t.contains("enter confirm")
                || t.contains("esc cancel")
                || t.contains("\u{2190}/\u{2192} question")
                || t.contains("accept"))
    });
    let has_question_bar = last_three.iter().any(|row| {
        let t = row.trim();
        t.contains("\u{2190}/\u{2192} question")
            && (t.contains("enter confirm")
                || t.contains("next choice")
                || t.contains("esc cancel"))
    });
    if has_question_bar {
        return true;
    }

    let has_allow_once = tail.iter().any(|r| is_option_item_row(r, "Allow once"));
    let has_perm_peer = tail.iter().any(|r| {
        is_option_item_row(r, "Always allow")
            || is_option_item_row(r, "Reject")
            || is_option_item_row(r, "Yes, and don't ask again")
    });
    if has_allow_once && (has_perm_peer || has_nav_bar) {
        return true;
    }
    if has_nav_bar
        && tail.iter().any(|r| {
            r.contains("Other (type your own answer)")
                || r.contains("Always allow on all sessions")
                || r.contains("Always allow this command")
        })
    {
        return true;
    }
    if tail.iter().any(|r| is_option_item_row(r, "Other (type your own answer)")) {
        return true;
    }

    let has_plan_bar =
        last_three.iter().any(|row| {
            let t = row.trim();
            t.contains("request changes")
                && (t.contains("approve")
                    || t.contains("copy plan")
                    || t.contains("No plan written yet"))
        }) || last_three.iter().any(|row| row.trim().contains("Type revision notes..."));
    if has_plan_bar {
        return true;
    }

    last_three.iter().any(|row| {
        let t = row.trim();
        t == "Approve in your browser to finish signing in."
            || t == "Paste your token here..."
            || t.starts_with("Answer the folder-trust question")
    })
}

fn detect_hermes_screen(active: &[String], alt_screen: bool) -> Option<ProgramStatus> {
    let bottom_five_start = active.len().saturating_sub(5);
    let status_rule = (bottom_five_start..active.len())
        .rev()
        .find_map(|idx| parse_hermes_status_rule(&active[idx]).map(|slot| (idx, slot)));
    let tui_composer_idx = (active.len().saturating_sub(4)..active.len())
        .rev()
        .find(|&idx| is_hermes_tui_composer_row(&active[idx]));

    // Classic prompt_toolkit REPL (`hermes` without `--tui`): check bottom ruled prompt & modals.
    if status_rule.is_none() {
        if let Some(classic) = detect_hermes_classic_repl(active) {
            return Some(classic);
        }
    }

    // Ink TUI (`hermes chat --tui`): when `$isBlocked` is active, the `❯` composer row is hidden
    // and `PromptZone` sits at the bottom (or immediately above `StatusRule` when `statusBar="bottom"`).
    let has_unblocked_composer_below = tui_composer_idx
        .is_some_and(|c_idx| status_rule.is_none_or(|(s_idx, _)| c_idx + 1 >= s_idx));
    if !has_unblocked_composer_below {
        let modal_end = match status_rule {
            Some((s_idx, _)) if s_idx + 1 == active.len() => s_idx,
            _ => active.len(),
        };
        let modal_band = &active[modal_end.saturating_sub(8)..modal_end];
        if is_hermes_tui_blocked_modal(modal_band) {
            return Some(ProgramStatus::Blocked);
        }
    }

    if let Some(c_idx) = tui_composer_idx {
        if matches!(
            active[c_idx].trim().strip_prefix('❯').map(str::trim),
            Some("Ctrl+C to interrupt…" | "Ctrl+C to interrupt")
        ) {
            return Some(ProgramStatus::Working);
        }
    }

    if let Some((_, slot)) = status_rule {
        if slot == "setup required" {
            return None;
        }
        if matches!(slot, "ready" | "interrupted") {
            return Some(ProgramStatus::Idle);
        }
        if is_hermes_working_status_slot(slot) {
            return Some(ProgramStatus::Working);
        }
    }

    if alt_screen && tui_composer_idx.is_some() {
        return Some(ProgramStatus::Idle);
    }
    None
}

fn parse_hermes_status_rule(row: &str) -> Option<&str> {
    let trimmed = row.trim_start();
    let after_dash = trimmed.strip_prefix("\u{2500} ")?;
    let (slot, _) = after_dash.split_once(" \u{2502} ")?;
    Some(slot.trim())
}

fn is_hermes_working_status_slot(slot: &str) -> bool {
    if slot.is_empty() {
        return false;
    }
    if slot.ends_with('\u{2026}')
        || slot == "queued for next turn"
        || slot.contains(" \u{00b7} ")
        || HERMES_VERBS.iter().any(|verb| slot.contains(verb))
    {
        return true;
    }
    false
}

fn is_hermes_tui_composer_row(row: &str) -> bool {
    let trimmed = row.trim_start();
    trimmed == "\u{276f}"
        || trimmed.starts_with("\u{276f} ")
        || (trimmed.contains(" \u{276f} ")
            && !trimmed.starts_with([
                '\u{26a0}',
                '?',
                '\u{270e}',
                '\u{1f510}',
                '\u{1f511}',
                '\u{2695}',
            ])
            && !starts_with_braille_label(trimmed))
}

fn is_hermes_tui_blocked_modal(band: &[String]) -> bool {
    let has_approval = band.iter().any(|r| r.contains("approval required \u{00b7}"))
        && band.iter().any(|r| {
            r.contains("\u{2191}/\u{2193} select \u{00b7} Enter confirm")
                || r.contains("Esc/Ctrl+C deny")
        });
    if has_approval {
        return true;
    }

    let has_clarify_choices = band.iter().any(|r| r.contains("Other (type your answer)"))
        && band.iter().any(|r| {
            r.contains("\u{2191}/\u{2193} select \u{00b7} Enter confirm")
                && r.contains("Esc/Ctrl+C cancel")
        });
    let has_clarify_typing = band.iter().any(|r| {
        let t = r.trim();
        (t.starts_with("Enter send \u{00b7} Esc back")
            || t.starts_with("Enter send \u{00b7} Esc cancel"))
            && t.contains("Ctrl+C cancel")
    });
    if has_clarify_choices || has_clarify_typing {
        return true;
    }

    if band.iter().any(|r| {
        r.trim() == "\u{2191}/\u{2193} select \u{00b7} Enter confirm \u{00b7} Y/N quick \u{00b7} Esc cancel"
            || r.contains("Enter confirm \u{00b7} Y/N quick \u{00b7} Esc cancel")
    }) {
        return true;
    }

    // Outer frame keywords ONLY for MaskedPrompt (sudo / skill secret); never read input lines.
    for (idx, row) in band.iter().enumerate() {
        let t = row.trim();
        if t == "\u{1f510} sudo password required" {
            return true;
        }
        if t.starts_with("\u{1f511} ")
            && idx + 1 < band.len()
            && band[idx + 1].trim().starts_with("for ")
        {
            return true;
        }
    }
    false
}

fn detect_hermes_classic_repl(active: &[String]) -> Option<ProgramStatus> {
    let tail = &active[active.len().saturating_sub(9)..];
    let rule_idx = (0..tail.len())
        .rev()
        .find(|&idx| is_full_rule_line(tail[idx].trim()) && idx + 1 < tail.len());

    let has_hermes_bar = tail.iter().any(|row| {
        let t = row.trim_start();
        t.starts_with("\u{2695} ") && t.contains(" \u{00b7} ")
    });

    if let Some(r_idx) = rule_idx {
        // Check prompt row immediately below the top input rule (ignore trailing bottom rule).
        let prompt_row = tail[r_idx + 1..]
            .iter()
            .map(|r| r.trim_start())
            .find(|t| !t.is_empty() && !is_full_rule_line(t));

        if let Some(prompt) = prompt_row {
            if is_hermes_classic_blocked_prompt(prompt) {
                return Some(ProgramStatus::Blocked);
            }
            if is_hermes_classic_working_prompt(prompt) {
                return Some(ProgramStatus::Working);
            }
        }
    }

    // Classic REPL modal panels / hints right above status bar & ruled input (outer structure only).
    let above_rule = match rule_idx {
        Some(r_idx) => &tail[..r_idx],
        None => tail,
    };
    if above_rule.iter().any(|row| is_hermes_classic_blocked_chrome(row.trim())) {
        return Some(ProgramStatus::Blocked);
    }
    if above_rule
        .iter()
        .any(|row| row.trim().ends_with("command in progress \u{00b7} input temporarily disabled"))
    {
        return Some(ProgramStatus::Working);
    }

    if has_hermes_bar
        && let Some(r_idx) = rule_idx
        && tail[r_idx + 1..]
            .iter()
            .map(|r| r.trim_start())
            .any(|t| t == "\u{276f}" || t.starts_with("\u{276f} ") || t.ends_with(" \u{276f}"))
    {
        return Some(ProgramStatus::Idle);
    }
    None
}

fn is_hermes_classic_blocked_prompt(prompt: &str) -> bool {
    [
        "\u{26a0} \u{276f}",
        "? \u{276f}",
        "\u{270e} \u{276f}",
        "\u{1f510} \u{276f}",
        "\u{1f511} \u{276f}",
    ]
    .iter()
    .any(|prefix| prompt.starts_with(prefix))
}

fn is_hermes_classic_working_prompt(prompt: &str) -> bool {
    prompt.starts_with("\u{2695} \u{276f}")
        || (starts_with_braille_label(prompt)
            && prompt.chars().skip(2).collect::<String>().starts_with('\u{276f}'))
}

fn is_hermes_classic_blocked_chrome(trimmed: &str) -> bool {
    if trimmed.starts_with("\u{256d}\u{2500} ")
        && (trimmed.contains("Dangerous Command")
            || trimmed.contains("Hermes needs your input")
            || trimmed.contains("\u{1f510} Sudo Password Required")
            || trimmed.contains("\u{1f511} Skill Setup Required"))
    {
        return true;
    }
    [
        "password hidden \u{00b7} Enter to skip",
        "secret hidden \u{00b7} Enter to skip",
        "\u{2191}/\u{2193} to select, Enter to confirm",
        "type 1/2/3, or \u{2191}/\u{2193} to select, Enter to confirm",
        "type your answer and press Enter",
    ]
    .iter()
    .any(|hint| trimmed.starts_with(hint))
}

fn is_option_item_row(row: &str, label: &str) -> bool {
    let inner = row
        .trim()
        .trim_start_matches(['\u{2502}', '\u{2551}'])
        .trim_end_matches(['\u{2502}', '\u{2551}'])
        .trim_start();
    let Some(pos) = inner.find(label) else {
        return false;
    };
    let prefix = inner[..pos].trim();
    if prefix.is_empty() {
        return false;
    }
    prefix.starts_with(['\u{25cf}', '\u{25cb}', '\u{276f}', '\u{25b8}', '>', '[', '('])
        || prefix.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b')' | b' '))
}

fn is_horizontal_border(trimmed: &str) -> bool {
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if matches!(ch, '\u{2500}' | '\u{2550}' | '\u{256d}' | '\u{256e}' | '\u{2570}' | '\u{256f}')
        {
            count += 1;
        } else {
            return false;
        }
    }
    count >= 8
}

fn is_full_rule_line(trimmed: &str) -> bool {
    trimmed.chars().count() >= 8 && trimmed.chars().all(|ch| ch == '\u{2500}')
}

fn is_braille_spinner(ch: char) -> bool {
    matches!(ch, '\u{2800}'..='\u{28ff}')
}

fn starts_with_braille_label(trimmed: &str) -> bool {
    let mut chars = trimmed.chars();
    matches!(chars.next(), Some(ch) if is_braille_spinner(ch)) && chars.next() == Some(' ')
}

fn contains_ascii_word_ignore_case(haystack: &str, word: &str) -> bool {
    haystack
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|token| token.eq_ignore_ascii_case(word))
}

fn has_grok_tail_segment(title: &str) -> bool {
    for sep in [" \u{00b7} ", " - ", " | ", " \u{2014} "] {
        if let Some((_, right)) = title.rsplit_once(sep)
            && right.trim().eq_ignore_ascii_case("grok")
        {
            return true;
        }
        if let Some((left, _)) = title.split_once(sep)
            && left.trim().eq_ignore_ascii_case("grok")
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "gemini_grok_hermes_tests.rs"]
mod tests;
