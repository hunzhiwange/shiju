use crossterm::event::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEditResult {
    NoChange,

    Updated,
}

pub fn apply_key_to_input(
    input: &mut String,
    cursor_idx: &mut usize,
    key: KeyCode,
) -> InputEditResult {
    match key {
        KeyCode::Left => {
            *cursor_idx = cursor_idx.saturating_sub(1);
            InputEditResult::Updated
        }

        KeyCode::Right => {
            if *cursor_idx < input.chars().count() {
                *cursor_idx += 1;
            }
            InputEditResult::Updated
        }

        KeyCode::Home => {
            *cursor_idx = 0;
            InputEditResult::Updated
        }

        KeyCode::End => {
            *cursor_idx = input.chars().count();
            InputEditResult::Updated
        }

        KeyCode::Backspace => {
            if *cursor_idx > 0 {
                let mut chars: Vec<char> = input.chars().collect();
                chars.remove(*cursor_idx - 1);
                *input = chars.into_iter().collect();
                *cursor_idx = cursor_idx.saturating_sub(1);
            }
            InputEditResult::Updated
        }

        KeyCode::Delete => {
            if *cursor_idx < input.chars().count() {
                let mut chars: Vec<char> = input.chars().collect();
                chars.remove(*cursor_idx);
                *input = chars.into_iter().collect();
            }
            InputEditResult::Updated
        }

        KeyCode::Char('\n' | '\r') => {
            let mut chars: Vec<char> = input.chars().collect();
            chars.insert(*cursor_idx, '\n');
            *input = chars.into_iter().collect();
            *cursor_idx += 1;
            InputEditResult::Updated
        }

        KeyCode::Char(ch) => {
            let mut chars: Vec<char> = input.chars().collect();
            chars.insert(*cursor_idx, ch);
            *input = chars.into_iter().collect();
            *cursor_idx += 1;
            InputEditResult::Updated
        }

        _ => InputEditResult::NoChange,
    }
}

pub fn insert_newline(input: &mut String, cursor_idx: &mut usize) {
    let mut chars: Vec<char> = input.chars().collect();
    chars.insert(*cursor_idx, '\n');
    *input = chars.into_iter().collect();
    *cursor_idx += 1;
}
