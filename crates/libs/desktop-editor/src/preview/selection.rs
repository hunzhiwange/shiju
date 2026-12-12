use unicode_width::UnicodeWidthChar;

pub fn editor_message_may_change_content(message: &iced_code_editor::Message) -> bool {
    matches!(
        message,
        iced_code_editor::Message::CharacterInput(_)
            | iced_code_editor::Message::Backspace
            | iced_code_editor::Message::Delete
            | iced_code_editor::Message::DeleteWordBack
            | iced_code_editor::Message::DeleteWordForward
            | iced_code_editor::Message::Enter
            | iced_code_editor::Message::Tab
            | iced_code_editor::Message::Backtab
            | iced_code_editor::Message::Paste(_)
            | iced_code_editor::Message::Cut
            | iced_code_editor::Message::DeleteSelection
            | iced_code_editor::Message::Undo
            | iced_code_editor::Message::Redo
            | iced_code_editor::Message::ReplaceNext
            | iced_code_editor::Message::ReplaceAll
            | iced_code_editor::Message::ImeCommit(_)
            | iced_code_editor::Message::MoveLineUp
            | iced_code_editor::Message::MoveLineDown
            | iced_code_editor::Message::DuplicateLineUp
            | iced_code_editor::Message::DuplicateLineDown
            | iced_code_editor::Message::ToggleComment
            | iced_code_editor::Message::VimKey(_)
    )
}

pub fn cursor_from_point(
    editor: &iced_code_editor::CodeEditor,
    point: iced::Point,
) -> Option<(usize, usize)> {
    let gutter_width = if editor.line_numbers_enabled() { 45.0 } else { 0.0 };

    if point.x < gutter_width {
        return None;
    }

    let visual_line_idx = (point.y / editor.line_height()) as usize;

    let content = editor.content();
    let lines: Vec<&str> = content.split('\n').collect();

    if lines.is_empty() {
        return Some((1, 1));
    }

    let line_idx = visual_line_idx.min(lines.len().saturating_sub(1));
    let line = lines[line_idx];

    let x_in_text = (point.x - gutter_width - 5.0).max(0.0);

    let mut current_width = 0.0;
    let mut col_offset = 0usize;
    for c in line.chars() {
        let w = match c.width() {
            Some(w) if w > 1 => editor.full_char_width(),
            Some(_) => editor.char_width(),
            None => 0.0,
        };

        if current_width + w / 2.0 > x_in_text {
            break;
        }
        current_width += w;
        col_offset += 1;
    }

    Some((line_idx + 1, col_offset + 1))
}

pub fn normalize_pos(a: (usize, usize), b: (usize, usize)) -> ((usize, usize), (usize, usize)) {
    if a.0 < b.0 || (a.0 == b.0 && a.1 <= b.1) { (a, b) } else { (b, a) }
}

pub fn update_context_target_from_editor_event(
    active_preview_path: &Option<String>,
    preview_tabs: &[super::PreviewTab],
    preview_context_target: &mut Option<(String, usize, usize, usize, usize)>,
    evt: &iced_code_editor::Message,
) {
    let Some(path) = active_preview_path.clone() else {
        return;
    };

    let Some(tab) = preview_tabs.iter().find(|t| t.path == path) else {
        return;
    };

    match evt {
        iced_code_editor::Message::MouseClick(point) => {
            if let Some((line, col)) = cursor_from_point(&tab.editor.inner, *point) {
                (*preview_context_target) = Some((path, line, col, line, col));
            }
        }
        iced_code_editor::Message::ContextMenuRequested(point) => {
            let Some((line, col)) = cursor_from_point(&tab.editor.inner, *point) else {
                return;
            };
            let clicked_inside_active_selection = matches!(
                *preview_context_target,
                Some((ref target_path, start_line, start_col, end_line, end_col))
                    if *target_path == path
                        && (start_line, start_col) != (end_line, end_col)
                        && (start_line, start_col) <= (line, col)
                        && (line, col) <= (end_line, end_col)
            );
            if !clicked_inside_active_selection {
                (*preview_context_target) = Some((path, line, col, line, col));
            }
        }
        iced_code_editor::Message::MouseDrag(point) => {
            let Some((line, col)) = cursor_from_point(&tab.editor.inner, *point) else {
                return;
            };

            if let Some((target_path, start_line, start_col, _, _)) =
                preview_context_target.clone()
                && target_path == path
            {
                let ((sl, sc), (el, ec)) = normalize_pos((start_line, start_col), (line, col));
                (*preview_context_target) = Some((path, sl, sc, el, ec));
            } else {
                (*preview_context_target) = Some((path, line, col, line, col));
            }
        }
        _ => {}
    }
}

#[cfg(test)] #[path = "editor_tests.rs"] mod editor_tests;
