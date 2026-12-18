use super::{ProgramStatus, Snapshot};

pub(super) fn detect(app_id: &str, snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    let title = snapshot.title()?;
    let marker = title.split_whitespace().next()?;
    match app_id {
        "codex" if title.contains("Action Required") => Some(ProgramStatus::Blocked),
        "codex"
            if title.split_whitespace().any(|part| {
                matches!(part, "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏")
            }) =>
        {
            Some(ProgramStatus::Working)
        }
        "codex" | "claude" if marker == "✳" => Some(ProgramStatus::Idle),
        "claude"
            if marker.chars().count() == 1
                && marker.starts_with(|ch| matches!(ch, '\u{2800}'..='\u{28ff}' | '◐'..='◓')) =>
        {
            Some(ProgramStatus::Working)
        }
        _ => None,
    }
}
