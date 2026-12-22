use super::ViewState;
use crate::inline_rename::{INPUT_ID, view};
use crate::{Message, ProjectMessage};
use iced::advanced::{clipboard, renderer, widget::operation};
use iced::{Event, Size, Theme, keyboard, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

#[tokio::test]
async fn inline_editor_renders_chinese_and_submits_without_row_actions() {
    let mut renderer = super::renderer().await;
    let app = ViewState {
        file_tree_rename_value: "原始视频.mov—用于检查中文与超长名称的原位编辑".into(),
        ..ViewState::default()
    };
    for theme in [Theme::Light, Theme::Dark] {
        for directory in [false, true] {
            let mut ui = UserInterface::build(
                view(app.inputs(), 2, directory, true),
                Size::new(320.0, 120.0),
                Cache::new(),
                &mut renderer,
            );
            ui.operate(&renderer, &mut operation::focusable::focus(INPUT_ID.into()));
            ui.operate(&renderer, &mut operation::text_input::select_range(INPUT_ID.into(), 0, 5));
            ui.draw(
                &mut renderer,
                &theme,
                &renderer::Style { text_color: theme.palette().text },
                mouse::Cursor::Unavailable,
            );
            let event = Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Enter),
                modified_key: keyboard::Key::Named(keyboard::key::Named::Enter),
                physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::NONE,
                text: None,
                repeat: false,
            });
            let mut messages = Vec::new();
            let _ = ui.update(
                &[event],
                mouse::Cursor::Unavailable,
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            assert!(matches!(
                messages.as_slice(),
                [Message::Project(ProjectMessage::FileTreeRenameSave)]
            ));
        }
    }
}

#[tokio::test]
async fn inline_editor_preserves_tree_row_alignment() {
    use super::tree_list::{build_changes_list, build_file_tree_list};
    use super::tree_list_tests::{RowScene, alignment_app};
    let mut renderer = super::renderer().await;
    for theme in [Theme::Light, Theme::Dark] {
        for changes in [false, true] {
            for (path, name) in [
                ("sp6", "sp6"),
                ("sp6/原始视频.mov", "原始视频.mov"),
                ("sp7/.shiju/配置.json", "配置.json"),
            ] {
                let mut app = alignment_app();
                let build = if changes { build_changes_list } else { build_file_tree_list };
                let original = RowScene::new(build(app.inputs()), &mut renderer, &theme);
                let icon = original.icon(name).clone();
                let label = original.label(name);
                drop(original);
                app.file_tree_rename_path = Some(format!("/tree-fixture/{path}"));
                app.file_tree_rename_value = name.into();
                let renamed = RowScene::new(build(app.inputs()), &mut renderer, &theme);
                assert_eq!(renamed.inputs.len(), 1);
                let input = renamed.inputs[0];
                let rename_icon = renamed
                    .icons
                    .iter()
                    .find(|(_, bounds)| (bounds.center_y() - input.center_y()).abs() < 1.0)
                    .expect("rename icon");
                assert_eq!(rename_icon.0, icon.0);
                assert_eq!(rename_icon.1.x, icon.1.x);
                assert_eq!(input.x, label.x, "input frame occupies the name slot");
                let depth = path.matches('/').count() + usize::from(!changes);
                assert_eq!(input.x, 25.0 + depth as f32 * 20.0);
            }
        }
    }
}

#[tokio::test]
async fn inline_editor_keeps_original_tree_height() {
    use super::tree_list::build_file_tree_list;
    use iced::advanced::{layout, widget::Tree};
    let mut renderer = super::renderer().await;
    let mut app = ViewState {
        project_path: Some("/tree".into()),
        file_index: vec!["/tree/中文.md".into()],
        ..ViewState::default()
    };
    let limits = layout::Limits::new(Size::ZERO, Size::new(320.0, 500.0));
    let original = {
        let mut element = build_file_tree_list(app.inputs());
        let mut tree = Tree::new(&element);
        element.as_widget_mut().layout(&mut tree, &renderer, &limits).size()
    };
    app.file_tree_rename_path = Some("/tree/中文.md".into());
    app.file_tree_rename_value = "中文.md".into();
    let mut element = build_file_tree_list(app.inputs());
    let mut tree = Tree::new(&element);
    let renamed = element.as_widget_mut().layout(&mut tree, &renderer, &limits).size();
    assert_eq!(original.height, renamed.height);
    for theme in [Theme::Light, Theme::Dark] {
        let mut ui = UserInterface::build(
            build_file_tree_list(app.inputs()),
            Size::new(320.0, 500.0),
            Cache::new(),
            &mut renderer,
        );
        ui.draw(
            &mut renderer,
            &theme,
            &renderer::Style { text_color: theme.palette().text },
            mouse::Cursor::Unavailable,
        );
    }
}

#[tokio::test]
async fn tree_gutter_remains_continuous_through_inline_rename() {
    use super::tree_list::{build_changes_list, build_file_tree_list};
    use super::tree_list_tests::{RowScene, alignment_app};
    let mut renderer = super::renderer().await;
    for theme in [Theme::Light, Theme::Dark] {
        for changes in [false, true] {
            for (path, name) in [("sp7/.shiju", ".shiju"), ("sp7/.shiju/配置.json", "配置.json")]
            {
                let mut app = alignment_app();
                app.file_tree_rename_path = Some(format!("/tree-fixture/{path}"));
                app.file_tree_rename_value = name.into();
                let build = if changes { build_changes_list } else { build_file_tree_list };
                let scene = RowScene::new(build(app.inputs()), &mut renderer, &theme);
                let input = scene.inputs[0];
                let lines = scene
                    .quads
                    .iter()
                    .filter(|(quad, _)| {
                        quad.bounds.width == 1.0
                            && quad.bounds.y <= input.y
                            && (quad.bounds.y + quad.bounds.height) >= (input.y + input.height)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(lines.len(), path.matches('/').count() + usize::from(!changes));
                for (quad, _) in lines {
                    assert!(quad.bounds.y < input.y);
                    assert!((quad.bounds.y + quad.bounds.height) > (input.y + input.height));
                    if name == ".shiju" {
                        assert!(scene.quads.iter().any(|(next, _)| next.bounds.width == 1.0
                            && next.bounds.x == quad.bounds.x
                            && (next.bounds.y - (quad.bounds.y + quad.bounds.height)).abs()
                                < 0.01));
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn rename_context_menu_edits_only_the_draft_without_row_actions() {
    #[derive(Default)]
    struct Clipboard(Option<String>);

    impl iced::advanced::Clipboard for Clipboard {
        fn read(&self, _: clipboard::Kind) -> Option<String> {
            self.0.clone()
        }

        fn write(&mut self, kind: clipboard::Kind, text: String) {
            assert_eq!(kind, clipboard::Kind::Standard);
            self.0 = Some(text);
        }
    }

    let mut renderer = super::renderer().await;
    let app =
        ViewState { file_tree_rename_value: "原始视频.mov".into(), ..ViewState::default() };
    const COPY: f32 = 29.0;
    const CUT: f32 = COPY + 26.0;
    const PASTE: f32 = CUT + 26.0;
    const SELECT_ALL: f32 = PASTE + 26.0;
    for directory in [false, true] {
        for (start, end, actions, expected_clipboard, expected_change) in [
            (2, 4, &[COPY][..], "视频", None),
            (2, 4, &[CUT][..], "视频", Some("原始.mov")),
            (4, 2, &[PASTE][..], "新\n", Some("原始新.mov")),
            (2, 2, &[PASTE][..], "新\n", Some("原始新视频.mov")),
            (2, 2, &[SELECT_ALL, COPY][..], "原始视频.mov", None),
        ] {
            let mut ui = UserInterface::build(
                view(app.inputs(), 0, directory, false),
                Size::new(320.0, 200.0),
                Cache::new(),
                &mut renderer,
            );
            ui.operate(&renderer, &mut operation::focusable::focus(INPUT_ID.into()));
            ui.operate(
                &renderer,
                &mut operation::text_input::select_range(INPUT_ID.into(), start, end),
            );
            let mut clipboard = Clipboard(Some("新\n".into()));
            let mut messages = Vec::new();
            for &action_y in actions {
                for (event, x, y) in [
                    (mouse::Event::ButtonPressed(mouse::Button::Right), 55.0, 10.0),
                    (mouse::Event::ButtonReleased(mouse::Button::Right), 55.0, 10.0),
                    (mouse::Event::ButtonPressed(mouse::Button::Left), 75.0, action_y),
                    (mouse::Event::ButtonReleased(mouse::Button::Left), 75.0, action_y),
                ] {
                    let _ = ui.update(
                        &[Event::Mouse(event)],
                        mouse::Cursor::Available(iced::Point::new(x, y)),
                        &mut renderer,
                        &mut clipboard,
                        &mut messages,
                    );
                }
            }
            assert_eq!(clipboard.0.as_deref(), Some(expected_clipboard));
            match messages.as_slice() {
                [] => assert_eq!(expected_change, None),
                [Message::Project(ProjectMessage::FileTreeRenameChanged(value))] => {
                    assert_eq!(Some(value.as_str()), expected_change);
                }
                _ => panic!("unexpected file tree action"),
            }
        }
    }
}

#[tokio::test]
async fn rename_submits_once_on_outside_press_and_leaves_click_available() {
    let mut renderer = super::renderer().await;
    let app = ViewState { file_tree_rename_value: "新名称.txt".into(), ..ViewState::default() };
    for directory in [false, true] {
        for button in [mouse::Button::Left, mouse::Button::Right] {
            let mut ui = UserInterface::build(
                view(app.inputs(), 0, directory, false),
                Size::new(320.0, 120.0),
                Cache::new(),
                &mut renderer,
            );
            ui.operate(&renderer, &mut operation::focusable::focus(INPUT_ID.into()));
            let mut messages = Vec::new();
            let _ = ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
                mouse::Cursor::Available(iced::Point::new(55.0, 10.0)),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            assert!(messages.is_empty());
            let (_, statuses) = ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(button)),
                    Event::Mouse(mouse::Event::ButtonReleased(button)),
                    Event::Mouse(mouse::Event::ButtonPressed(button)),
                ],
                mouse::Cursor::Available(iced::Point::new(55.0, 80.0)),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            assert_eq!(statuses[0], iced::event::Status::Ignored);
            assert!(matches!(
                messages.as_slice(),
                [Message::Project(ProjectMessage::FileTreeRenameSave)]
            ));
        }
    }
}
