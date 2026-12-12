use crate::width::display_width;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub explicit_break: bool,
}

impl Row {
    pub fn width(&self) -> usize {
        display_width(&self.text)
    }
}

pub struct RowBuilder {
    target_width: usize,
    current_line: String,
    rows: Vec<Row>,
}

impl RowBuilder {
    pub fn new(target_width: usize) -> Self {
        Self { target_width: target_width.max(1), current_line: String::new(), rows: Vec::new() }
    }

    pub fn set_width(&mut self, width: usize) {
        self.target_width = width.max(1);
        let mut all = String::new();
        for row in self.rows.drain(..) {
            all.push_str(&row.text);
            if row.explicit_break {
                all.push('\n');
            }
        }
        all.push_str(&self.current_line);
        self.current_line.clear();
        self.push_fragment(&all);
    }

    pub fn push_fragment(&mut self, fragment: &str) {
        if fragment.is_empty() {
            return;
        }
        let mut start = 0usize;
        for (i, ch) in fragment.char_indices() {
            if ch == '\n' {
                if start < i {
                    self.current_line.push_str(&fragment[start..i]);
                }
                self.flush_current_line(true);
                start = i + ch.len_utf8();
            }
        }
        if start < fragment.len() {
            self.current_line.push_str(&fragment[start..]);
            self.wrap_current_line();
        }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn display_rows(&self) -> Vec<Row> {
        let mut out = self.rows.clone();
        if !self.current_line.is_empty() {
            out.push(Row { text: self.current_line.clone(), explicit_break: false });
        }
        out
    }

    pub fn drain_commit_ready(&mut self, max_keep: usize) -> Vec<Row> {
        let display_count = self.rows.len() + if self.current_line.is_empty() { 0 } else { 1 };
        if display_count <= max_keep {
            return Vec::new();
        }
        let to_commit = display_count - max_keep;
        let commit_count = to_commit.min(self.rows.len());
        let mut drained = Vec::with_capacity(commit_count);
        for _ in 0..commit_count {
            drained.push(self.rows.remove(0));
        }
        drained
    }

    fn flush_current_line(&mut self, explicit_break: bool) {
        self.wrap_current_line();
        if explicit_break {
            if self.current_line.is_empty() {
                self.rows.push(Row { text: String::new(), explicit_break: true });
            } else {
                let mut s = String::new();
                std::mem::swap(&mut s, &mut self.current_line);
                self.rows.push(Row { text: s, explicit_break: true });
            }
        }
        self.current_line.clear();
    }

    fn wrap_current_line(&mut self) {
        loop {
            if self.current_line.is_empty() {
                break;
            }
            let (prefix, suffix, taken) =
                take_prefix_by_width(&self.current_line, self.target_width);
            if taken == 0 {
                if let Some(grapheme) = self.current_line.graphemes(true).next() {
                    let len = grapheme.len();
                    let p = self.current_line[..len].to_string();
                    self.rows.push(Row { text: p, explicit_break: false });
                    self.current_line = self.current_line[len..].to_string();
                    continue;
                }
                break;
            }
            if suffix.is_empty() {
                break;
            } else {
                self.rows.push(Row { text: prefix, explicit_break: false });
                self.current_line = suffix.to_string();
            }
        }
    }
}

pub fn take_prefix_by_width(text: &str, max_cols: usize) -> (String, &str, usize) {
    if max_cols == 0 || text.is_empty() {
        return (String::new(), text, 0);
    }
    let mut cols = 0usize;
    let mut end_idx = 0usize;
    for (i, grapheme) in text.grapheme_indices(true) {
        let grapheme_width = display_width(grapheme);
        if cols.saturating_add(grapheme_width) > max_cols {
            break;
        }
        cols += grapheme_width;
        end_idx = i + grapheme.len();
        if cols == max_cols {
            break;
        }
    }
    let prefix = text[..end_idx].to_string();
    let suffix = &text[end_idx..];
    (prefix, suffix, cols)
}

#[cfg(test)]
#[path = "live_wrap_tests.rs"]
mod tests;
