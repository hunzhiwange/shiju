#[cfg(test)]
use ratatui::text::Line;

#[cfg(test)]
pub fn is_blank_line_spaces_only(line: &Line<'_>) -> bool {
    if line.spans.is_empty() {
        return true;
    }
    line.spans.iter().all(|s| s.content.is_empty() || s.content.chars().all(|c| c == ' '))
}
