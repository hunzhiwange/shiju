use super::{ProgramStatus, activity::Snapshot};

#[cfg(test)]
#[path = "opencode_tests.rs"]
mod tests;

pub(super) fn detect(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    // OpenCode aggregates pending sessions itself. Clear also retires the old frame.
    if let Some(reported) = snapshot.osc7501() {
        return reported.status();
    }
    let mut bottom = snapshot.bottom_text(12)?;
    bottom.make_ascii_lowercase();
    let mut lines = bottom.lines().rev().map(str::trim);
    let footer = lines.find(|line| !line.is_empty() && *line != "┃")?;
    let action = footer.trim_start_matches('┃').trim_start();
    let permission = action == "△ permission required"
        || (action.ends_with("enter confirm")
            && (action.starts_with("⇆ select")
                || (footer.starts_with('┃') && action.contains("⇆ select"))));
    let question = action.ends_with("esc dismiss")
        && (action.starts_with("↑↓ select") || action.starts_with("⇆ tab"))
        && ["enter confirm", "enter submit", "enter toggle"].iter().any(|&s| action.contains(s));
    if permission || question {
        return Some(ProgramStatus::Blocked);
    }

    let spinner = footer.chars().take_while(|&ch| matches!(ch, '■' | '⬝')).count() >= 4;
    let interrupt =
        matches!(footer, "esc to interrupt" | "press esc to interrupt" | "ctrl+c to interrupt")
            || ["[⋯]", "opencode"].iter().any(|prefix| {
                footer.strip_prefix(*prefix).is_some_and(|rest| {
                    let hint = rest.trim_start();
                    hint.starts_with("esc interrupt") || hint.starts_with("esc again to interrupt")
                })
            });
    if spinner || interrupt {
        return Some(ProgramStatus::Working);
    }

    // The prompt and its shortcuts share the same layout while running and ready.
    // Only use them after ruling out the live interrupt control.
    let ready = footer.ends_with("ctrl+p commands")
        && lines.next().is_some_and(|line| line.starts_with("╹▀▀"))
        && lines.next().is_some_and(|line| line.starts_with('┃'))
        && lines.next().is_some_and(|line| line.starts_with('┃'));
    ready.then_some(ProgramStatus::Idle)
}
