use super::input_editor::{
    binding_from_key_press, build_input_editor, input_context_menu,
    input_context_menu_button_style, input_context_menu_style,
};
use super::slice_message::Message;
use iced::keyboard;
use iced::widget::button;
use iced::widget::text_editor::{Binding, Content, KeyPress, Status};
use iced::{Background, Color, Length, Theme};

fn key_press(key: keyboard::Key, modifiers: keyboard::Modifiers) -> KeyPress {
    KeyPress {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
        modifiers,
        text: None,
        status: Status::Focused { is_hovered: false },
    }
}

fn key_press_with_text(
    key: keyboard::Key,
    modifiers: keyboard::Modifiers,
    text: &'static str,
) -> KeyPress {
    let mut key_press = key_press(key, modifiers);
    key_press.text = Some(text.into());
    key_press
}

fn named_key(named: keyboard::key::Named) -> keyboard::Key {
    keyboard::Key::Named(named)
}

fn bg_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        other => panic!("expected color background, got {other:?}"),
    }
}

fn assert_custom_chat(binding: Option<Binding<Message>>, expected: fn(&Message) -> bool) {
    match binding {
        Some(Binding::Custom(chat)) => assert!(expected(&chat)),
        _ => panic!("expected custom chat binding"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn editor_height_follows_visual_lines_and_caps_the_scroll_viewport() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::{layout, widget::Tree};
    use iced::{Font, Pixels, Size};

    let app = editor_state();
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("renderer");
    let layout = |draft: &str, width, height| {
        let content = Content::with_text(draft);
        let mut editor = build_editor(&app, &content);
        let mut tree = Tree::new(editor.as_widget());
        editor.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, height)),
        )
    };

    assert_eq!(layout("", 600.0, 800.0).size().height, 95.0);
    assert_eq!(layout("one\ntwo\nthree\nfour", 600.0, 800.0).size().height, 121.0);

    let wrapped = layout(&"wrapped".repeat(18), 160.0, 800.0);
    assert!(wrapped.size().height > 95.0);
    let long = "one\n".repeat(20);
    let capped = layout(&long, 600.0, 800.0);
    assert_eq!(capped.size().height, 303.0);
    assert!(capped.children()[0].children()[0].size().height > capped.size().height);
    assert_eq!(layout(&long, 600.0, 300.0).size().height, 180.0);
}

#[test]
fn build_input_editor_wraps_context_menu_when_open() {
    let mut app = editor_state();
    app.context_menu_position = Some((10.0, 20.0));
    app.context_menu_open = true;
    let content = Content::with_text("hello\nworld");

    let element = build_editor(&app, &content);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn build_input_editor_ignores_context_menu_anchor_when_closed() {
    let mut app = editor_state();
    app.context_menu_position = Some((10.0, 20.0));
    app.context_menu_open = false;
    let content = Content::with_text("one\ntwo\nthree\nfour\nfive");

    let element = build_editor(&app, &content);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn input_context_menu_includes_note_actions() {
    let content = Content::with_text("draft");
    let menu = input_context_menu(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        &content,
    );
    let tree = iced::advanced::widget::Tree::new(&menu);
    assert_eq!(tree.children.len(), 6);

    assert_eq!(menu.as_widget().size().width, Length::Shrink);
}

#[test]
fn input_context_menu_styles_cover_theme_and_status_variants() {
    for theme in [Theme::Light, Theme::Dark] {
        let idle = input_context_menu_button_style(&theme, button::Status::Active);
        let hovered = input_context_menu_button_style(&theme, button::Status::Hovered);
        let pressed = input_context_menu_button_style(&theme, button::Status::Pressed);

        assert!(idle.background.is_none());
        assert!(hovered.background.is_some());
        assert_ne!(hovered.background, pressed.background);
        assert_eq!(idle.border.width, 0.0);
        assert_eq!(idle.text_color, theme.palette().text);

        let menu = input_context_menu_style(&theme);
        assert!(matches!(menu.background, Some(Background::Color(_))));
        assert_eq!(menu.border.width, 1.0);
        assert_eq!(menu.border.radius.top_left, 8.0);
        assert!(menu.shadow.blur_radius > 0.0);
    }

    assert_ne!(
        bg_color(input_context_menu_style(&Theme::Light).background),
        bg_color(input_context_menu_style(&Theme::Dark).background)
    );
}

#[test]
fn file_search_key_bindings_capture_navigation_and_selection() {
    let mut app = editor_state();
    app.show_file_search = true;

    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::ArrowUp), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::FileSearchNavigateUp),
    );
    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::ArrowDown), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::FileSearchNavigateDown),
    );
    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Tab), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::FileSearchSelectCurrent),
    );
    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Escape), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::FileSearchInputChanged(value) if value.is_empty()),
    );
}

#[test]
fn file_search_key_bindings_delegate_regular_text_to_editor() {
    let mut app = editor_state();
    app.show_file_search = true;

    let inserted = binding_from_key_press(
        &app,
        key_press_with_text(keyboard::Key::Character("x".into()), keyboard::Modifiers::NONE, "x"),
    );
    assert!(matches!(inserted, Some(Binding::Insert('x'))));

    #[cfg(not(target_arch = "wasm32"))]
    {
        let modified_enter = binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Enter), keyboard::Modifiers::SHIFT),
        );
        assert!(matches!(modified_enter, Some(Binding::Enter)));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_enter_selects_file_search_only_without_modifiers() {
    let mut app = editor_state();
    app.show_file_search = true;

    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Enter), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::FileSearchSelectCurrent),
    );

    let shifted = binding_from_key_press(
        &app,
        key_press(named_key(keyboard::key::Named::Enter), keyboard::Modifiers::SHIFT),
    );
    assert!(matches!(shifted, Some(Binding::Enter)));
}

#[test]
fn regular_key_bindings_capture_paste_and_send_shortcuts() {
    let app = editor_state();

    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(keyboard::Key::Character("v".into()), keyboard::Modifiers::COMMAND),
        ),
        |message| matches!(message, Message::PasteIntoInput),
    );

    assert_custom_chat(
        binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Enter), keyboard::Modifiers::NONE),
        ),
        |message| matches!(message, Message::SendPressed),
    );

    let alt_paste = binding_from_key_press(
        &app,
        key_press(
            keyboard::Key::Character("v".into()),
            keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT,
        ),
    );
    assert!(!matches!(alt_paste, Some(Binding::Custom(_))));
}

#[test]
fn regular_paste_binding_accepts_control_uppercase_and_shift_but_rejects_alt() {
    let app = editor_state();

    for modifiers in
        [keyboard::Modifiers::CTRL, keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT]
    {
        assert_custom_chat(
            binding_from_key_press(
                &app,
                key_press(keyboard::Key::Character("V".into()), modifiers),
            ),
            |message| matches!(message, Message::PasteIntoInput),
        );
    }

    let alt_control = binding_from_key_press(
        &app,
        key_press(
            keyboard::Key::Character("V".into()),
            keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT,
        ),
    );
    assert!(!matches!(alt_control, Some(Binding::Custom(_))));
}

#[test]
fn regular_key_bindings_delegate_shift_enter_and_navigation_to_editor() {
    let app = editor_state();

    let shifted_enter = binding_from_key_press(
        &app,
        key_press(named_key(keyboard::key::Named::Enter), keyboard::Modifiers::SHIFT),
    );
    assert!(matches!(shifted_enter, Some(Binding::Enter)));

    let arrow_down = binding_from_key_press(
        &app,
        key_press(named_key(keyboard::key::Named::ArrowDown), keyboard::Modifiers::NONE),
    );
    assert!(matches!(arrow_down, Some(Binding::Move(_))));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_enter_with_each_non_shift_modifier_delegates_to_editor() {
    let app = editor_state();

    for modifiers in
        [keyboard::Modifiers::CTRL, keyboard::Modifiers::ALT, keyboard::Modifiers::COMMAND]
    {
        let binding = binding_from_key_press(
            &app,
            key_press(named_key(keyboard::key::Named::Enter), modifiers),
        );

        assert!(matches!(binding, Some(Binding::Enter)), "modifiers: {modifiers:?}");
    }
}

fn editor_state() -> super::input_editor::EditorState {
    super::input_editor::EditorState {
        show_slash_palette: false,
        show_file_search: false,
        input_editor_id: iced::widget::Id::unique(),
        i18n: desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        placeholder: "随便问点什么...",
        context_menu_position: None,
        context_menu_open: false,
    }
}
fn build_editor<'a>(
    state: &super::input_editor::EditorState,
    content: &'a Content,
) -> iced::Element<'a, Message> {
    build_input_editor(state.clone(), content, iced::widget::text_editor::default, false)
}

fn tagged_draft(prefix: &str, label: &str, suffix: &str) -> session_ui_types::CollaborationDraft {
    use session_ui_types::{CollaborationDraft, CollaborationDraftSnapshot};
    let end = prefix.len() + label.len();
    CollaborationDraft::restore(CollaborationDraftSnapshot {
        body: format!("{prefix}{label}{suffix}"),
        mentions: serde_json::from_value(serde_json::json!([{
            "key": "reviewer", "label": label, "start": prefix.len(), "end": end
        }]))
        .unwrap(),
        selection: end..end,
        workbench: Default::default(),
        unresolved: vec![],
    })
    .unwrap()
}

#[test]
fn collab_14_multiline_backspace_undo_and_plain_paste() {
    use super::input_editor::{AgentEdit, agent_tags::sync_content};
    use iced::widget::text_editor::{Action, Edit};
    let mut draft = tagged_draft("让\n审", "@Neon", "完成");
    let mut content = Content::new();
    sync_content(&draft, &mut content);
    assert_eq!(content.cursor().position.column, 8);
    AgentEdit::Action(Action::Edit(Edit::Backspace)).apply(&mut draft, &mut content).unwrap();
    assert_eq!(content.text(), "让\n审完成");
    assert_eq!(content.cursor().position.line, 1);
    assert_eq!(content.cursor().position.column, 3);
    assert!(draft.mentions().is_empty());
    AgentEdit::Undo.apply(&mut draft, &mut content).unwrap();
    assert_eq!(draft.mentions()[0].start, 7);
    AgentEdit::Select(7..12).apply(&mut draft, &mut content).unwrap();
    assert_eq!(content.selection().as_deref(), Some("@Neon"));
    AgentEdit::Action(Action::Edit(Edit::Paste(std::sync::Arc::new("@Neon".into()))))
        .apply(&mut draft, &mut content)
        .unwrap();
    assert!(draft.mentions().is_empty());
    assert_eq!(content.text(), "让\n审@Neon完成");
    AgentEdit::Undo.apply(&mut draft, &mut content).unwrap();
    assert_eq!(draft.mentions()[0].key, "reviewer");
    AgentEdit::Redo.apply(&mut draft, &mut content).unwrap();
    assert!(draft.mentions().is_empty());
}

#[test]
fn collab_14_arrows_selection_and_forward_delete_cross_whole_tag() {
    use super::input_editor::{AgentEdit, agent_tags::sync_content};
    use iced::widget::text_editor::{Action, Edit, Motion};
    let mut draft = tagged_draft("", "@审查", "\n🙂");
    let mut content = Content::new();
    sync_content(&draft, &mut content);
    for (action, expected) in [
        (Action::Move(Motion::Left), 0),
        (Action::Select(Motion::Right), 7),
        (Action::Select(Motion::Left), 0),
        (Action::Edit(Edit::Delete), 0),
    ] {
        AgentEdit::Action(action).apply(&mut draft, &mut content).unwrap();
        assert_eq!(content.cursor().position.column, expected);
    }
    assert_eq!(content.text(), "\n🙂");
    assert!(draft.mentions().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_14_wrapped_hit_regions_follow_iced_layout_and_resize() {
    use super::input_editor::agent_tags::{hit, measure};
    use iced::advanced::renderer::Headless;
    use iced::{Font, Pixels, Point};
    let _renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    let label = "@Astra审查LongNameLongNameLongName";
    let draft = tagged_draft("中\n", label, " tail");
    let wide = measure(&draft, 900.0, Font::DEFAULT);
    let narrow = measure(&draft, 86.0, Font::DEFAULT);
    assert_eq!(wide[0].parts.len(), 1);
    assert!(narrow[0].parts.len() > 1);
    assert_eq!(narrow[0].icon.y, 26.0);
    for tags in [&wide, &narrow] {
        assert_eq!(hit(tags, Point::new(1.0, 1.0)), None);
        assert_eq!(hit(tags, tags[0].icon.center()), Some(4..4 + label.len()));
        for (line, part) in tags[0].parts.iter().enumerate() {
            assert_eq!(part.y, 26.0 * (line + 1) as f32);
            assert_eq!(hit(tags, part.center()), Some(4..4 + label.len()));
            assert_eq!(hit(tags, Point::new(part.x + part.width, part.center_y())), None);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn collab_14_click_places_caret_and_ime_commit_bypasses_candidates() {
    use super::input_editor::{AgentEdit, AgentEditorEvent, build_input_editor_with_agents};
    use iced::advanced::{clipboard, input_method, renderer::Headless};
    use iced::{Event, Font, Pixels, Point, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    let mut draft = tagged_draft("", "@Astra", " 后文");
    let mut content = Content::with_text(draft.body());
    let mut app = editor_state();
    app.show_file_search = true;
    let view =
        build_input_editor_with_agents(app, &content, iced::widget::text_editor::default, &draft);
    let mut ui = UserInterface::build(view, Size::new(480.0, 340.0), Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    let events = [
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Event::InputMethod(input_method::Event::Preedit("shen".into(), None)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: named_key(keyboard::key::Named::Enter),
            modified_key: named_key(keyboard::key::Named::Enter),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        }),
        Event::InputMethod(input_method::Event::Commit("审".into())),
    ];
    ui.update(
        &events,
        mouse::Cursor::Available(Point::new(20.0, 24.0)),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    drop(ui);
    let [AgentEditorEvent::Edit(place @ AgentEdit::InlineCursor { .. }), AgentEditorEvent::Edit(commit)] =
        messages.as_slice()
    else {
        panic!("unexpected editor events {messages:?}");
    };
    place.clone().apply(&mut draft, &mut content).unwrap();
    assert_eq!(draft.selection_chars(), 6..6);
    assert!(content.selection().is_none());
    commit.clone().apply(&mut draft, &mut content).unwrap();
    assert_eq!(content.text(), "@Astra审 后文");
    assert_eq!(draft.mentions()[0].key, "reviewer");
}
