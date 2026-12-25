use super::ProgramStatus;

pub(super) fn claude_title_status(title: &str) -> Option<ProgramStatus> {
    let marker = title.split_whitespace().next()?;
    if marker == "✳" {
        return Some(ProgramStatus::Idle);
    }
    if marker.chars().count() == 1
        && marker.starts_with(|ch| matches!(ch, '\u{2800}'..='\u{28ff}' | '◐'..='◓'))
    {
        return Some(ProgramStatus::Working);
    }
    None
}

pub(super) fn codex_title_status(title: &str) -> Option<ProgramStatus> {
    if title.contains("Action Required") {
        return Some(ProgramStatus::Blocked);
    }
    if title
        .split_whitespace()
        .any(|part| matches!(part, "⠋" | "⠙" | "⠹" | "⠸" | "⠼" | "⠴" | "⠦" | "⠧" | "⠇" | "⠏"))
    {
        return Some(ProgramStatus::Working);
    }
    if title.split_whitespace().next() == Some("✳") {
        return Some(ProgramStatus::Idle);
    }
    None
}

#[cfg(test)]
#[path = "titles_tests.rs"]
mod tests;
