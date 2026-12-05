//! 文件搜索领域绘制及排序夹具。
use crate::input_panel::file_search::{self, FileSearchEntry};
use iced::Length;
#[derive(Default)]
struct Fixture {
    project: Option<String>,
    file_search_query: String,
    file_search_selected_index: usize,
    files: Vec<String>,
}
impl Fixture {
    fn set_file_index(&mut self, _: &str, files: Vec<String>) {
        self.files = files;
    }
}
fn overlay(app: &Fixture) -> iced::Element<'static, crate::input_panel::slice_message::Message> {
    let ranked =
        desktop_session::message::chat::input::file_search::build_ranked_file_search_entries(
            &app.files,
            &app.file_search_query,
        );
    let entries = ranked
        .iter()
        .map(|e| FileSearchEntry { path: &e.path, is_dir: e.is_dir })
        .collect::<Vec<_>>();
    file_search::file_search_overlay(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        Some(&entries),
        &app.file_search_query,
        app.project.as_deref(),
        app.file_search_selected_index,
        iced::widget::Id::new("search-fixture"),
    )
}
fn file_search_list_len(app: &Fixture) -> usize {
    let overlay = overlay(app);
    let root_children = overlay.as_widget().children();
    root_children
        .get(1)
        .and_then(|scrollable| scrollable.children.first())
        .expect("overlay should contain the result list")
        .children
        .len()
}

#[test]
fn file_search_overlay_empty_results_render_one_empty_state_row() {
    let app = Fixture {
        file_search_query: "missing".to_string(),
        ..Default::default()
    };

    let overlay = overlay(&app);

    assert_eq!(overlay.as_widget().size().width, Length::Fixed(320.0));
    assert_eq!(file_search_list_len(&app), 1);
}

#[test]
fn file_search_overlay_non_empty_results_render_each_ranked_entry() {
    let mut app = Fixture {
        project: Some("/repo".to_string()),
        file_search_query: "main".to_string(),
        file_search_selected_index: 1,
        ..Default::default()
    };
    app.set_file_index(
        "/repo",
        vec![
            "/repo/src/main.rs".to_string(),
            "/repo/src/bin/tool.rs".to_string(),
            "/other/main.txt".to_string(),
        ],
    );

    let overlay = overlay(&app);

    assert_eq!(overlay.as_widget().size().width, Length::Fixed(320.0));
    assert_eq!(file_search_list_len(&app), 2);
}

#[test]
fn file_search_overlay_includes_matching_parent_directory_rows() {
    let mut app = Fixture {
        project: Some("/repo".to_string()),
        file_search_query: "src".to_string(),
        ..Default::default()
    };
    app.set_file_index("/repo", vec!["/repo/src/main.rs".to_string()]);

    assert_eq!(file_search_list_len(&app), 2);
}

#[test]
fn file_search_overlay_limits_large_result_sets_to_twenty_rows() {
    let mut app = Fixture {
        project: Some("/repo".to_string()),
        file_search_query: "file".to_string(),
        ..Default::default()
    };
    app.set_file_index("/repo", (0..30).map(|i| format!("src/file_{i}.rs")).collect());

    let overlay = overlay(&app);

    assert_eq!(overlay.as_widget().size().width, Length::Fixed(320.0));
    assert_eq!(file_search_list_len(&app), 20);
}

#[tokio::test]
async fn typing_file_query_keeps_editor_focused_when_reference_card_changes() {
    use super::ui_driver;
    use crate::input_panel::{
        file_references, input_editor, layout, slice_message::Message, suggestions,
    };
    use iced::advanced::widget::operation::focusable;
    use iced::keyboard::{Key, key::Named};
    use iced::widget::{Id, Space, text_editor};
    use iced::{Point, Size};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer = ui_driver::renderer().await;
    let mut cache = Cache::new();
    let mut editor = text_editor::Content::new();
    let mut state = suggestions::State::default();
    let id = Id::unique();
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);

    for (key, text, expected) in [
        (Key::Character("@".into()), Some("@"), "@"),
        (Key::Character("s".into()), Some("s"), "@s"),
        (Key::Character("r".into()), Some("r"), "@sr"),
        (Key::Named(Named::Backspace), None, "@s"),
        (Key::Named(Named::Backspace), None, "@"),
        (Key::Character("x".into()), Some("x"), "@x"),
    ] {
        let mentions = file_references::extract_file_mentions(&editor.text());
        let view = layout::content(layout::Content {
            attachment_strip: None,
            file_refs: (!mentions.is_empty())
                .then(|| file_references::render_file_references(i18n, &mentions, None)),
            task_mode_form: None,
            input: input_editor::build_input_editor(
                input_editor::EditorState {
                    show_file_search: state.show_file_search,
                    show_slash_palette: false,
                    input_editor_id: id.clone(),
                    i18n,
                    placeholder: "",
                    context_menu_position: None,
                    context_menu_open: false,
                },
                &editor,
                text_editor::default,
                false,
            ),
            bottom_bar: Space::new().into(),
            context_card: None,
            todo_panel: None,
            queue_panel: None,
        });
        let mut ui = UserInterface::build(view, Size::new(640.0, 480.0), cache, &mut renderer);
        if editor.is_empty() {
            ui.operate(&renderer, &mut focusable::focus(id.clone()));
        }
        let messages = ui_driver::key(&mut ui, &mut renderer, Point::ORIGIN, key, text);
        cache = ui.into_cache();

        let [Message::InputEditorAction(action)] = messages.as_slice() else {
            panic!("expected the editor to receive the key for {expected:?}, got {messages:?}");
        };
        state.editor_action(&mut editor, action.clone(), true, false);
        assert_eq!(editor.text(), expected);
        assert!(state.show_file_search);
        assert_eq!(state.file_search_query, &expected[1..]);
    }
}
