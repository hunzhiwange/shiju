use super::{ProgramStatus, Snapshot, screen::ScreenHandle};

pub(super) fn agy(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    use ProgramStatus::{Blocked, Idle, Working};

    if let Some(report) = snapshot.osc7501() {
        return report.status();
    }
    // All supported layouts include a rule, arrow or braille glyph.
    if let ScreenHandle::Lazy { replay, .. } = &snapshot.screen
        && !replay.contains(&0xe2)
    {
        return None;
    }
    let screen = snapshot.screen()?;
    let (_, cols) = screen.size();
    let mut rows: Vec<_> = screen.rows(0, cols).filter(|row| !row.trim().is_empty()).collect();
    rows.drain(..rows.len().saturating_sub(12));
    let (footer, above) = rows.split_last()?;
    let footer = footer.trim().to_ascii_lowercase();
    let cancel = footer.starts_with("esc to cancel");
    let previous = above.last().map_or("", |row| row.trim());
    let hints = if cancel { previous.to_ascii_lowercase() } else { footer.clone() };
    if hints.starts_with("↑/↓ navigate") {
        if hints.contains("tab amend") || hints.contains("esc skip") {
            return Some(Blocked);
        }
        if hints.contains("enter confirm") {
            let dialog = rows[rows.len().saturating_sub(8)..].join(" ").to_ascii_lowercase();
            if dialog.contains("do you trust the contents of this project?")
                && dialog.contains("yes, i trust this folder")
            {
                return Some(Blocked);
            }
        }
        return None;
    }

    let border = previous.starts_with("───") && previous.chars().all(|ch| ch == '─');
    if border && footer.starts_with("? for shortcuts") {
        return Some(Idle);
    }
    if cancel
        && (border
            || above.iter().any(|row| {
                let line = row.trim();
                let label = line.trim_start_matches(|ch| ('\u{2801}'..='\u{28ff}').contains(&ch));
                label != line && label.starts_with(' ') && !label.trim().is_empty()
            }))
    {
        return Some(Working);
    }
    None
}

pub(super) fn kimi_agents(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    let Some((status, count)) = lower.rsplit_once('[') else {
        return false;
    };
    let mut words = status.strip_prefix("auto ").unwrap_or(status).split_whitespace();
    let Some(model) = words.next().filter(|word| word.starts_with("kimi")) else {
        return false;
    };
    model.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
        && words.next() == Some("thinking")
        && count.split_once(' ').is_some_and(|(n, label)| {
            n.parse::<u32>().is_ok_and(|n| n > 0)
                && matches!(label, "agent running]" | "agents running]")
        })
}

pub(super) fn kimi_panel(inner: &[String]) -> bool {
    let mut lines = inner.iter().map(|line| line.trim()).filter(|line| !line.is_empty());
    let Some(last) = lines.next_back() else { return false };
    let hints = last.to_ascii_lowercase();
    if hints.contains("↑↓ select")
        && hints.contains("esc cancel")
        && ["↵ choose", "↵ toggle", "↵ save"].iter().any(|key| hints.contains(key))
    {
        return lines.any(|line| line.eq_ignore_ascii_case("question") || line.starts_with("? "));
    }
    if !hints.contains(" choose") || !hints.contains("↵ confirm") {
        return false;
    }
    let mut prompt = false;
    let mut choice = false;
    for line in lines {
        let text = line.trim_start_matches('▶').trim_start().to_ascii_lowercase();
        prompt |= matches!(
            text.as_str(),
            "run this command?"
                | "write this file?"
                | "apply these edits?"
                | "stop this task?"
                | "ready to build with this plan?"
        ) || (text.starts_with("approve ") && text.ends_with('?'));
        choice |= ["approve", "reject", "revise"].iter().any(|word| text.starts_with(word));
    }
    prompt && choice
}
