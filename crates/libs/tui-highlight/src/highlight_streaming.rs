use super::MAX_HIGHLIGHT_LINE_BYTES;
use super::exceeds_highlight_limits;
use super::find_syntax;
use super::highlighted_line_spans;
use super::syntax_set;
use super::syntax_theme_revision;
use super::theme_lock;
use ratatui::text::Line;
use std::sync::Arc;
use syntect::easy::HighlightLines;
use syntect::highlighting::HighlightState;
use syntect::parsing::ParseState;
use syntect::util::LinesWithEndings;

pub struct StreamingCodeHighlighter {
    state: Option<HighlightedCode>,
}

struct HighlightedCode {
    bytes: usize,
    lines: usize,
    theme_revision: u64,
    syntax: (HighlightState, ParseState),
}

impl StreamingCodeHighlighter {
    pub fn new(code: &str, lang: &str, theme_revision: u64) -> Option<Self> {
        let theme = {
            let guard = match theme_lock().read() {
                Ok(theme) => theme,
                Err(poisoned) => poisoned.into_inner(),
            };
            if theme_revision != syntax_theme_revision() {
                return None;
            }
            Arc::clone(&guard)
        };
        let lines = code.lines().count();
        let syntax = find_syntax(lang).filter(|_| {
            !exceeds_highlight_limits(code.len(), lines)
                && !code.lines().any(|line| line.len() > MAX_HIGHLIGHT_LINE_BYTES)
        });
        let Some(syntax) = syntax else {
            return Some(Self { state: None });
        };
        let mut highlighter = HighlightLines::new(syntax, &theme);
        for line in LinesWithEndings::from(code) {
            highlighter.highlight_line(line, syntax_set()).ok()?;
        }
        Some(Self {
            state: Some(HighlightedCode {
                bytes: code.len(),
                lines,
                theme_revision,
                syntax: highlighter.state(),
            }),
        })
    }

    pub fn append(mut self, appended: &str) -> Option<(Self, Vec<Line<'static>>)> {
        if !appended.ends_with('\n') {
            return None;
        }
        let Some(mut state) = self.state.take() else {
            let lines = appended.lines().map(|line| Line::from(line.to_string())).collect();
            return Some((self, lines));
        };
        let bytes = state.bytes.checked_add(appended.len())?;
        let lines = state.lines.checked_add(appended.lines().count())?;
        if exceeds_highlight_limits(bytes, lines)
            || appended.lines().any(|line| line.len() > MAX_HIGHLIGHT_LINE_BYTES)
        {
            return None;
        }
        let theme = {
            let guard = match theme_lock().read() {
                Ok(theme) => theme,
                Err(poisoned) => poisoned.into_inner(),
            };
            if state.theme_revision != syntax_theme_revision() {
                return None;
            }
            Arc::clone(&guard)
        };
        let (highlight_state, parse_state) = state.syntax;
        let mut highlighter = HighlightLines::from_state(&theme, highlight_state, parse_state);
        let mut rendered = Vec::with_capacity(lines - state.lines);
        for line in LinesWithEndings::from(appended) {
            let ranges = highlighter.highlight_line(line, syntax_set()).ok()?;
            rendered.push(Line::from(highlighted_line_spans(ranges)));
        }
        state.bytes = bytes;
        state.lines = lines;
        state.syntax = highlighter.state();
        self.state = Some(state);
        Some((self, rendered))
    }
}

#[cfg(test)]
#[path = "highlight_streaming_tests.rs"]
mod tests;
