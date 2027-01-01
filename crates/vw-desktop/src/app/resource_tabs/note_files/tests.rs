use super::*;
use gateway_desktop_settings::stickies::{Folder, Note as Sticky};

fn message(_: Action) -> Message {
    Message::None
}

fn file() -> Attachment {
    Attachment { id: "a".repeat(32), name: "示例.pdf".into(), size: 42 }
}

#[test]
fn uploads_follow_front_insert_and_reordering_but_not_deleted_targets() {
    let mut state = State::default();
    let i18n = I18n::new(Default::default());
    let mut notes = vec![Sticky::default(); 3];
    state.uploads.push(Upload { request: 1, index: 0, progress: None, paths: None, anchor: None });
    state.front(None);
    state.front(Some(2));
    let outcome = state.handle(&mut notes, Action::Finished(1, vec![file()], None), i18n, message);
    assert_eq!(outcome.changed, Some(2));
    assert_eq!(notes[2].attachments.len(), 1);
    state.uploads.push(Upload { request: 2, index: 0, progress: None, paths: None, anchor: None });
    state.removed(0);
    let late = state.handle(&mut notes, Action::Finished(2, vec![file()], None), i18n, message);
    assert!(late.changed.is_none());
    assert!(notes[0].attachments.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn saving_a_preview_replaces_only_the_target_notes_copy() {
    let original = Attachment { name: "photo.jpg".into(), ..file() };
    let replacement = Attachment {
        id: "b".repeat(32),
        name: "photo.png".into(),
        size: 91,
    };
    let note = Sticky { attachments: vec![original.clone()], ..Sticky::default() };
    let mut notes = vec![note.clone(), note];
    let mut state = State { preview_target: Some((7, 1)), ..State::default() };
    notes.rotate_right(1);
    state.front(Some(1));
    assert_eq!(
        state.replace_image(&mut notes, 7, &original, replacement.clone()),
        Some(0)
    );
    assert!(notes[0].attachments == [replacement.clone()]);
    assert!(notes[1].attachments == [original.clone()]);
    notes.remove(0);
    state.removed(0);
    assert_eq!(state.replace_image(&mut notes, 7, &original, replacement), None);
    assert!(notes[0].attachments == [original]);
}

#[test]
fn trashed_stickies_keep_attachments_read_only() {
    let mut notes =
        [Sticky { folder: Folder::Trash, attachments: vec![file()], ..Sticky::default() }];
    let mut state = State::default();
    let i18n = I18n::new(Default::default());
    let remove = || Action::Remove(0, file().id);
    assert!(state.handle(&mut notes, remove(), i18n, message).changed.is_none());
    assert_eq!(notes[0].attachments.len(), 1);
    notes[0].folder = Folder::Board;
    assert_eq!(state.handle(&mut notes, remove(), i18n, message).changed, Some(0));
    assert!(notes[0].attachments.is_empty());
}

fn middle() -> text_editor::Cursor {
    text_editor::Cursor {
        position: text_editor::Position { line: 0, column: "前".len() },
        selection: None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn upload_inserts_images_only_at_captured_cursor_and_removes_the_reference() {
    let mut state = State::default();
    let i18n = I18n::new(Default::default());
    let mut notes = [Sticky { text: "前后".into(), ..Sticky::default() }];
    let anchor = Anchor { source: notes[0].text.clone(), cursor: Some(middle()) };
    state.uploads.push(Upload {
        request: 42,
        index: 0,
        progress: None,
        paths: None,
        anchor: Some(anchor),
    });
    let picture = Attachment { id: "b".repeat(32), name: "照片[1].png".into(), size: 42 };
    let mut outcome = state.handle(
        &mut notes,
        Action::Finished(42, vec![file(), picture.clone()], None),
        i18n,
        message,
    );
    outcome.apply(&mut notes[0].text, None);
    let source = &notes[0].text;
    let (range, id) = inline::images(source).next().unwrap();
    assert_eq!(id, picture.id);
    assert_eq!(source[..range.start].trim(), "前");
    assert_eq!(source[range.end..].trim(), "后");
    assert!(!source.contains("示例.pdf"));
    let mut result = state.handle(&mut notes, Action::Remove(0, picture.id), i18n, message);
    result.apply(&mut notes[0].text, None);
    assert!(!notes[0].text.contains(inline::PREFIX));
    assert_eq!(notes[0].attachments.len(), 1);
}

#[test]
fn paste_uses_original_position_even_when_more_text_is_typed() {
    let mut source = "前新后".to_owned();
    let anchor = Anchor { source: "前后".into(), cursor: Some(middle()) };
    let mut result =
        Outcome { change: Some(Change::Text(anchor, "粘贴".into())), ..Outcome::default() };
    result.apply(&mut source, None);
    assert_eq!(source, "前粘贴新后");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn preview_follows_first_inline_occurrence_then_remaining_attachments() {
    use gateway_desktop_settings::memos::{Body, Note as Memo};

    let files = ["a", "b", "c", "d"].map(|id| Attachment {
        id: id.repeat(32),
        name: format!("{id}.png"),
        size: 10,
    });
    let link = |i: usize| format!("![]({}{})", inline::PREFIX, files[i].id);
    let text = format!("{}\n{}\n{}", link(2), link(0), link(2));
    let mut memo = Memo {
        placement: Default::default(),
        title: String::new(),
        modified: 1,
        body: Body::Text(text.clone()),
        attachments: files.to_vec(),
    };
    let mut sticky = Sticky { text, attachments: files.to_vec(), ..Sticky::default() };
    for ordered in [inline::preview_files(&mut memo), inline::preview_files(&mut sticky)] {
        let names: Vec<_> = ordered.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["c.png", "a.png", "b.png", "d.png"]);
    }
    assert!(memo.attachments == files && sticky.attachments == files);
}
