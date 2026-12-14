use super::*;
use crossterm::event::KeyCode;
#[test]
fn theme_picker_confirms_without_persisting_configuration() {
    let mut picker = ThemePicker::new(vec![V3SelectionItem::new("dark", "Dark")]);
    assert_eq!(
        picker.handle_key_event(KeyEvent::from(KeyCode::Enter)),
        V3Action::Select { surface: "theme".into(), item_id: "dark".into() }
    );
}
