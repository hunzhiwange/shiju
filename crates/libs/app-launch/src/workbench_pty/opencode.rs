use super::{ProgramStatus, activity::Snapshot};

pub(super) fn detect(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }
    let mut bottom = snapshot.bottom_text(12)?;
    bottom.make_ascii_lowercase();
    let footer = bottom.trim_end().lines().next_back()?.trim_start();
    let permission =
        bottom.lines().any(|line| line.trim_start().starts_with("△ permission required"))
            || (footer.contains("⇆ select") && footer.contains("enter confirm"));
    let question = footer.contains("esc dismiss")
        && (footer.contains("↑↓ select") || footer.contains("⇆ tab"))
        && ["enter confirm", "enter submit", "enter toggle"].iter().any(|&s| footer.contains(s));
    if permission || question {
        return Some(ProgramStatus::Blocked);
    }

    let spinner = footer.chars().take_while(|&ch| matches!(ch, '■' | '⬝')).count() >= 4;
    if spinner
        || footer.contains("esc to interrupt")
        || footer.contains("ctrl+c to interrupt")
        || ((footer.contains("opencode") || footer.starts_with("[⋯]"))
            && (footer.contains("esc interrupt") || footer.contains("esc again to interrupt")))
    {
        return Some(ProgramStatus::Working);
    }
    snapshot.alternate_screen().then_some(ProgramStatus::Idle)
}
