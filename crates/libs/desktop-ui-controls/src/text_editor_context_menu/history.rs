use iced::widget::text_editor::{Content, Cursor, KeyPress, Status};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct EditSnapshot {
    text: String,
    cursor: Cursor,
}

#[derive(Debug, Clone, Default)]
pub struct EditHistory {
    undo: VecDeque<EditSnapshot>,
    redo: VecDeque<EditSnapshot>,
}

impl EditHistory {
    pub fn snapshot(&self, editor: &Content) -> EditSnapshot {
        EditSnapshot { text: editor.text(), cursor: editor.cursor() }
    }

    pub fn record(&mut self, before: EditSnapshot, editor: &Content) {
        if before.text == editor.text() {
            return;
        }
        self.redo.clear();
        self.undo.push_back(before);
        // Large imported documents should not retain a hundred full copies.
        let mut bytes = self.undo.iter().map(|s| s.text.len()).sum::<usize>();
        while self.undo.len() > 100 || (self.undo.len() > 1 && bytes > 8 * 1024 * 1024) {
            bytes -= self.undo.pop_front().unwrap().text.len();
        }
    }

    pub fn undo(&mut self, editor: &mut Content) -> bool {
        let Some(previous) = self.undo.pop_back() else { return false };
        self.redo.push_back(self.snapshot(editor));
        previous.restore(editor);
        true
    }

    pub fn redo(&mut self, editor: &mut Content) -> bool {
        let Some(next) = self.redo.pop_back() else { return false };
        self.undo.push_back(self.snapshot(editor));
        next.restore(editor);
        true
    }

    pub fn remap_ascii_text(&mut self, old: &str, replacement: &str) {
        debug_assert!(old.is_ascii() && replacement.is_ascii() && old.len() == replacement.len());
        for snapshot in self.undo.iter_mut().chain(&mut self.redo) {
            if snapshot.text.contains(old) {
                snapshot.text = snapshot.text.replace(old, replacement);
            }
        }
    }
}

impl EditSnapshot {
    fn restore(self, editor: &mut Content) {
        *editor = Content::with_text(&self.text);
        editor.move_to(self.cursor);
    }
}

/// Returns true for redo and false for undo, only for the focused editor.
pub fn history_shortcut(key: &KeyPress) -> Option<bool> {
    if !matches!(key.status, Status::Focused { .. })
        || !key.modifiers.command()
        || key.modifiers.alt()
    {
        return None;
    }
    match key.key.to_latin(key.physical_key) {
        Some('z' | 'Z') => Some(key.modifiers.shift()),
        #[cfg(not(target_os = "macos"))]
        Some('y' | 'Y') if !key.modifiers.shift() => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
