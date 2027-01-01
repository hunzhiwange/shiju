use super::{NoteTarget, request_stream};
use crate::text_editor_context_menu::TextContextAction;

#[test]
fn text_actions_send_one_request_per_destination_without_logging_note_contents() {
    let mut requests = request_stream();
    let source = "  **选中的文字**\n第二行  ";
    for target in NoteTarget::ALL {
        assert_eq!(NoteTarget::from_editor_action(target.editor_action()), Some(target));
        let action = TextContextAction::AddNote(target);
        assert!(action.dispatch(source.into()).is_none());
        let request = requests.try_recv().expect("request from the text menu");
        assert_eq!(request.target, target);
        assert_eq!(request.text, source);
        assert!(!format!("{request:?}").contains("选中的文字"));
        assert!(action.dispatch(" \n\t".into()).is_none());
        assert!(requests.try_recv().is_err());
    }
    assert_eq!(NoteTarget::from_editor_action("app.insert_selection"), None);
}
