use super::search_panel::view;
use crate::app::App;

fn session(id: &str, title: &str, directory: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: id.to_string(),
        project_id: "project-1".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_string(),
        version: "0.0.0".to_string(),
        time: session_info::TimeInfo { created: 0, updated: 0, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn search_view_content_len(app: &App) -> usize {
    let search_view = view(app);
    search_view.as_widget().children().first().map_or(0, |content| content.children.len())
}

#[test]
fn view_groups_file_project_and_session_matches() {
    let mut app = App::new().0;
    app.search.search_text = "needle".to_string();
    app.navigation_tabs.project_path = Some("/repo".to_string());
    app.set_file_index("/repo", vec!["src/needle.rs".to_string()]);
    app.workspace_state.recent_projects = vec!["/workspace/needle-project".to_string()];
    app.session_state.sessions = vec![session("session-1", "Needle session", "/workspace/demo")];
    app.refresh_search_panel_results_cache();

    let project_recomputes = app.search.results_cache.project_recompute_count();
    let session_recomputes = app.search.results_cache.session_recompute_count();
    assert_eq!(search_view_content_len(&app), 6);
    assert_eq!(search_view_content_len(&app), 6);
    assert_eq!(app.search.results_cache.project_recompute_count(), project_recomputes);
    assert_eq!(app.search.results_cache.session_recompute_count(), session_recomputes);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn search_overlay_captures_arrows_and_isolates_focused_editor() {
    use iced::advanced::{clipboard, renderer::Headless, widget::operation};
    use iced::keyboard::{self, Key, key::Named};
    use iced::widget::{Id, text_editor};
    use iced::{Event, Font, Length, Pixels, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    use super::search_panel::{input_id, with_overlay};
    use crate::app::{Message, message::SearchMessage};

    let mut renderer = Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut app = App::new().0;
    let editor_id = Id::unique();
    let content = text_editor::Content::with_text("first\nsecond");
    let editor = || {
        text_editor(&content)
            .id(editor_id.clone())
            .height(Length::Fill)
            .on_action(|_| Message::None)
            .into()
    };
    let key = |named| {
        let key = Key::Named(named);
        Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };
    let send = |ui: &mut UserInterface<'_, Message, iced::Theme, Renderer>,
                renderer: &mut Renderer,
                events: &[Event]| {
        let mut messages = Vec::new();
        let _ = ui.update(
            events,
            mouse::Cursor::Unavailable,
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    };
    let size = Size::new(900.0, 600.0);
    let mut ui =
        UserInterface::build(with_overlay(&app, editor()), size, Default::default(), &mut renderer);
    ui.operate(&renderer, &mut operation::focusable::focus(editor_id.clone()));
    assert!(matches!(
        send(&mut ui, &mut renderer, &[key(Named::PageDown)]).as_slice(),
        [Message::None]
    ));

    let cache = ui.into_cache();
    let _ = app.update(Message::Search(SearchMessage::Open));
    let mut ui = UserInterface::build(with_overlay(&app, editor()), size, cache, &mut renderer);
    ui.operate(&renderer, &mut operation::focusable::focus(input_id()));
    assert!(matches!(
        send(
            &mut ui,
            &mut renderer,
            &[key(Named::PageDown), key(Named::ArrowDown), key(Named::ArrowUp)],
        )
        .as_slice(),
        [
            Message::Search(SearchMessage::Navigate { down: true }),
            Message::Search(SearchMessage::Navigate { down: false })
        ]
    ));

    let cache = ui.into_cache();
    let _ = app.update(Message::Search(SearchMessage::Toggle(false)));
    let mut ui = UserInterface::build(with_overlay(&app, editor()), size, cache, &mut renderer);
    assert!(matches!(
        send(&mut ui, &mut renderer, &[key(Named::PageDown)]).as_slice(),
        [Message::None]
    ));
}
