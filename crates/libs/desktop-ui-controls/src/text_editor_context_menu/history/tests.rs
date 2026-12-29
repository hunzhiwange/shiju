use super::*;
use iced::widget::text_editor::{Action, Edit, Motion};

#[test]
fn undo_restores_selection_and_redo_restores_replacement() {
    let mut history = EditHistory::default();
    let mut editor = Content::with_text("中文\n**bold**");
    editor.perform(Action::SelectAll);
    let before = history.snapshot(&editor);
    editor.perform(Action::Edit(Edit::Insert('新')));
    history.record(before, &editor);
    assert!(history.undo(&mut editor));
    assert_eq!(editor.selection().as_deref(), Some("中文\n**bold**"));
    assert!(history.redo(&mut editor));
    assert_eq!(editor.text(), "新");
    assert!(!history.redo(&mut editor));
}

#[test]
fn only_a_real_edit_discards_redo() {
    let mut history = EditHistory::default();
    let mut editor = Content::new();
    for c in ['a', 'b'] {
        let before = history.snapshot(&editor);
        editor.perform(Action::Edit(Edit::Insert(c)));
        history.record(before, &editor);
        assert!(!history.redo(&mut editor));
        assert!(history.undo(&mut editor));
        let before = history.snapshot(&editor);
        editor.perform(Action::Move(Motion::DocumentEnd));
        history.record(before, &editor);
        assert!(history.redo(&mut editor));
        assert_eq!(editor.text(), c.to_string());
        assert!(history.undo(&mut editor));
        assert!(!history.undo(&mut editor));
    }
}
