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
    let message = Message::View(Box::new(ViewMessage::GlobalKeyPressed(Key::Named(key), modifiers)));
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

#[tokio::test]
async fn exported_images_decode_png_and_jpeg_and_reject_invalid_bytes() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use image::{DynamicImage, ImageFormat};
    use std::io::Cursor;

    for format in [ImageFormat::Png, ImageFormat::Jpeg] {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(3, 2).write_to(&mut bytes, format).unwrap();
        let encoded = STANDARD.encode(bytes.into_inner());
        assert!(storage::decode_exported_image(encoded).await.is_ok());
    }
    assert!(storage::decode_exported_image(STANDARD.encode(b"invalid")).await.is_err());
}

#[test]
fn task_preview_follows_body_threads_and_flat_activity_order() {
    use desktop_task_board::detail::ActivityTab;
    use serde_json::json;

    let mut app = App::new().0;
    let task = desktop_task_model::Task::new(42);
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail_activity_newest_first = false;
    let state = &mut app.task_board.detail;
    state.project = "/project".into();
    state.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    state.activity_tab = ActivityTab::Notes;
    state.prompt_markdown.update("![body](attachment:body)");
    let files = ["extra", "later", "body", "first", "reply", "removed"]
        .map(|id| json!({"id":id, "name":format!("{id}.png"), "size_bytes":1}));
    state.data = Some(serde_json::from_value(json!({
        "created_at_ms":1, "updated_at_ms":4, "attachments":files,
        "collaboration":{"comments":[
            {"id":"a","created_at_ms":1,"author":"user","body":"","file_ids":["first"]},
            {"id":"b","created_at_ms":2,"author":"user","body":"","file_ids":["later"]},
            {"id":"c","created_at_ms":3,"author":"user","body":"","reply_to":"a","file_ids":["reply"]},
            {"id":"d","created_at_ms":4,"author":"user","body":"","deleted":true,"file_ids":["removed"]}
        ]}
    })).unwrap());
    let selected = Source::TaskAttachment {
        project: state.project.clone(),
        task: state.task_id.clone(),
        file: state.data.as_ref().unwrap().attachments[4].clone(),
    };
    let names = |gallery: &Gallery| gallery.items.iter().map(Source::name).collect::<Vec<_>>();
    let _ = update(&mut app, Event::Open(selected.clone()));
    assert_eq!(
        names(&preview(&app).gallery),
        ["body.png", "extra.png", "first.png", "reply.png", "later.png"]
    );
    press(&mut app, Named::ArrowRight, Modifiers::empty());
    assert_eq!(preview(&app).gallery.current().name(), "later.png");
    press(&mut app, Named::ArrowLeft, Modifiers::empty());
    assert_eq!(preview(&app).gallery.current(), &selected);
    app.task_board.detail_activity_newest_first = true;
    app.task_board.detail.activity_tab = ActivityTab::Activity;
    assert_eq!(
        names(&Gallery::new(&app, selected)),
        ["body.png", "extra.png", "reply.png", "later.png", "first.png"]
    );
}

#[test]
fn note_gallery_keeps_window_and_selects_by_id_among_image_attachments() {
    use gateway_desktop_settings::note_files::Attachment;

    let file =
        |id: &str, name: &str| Attachment { id: id.repeat(32), name: name.to_owned(), size: 10 };
    let files = [file("a", "same.png"), file("b", "doc.txt"), file("c", "same.png")];
    for (kind, window) in [("memos", None), ("stickies", Some(iced::window::Id::unique()))] {
        let mut gallery = Gallery::note(kind, &files, &files[2].id, window, None).unwrap();
        assert_eq!(gallery.items.len(), 2);
        assert_eq!(gallery.index, 1);
        assert!(!gallery.current().can_save());
        assert_eq!(gallery.window(), window);
        gallery.index = 0;
        assert_eq!(gallery.window(), window);
        assert!(Gallery::note(kind, &files, &files[1].id, window, None).is_none());
        let writable = Gallery::note(kind, &files, &files[2].id, window, Some(1)).unwrap();
        assert!(writable.current().can_save());
    }
}

#[test]
fn note_preview_buttons_and_arrow_keys_navigate_from_clicked_image() {
    use gateway_desktop_settings::note_files::Attachment;

    let files = ["a", "b", "c"].map(|id| Attachment {
        id: id.repeat(32),
        name: format!("{id}.png"),
        size: 10,
    });
    for kind in ["memos", "stickies"] {
        let mut app = App::new().0;
        let gallery = Gallery::note(kind, &files, &files[1].id, None, Some(1)).unwrap();
        let _ = update(&mut app, Event::OpenGallery(gallery));
        assert_eq!(preview(&app).gallery.current().name(), "b.png");
        let next = preview(&app).next().unwrap();
        let _ = update(&mut app, next);
        assert_eq!(preview(&app).gallery.current().name(), "c.png");
        assert!(preview(&app).next().is_none());
        press(&mut app, Named::ArrowLeft, Modifiers::empty());
        let previous = preview(&app).previous().unwrap();
        let _ = update(&mut app, previous);
        assert_eq!(preview(&app).gallery.current().name(), "a.png");
        assert!(preview(&app).previous().is_none());
        press(&mut app, Named::ArrowRight, Modifiers::empty());
        assert_eq!(preview(&app).gallery.current().name(), "b.png");
    }
}

#[test]
fn preview_capsule_tokens_and_quiet_buttons_adapt_across_themes() {
    use config_ui::VisualQualityMode;
    use desktop_ui_controls::glass::resolve_glass_tokens;
    use iced::widget::button;
    use iced::{Color, Theme};

    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            let tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            let capsule = view::preview_capsule_tokens(&tokens);
            assert!(
                capsule.is_dark,
                "floating preview toolbar capsule should keep dark frosted surface"
            );
            assert_eq!(capsule.quality_mode, mode);

            let idle = view::capsule_action_style(
                &theme,
                button::Status::Active,
                false,
                capsule.text_primary,
            );
            let hovered = view::capsule_action_style(
                &theme,
                button::Status::Hovered,
                false,
                capsule.text_primary,
            );
            let selected = view::capsule_action_style(
                &theme,
                button::Status::Active,
                true,
                capsule.text_primary,
            );
            assert!(idle.background.is_none());
            assert_eq!(idle.border.width, 0.0);
            assert!(hovered.background.is_some());
            assert!(selected.background.is_some());
            assert_eq!(selected.border.width, 1.0);
            assert_eq!(selected.border.radius.top_left, 999.0);
            assert_ne!(idle.text_color, Color::TRANSPARENT);
        }
    }
}

#[test]
fn with_preview_builds_dark_and_light_glass_overlays() {
    use config_ui::VisualQualityMode;
    use desktop_ui_controls::glass::resolve_glass_tokens;
    use iced::Theme;

    let mut app = App::new().0;
    app.session_state.files = vec!["a.png".into(), "b.png".into()];
    let _ = update(&mut app, Event::Open(Source::Draft("a.png".into())));

    for theme in [Theme::Dark, Theme::Light] {
        app.appearance.glass_tokens =
            resolve_glass_tokens(&theme, None, VisualQualityMode::Ultra, false, false);
        std::hint::black_box(view::with_preview(&app, None, iced::widget::Space::new().into()));
    }

    app.chat_image_preview.active.as_mut().unwrap().pending = Some(Destination::Close);
    std::hint::black_box(view::with_preview(&app, None, iced::widget::Space::new().into()));
}
