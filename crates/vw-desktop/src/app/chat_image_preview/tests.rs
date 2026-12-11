use super::*;
use crate::app::models::{ChatMessage, ChatRole};

fn message(role: ChatRole, content: &str) -> ChatMessage {
    ChatMessage {
        role,
        content: content.into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

fn preview(app: &App) -> &Preview {
    app.chat_image_preview.active.as_ref().unwrap()
}

fn press(app: &mut App, key: Named, modifiers: Modifiers) {
    let message = Message::View(ViewMessage::GlobalKeyPressed(Key::Named(key), modifiers));
    let _ = intercept(app, &message).expect("preview consumes global keys");
}

#[test]
fn gallery_preserves_message_and_attachment_positions_and_resolves_local_links() {
    let mut app = App::new().0;
    let root = tempfile::tempdir().unwrap();
    app.navigation_tabs.project_path = Some(root.path().to_str().unwrap().into());
    app.session_state.active_session_id = Some("gallery".into());
    app.current_session_runtime_mut().stream_save.seq_base = 41;
    app.chat_view.chat = vec![
        message(ChatRole::User, "[IMAGE:a.png][DOCUMENT:notes.pdf][IMAGE:b.jpg]"),
        message(
            ChatRole::Assistant,
            concat!(
                "<think>![](hidden.png)</think>\n",
                "![diagram](diagram.png) [same](diagram.png) [notes](notes.pdf)\n",
                "![web](https://example.com/image.png)\n",
                "```text\n![example](code.png)\n```",
            ),
        ),
        message(ChatRole::User, "[IMAGE:a.png]"),
    ];
    let session = Some("gallery");
    let selected = Source::attachment("b.jpg".into(), session, 41, 2);
    let gallery = Gallery::new(&app, selected.clone());
    assert_eq!(gallery.index, 1);
    assert_eq!(
        gallery.items,
        vec![
            Source::attachment("a.png".into(), session, 41, 0),
            selected,
            Source::Message {
                path: root.path().join("diagram.png").to_str().unwrap().into(),
                session_id: Some("gallery".into()),
                message_key: Some("seq:42:markdown".into()),
            },
            Source::attachment("a.png".into(), session, 43, 0),
        ]
    );
    let _ = update(&mut app, Event::Open(gallery.items[2].clone()));
    press(&mut app, Named::ArrowLeft, Modifiers::empty());
    assert_eq!(preview(&app).gallery.current(), &gallery.items[1]);
    press(&mut app, Named::ArrowRight, Modifiers::empty());
    assert_eq!(preview(&app).gallery.current(), &gallery.items[2]);

    let other = Source::attachment("b.jpg".into(), Some("other"), 41, 2);
    assert_eq!(Gallery::new(&app, other.clone()).items, vec![other]);
}

#[test]
fn arrows_and_buttons_share_bounds_and_ignore_stale_loads() {
    let mut app = App::new().0;
    app.session_state.files = vec!["a.png".into(), "notes.txt".into(), "b.png".into()];
    let _ = update(&mut app, Event::Open(Source::Draft("a.png".into())));
    let first = preview(&app).id;
    assert!(preview(&app).previous().is_none());
    press(&mut app, Named::ArrowLeft, Modifiers::empty());
    press(&mut app, Named::ArrowRight, Modifiers::SHIFT);
    assert_eq!(preview(&app).id, first);

    press(&mut app, Named::ArrowRight, Modifiers::empty());
    let second = preview(&app).id;
    assert_ne!(first, second);
    assert_eq!(preview(&app).gallery.current().path(), Some("b.png"));
    assert!(preview(&app).next().is_none());
    let _ = update(&mut app, Event::Loaded(first, Err("stale")));
    assert!(preview(&app).load_error.is_none());
    let _ = update(&mut app, Event::Loaded(second, Err("missing")));
    assert_eq!(preview(&app).load_error, Some("missing"));
    let previous = preview(&app).previous().unwrap();
    let _ = update(&mut app, previous);
    assert_eq!(preview(&app).gallery.current().path(), Some("a.png"));
    assert!(preview(&app).load_error.is_none());
}

#[test]
fn popups_and_confirmation_own_the_keyboard_until_dismissed() {
    let mut app = App::new().0;
    app.session_state.files = vec!["a.png".into(), "b.png".into()];
    let _ = update(&mut app, Event::Open(Source::Draft("b.png".into())));
    let _ = update(&mut app, Event::Popup(Popup::Zoom));
    press(&mut app, Named::ArrowLeft, Modifiers::empty());
    assert_eq!(preview(&app).gallery.index, 1);
    press(&mut app, Named::Escape, Modifiers::empty());
    app.chat_image_preview.active.as_mut().unwrap().pending = Some(Destination::Image(0));
    press(&mut app, Named::ArrowLeft, Modifiers::empty());
    press(&mut app, Named::Escape, Modifiers::empty());
    assert_eq!(preview(&app).pending, None);
    assert_eq!(preview(&app).gallery.index, 1);
    app.chat_image_preview.active.as_mut().unwrap().pending = Some(Destination::Image(0));
    let _ = update(&mut app, Event::Discard);
    assert_eq!(preview(&app).gallery.index, 0);
    press(&mut app, Named::Escape, Modifiers::empty());
    assert!(!app.chat_image_preview.is_open());
}
