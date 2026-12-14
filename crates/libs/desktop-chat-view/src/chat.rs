use iced::widget::text_editor;
use std::sync::Arc;

pub fn append_line(input_editor: &mut text_editor::Content, s: &str) {
    let mut text = input_editor.text().to_string();
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(s);
    *input_editor = text_editor::Content::with_text(&text);

    input_editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
}

pub fn insert_at_cursor(input_editor: &mut text_editor::Content, s: &str) {
    input_editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    input_editor
        .perform(text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(s.to_string()))));
}

pub fn format_position(path: &str, line: usize, col: usize) -> String {
    format!("文件:{} 行:{} 列:{}", path, line, col)
}

pub fn format_selection_positions(
    path: &str,
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
) -> String {
    format!("@{}:{}:{}-{}:{}", path, start_line, start_col, end_line, end_col)
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod chat_tests;
