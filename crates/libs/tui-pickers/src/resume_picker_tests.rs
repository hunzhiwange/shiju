use super::*;
use crossterm::event::KeyCode;
#[test]
fn resume_picker_is_data_driven_and_cancelable() {
    let mut picker = ResumePicker::new(vec![V3SelectionItem::new("thread-1", "Fix parser")]);
    assert_eq!(picker.handle_key_event(KeyEvent::from(KeyCode::Esc)), V3Action::Cancel);
}
