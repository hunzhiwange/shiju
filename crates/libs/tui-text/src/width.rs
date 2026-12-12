use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

pub fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
        + text.chars().filter(|ch| matches!(ch, '\u{FF9E}' | '\u{FF9F}')).count()
}

pub fn char_width(ch: char) -> usize {
    if matches!(ch, '\u{FF9E}' | '\u{FF9F}') { 1 } else { UnicodeWidthChar::width(ch).unwrap_or(0) }
}

pub(crate) fn usable_content_width(total_width: usize, reserved_cols: usize) -> Option<usize> {
    total_width.checked_sub(reserved_cols).filter(|remaining| *remaining > 0)
}

pub(crate) fn usable_content_width_u16(total_width: u16, reserved_cols: u16) -> Option<usize> {
    usable_content_width(usize::from(total_width), usize::from(reserved_cols))
}

#[cfg(test)]
#[path = "width_tests.rs"]
mod tests;
