// Auggie 0.37.1 augment.mjs: OSC 0 names the conversation, dots3 carries elapsed time.
// Autohand 0.9.11 dist/chunk-42SH3HHZ.js and chunk-R73FESUM.js: interactive
// OSC 7501 has a per-instance id (ignored by the shared parser). OSC 0 also
// reports state via formatTerminalTitle. The plain restore title has no state.
// MiMo 0.1.17 vendor/mimo: plane spinner, tui.prompt.hint.*, permission dialog.
// No verified OSC 9;4 state or environment opt-in for task 9 in these builds.
use super::{ProgramStatus, Snapshot, screen::ScreenHandle};
use ProgramStatus::{Blocked, Idle, Working};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(report) = snapshot.osc7501() {
        return report.status();
    }
    if app_id == "autohand" {
        if let Some(status) = snapshot.title().and_then(autohand_title) {
            return Some(status);
        }
    }
    if osc_only(&snapshot.screen) {
        return None;
    }
    match app_id {
        "auggie" => auggie(&snapshot.bottom_text(8)?),
        "autohand" => autohand(&snapshot.bottom_text(10)?),
        "mimo-code" if snapshot.alternate_screen() => mimo(&snapshot.bottom_text(12)?),
        _ => None,
    }
}

// A lazy screen allocates a parser even for foreign or unfinished OSCs.
// Skip whole strings without interpreting payloads or consuming replay.
fn osc_only(screen: &ScreenHandle<'_>) -> bool {
    let ScreenHandle::Lazy { replay, next, .. } = screen else { return false };
    if *next > replay.len() as u64 {
        return false;
    }
    let mut bytes = replay.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte != 0x1b {
            return false;
        }
        match bytes.next() {
            None => return true,
            Some(b']') => (),
            _ => return false,
        }
        let mut escape = false;
        for b in bytes.by_ref() {
            if b == 7 || (escape && b == b'\\') {
                break;
            }
            escape = b == 0x1b;
        }
    }
    true
}

fn autohand_title(title: &str) -> Option<ProgramStatus> {
    let (marker, label) = title.split_once(' ')?;
    if label != "Autohand Code"
        && !label.strip_suffix(" · Autohand").is_some_and(|s| !s.trim().is_empty())
    {
        return None;
    }
    match marker {
        "✓" | "✗" => Some(Idle),
        "◐" => Some(Blocked),
        "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏" => {
            Some(Working)
        }
        _ => None,
    }
}

fn auggie(text: &str) -> Option<ProgramStatus> {
    let rows: Vec<_> = text.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
    if text.contains("Plan Complete")
        && text.contains("Yes, implement the plan")
        && text.contains("Iterate on plan")
    {
        return Some(Blocked);
    }
    if rows.windows(2).any(|pair| {
        matches!(
            pair,
            ["● Yes, submit answers", "No, edit answers"]
                | ["Yes, submit answers", "● No, edit answers"]
        )
    }) {
        return Some(Blocked);
    }
    for row in rows.iter().rev() {
        let Some((spinner, rest)) = row.split_once(' ') else { continue };
        if spinner.chars().count() != 1 || !"⠋⠙⠚⠞⠖⠦⠴⠲⠳⠓".contains(spinner) {
            continue;
        }
        let Some((_, elapsed)) = rest.rsplit_once(" (") else { continue };
        let Some((time, suffix)) = elapsed.split_once(" • esc to interrupt") else { continue };
        if matches!(suffix, ")" | " • /queue to manage)")
            && !time.is_empty()
            && time.split(' ').all(|part| {
                part.strip_suffix(['h', 'm', 's']).is_some_and(|n| n.parse::<u64>().is_ok())
            })
        {
            return Some(Working);
        }
    }
    (rows.iter().any(|line| line.contains("› Try 'how do I log an error?' or type / for commands"))
        && rows.iter().any(|line| line.contains("? to show shortcuts")))
    .then_some(Idle)
}

fn autohand(text: &str) -> Option<ProgramStatus> {
    if ["Allow Once", "Deny Once", "Allow Always", "Deny Always"]
        .iter()
        .all(|choice| text.lines().any(|line| line.trim_end().ends_with(choice)))
    {
        return Some(Blocked);
    }
    if text.lines().any(|line| {
        line.split_once("... (esc to interrupt · ")
            .is_some_and(|(_, stats)| stats.contains(" · ") && stats.ends_with(')'))
    }) {
        return Some(Working);
    }
    text.contains(
        "? shortcuts · / commands · @ mention files · $ skills · : message agents · ! terminal",
    )
    .then_some(Idle)
}

fn mimo(text: &str) -> Option<ProgramStatus> {
    if text.lines().any(|line| line.trim() == "△ Permission required")
        && text.lines().any(|line| line.contains("Allow once") && line.contains("Reject"))
    {
        return Some(Blocked);
    }
    for line in text.lines().rev().filter(|s| !s.trim().is_empty()).take(3) {
        let line = line.trim();
        if (line.starts_with('⋯') || line.trim_start_matches(['·', '∙', '˙']).starts_with('🛸'))
            && (line.contains("esc interrupt") || line.contains("esc again to interrupt"))
        {
            return Some(Working);
        }
        let hints = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if hints.ends_with("@ attach file $ subagent / commands")
            || hints.ends_with("@ 添加文件 $ 子智能体 / 唤起命令")
            || (hints.contains("switch mode")
                && hints.ends_with(" settings")
                && text.contains("Type your message... (type / for commands)"))
            || (hints.contains("切换模式")
                && hints.ends_with(" 设置")
                && text.contains("输入消息...(输入/唤起命令)"))
        {
            return Some(Idle);
        }
    }
    None
}

#[cfg(test)]
#[path = "auggie_autohand_mimo_tests.rs"]
mod tests;
