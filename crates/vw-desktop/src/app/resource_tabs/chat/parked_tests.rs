use super::*;
use crate::app::message::{ViewMessage, view::panel::tabs};
use crate::app::resource_tabs::{active_promoted, update};
use iced::widget::pane_grid::Direction;
use iced::widget::text_editor::Content;
use session_ui_types::ChatRole;

#[test]
fn missing_parked_runtime_never_borrows_the_live_editor() {
    let mut app = App::new().0;
    let _ = app.navigation_tabs.begin_project("/one");
    app.session_state.input_editor = Content::with_text("live text");
    app.current_session_runtime_mut().input_editor = Content::with_text("live draft");
    app.session_state.files = vec!["private.txt".into()];
    app.session_state.input_popovers.scene = ComposerScene::Design;
    let tab = super::super::State::default();
    for pane in [composer(&app, Some("/one"), Some(&tab)), composer(&app, Some("/two"), None)] {
        assert_eq!(pane.phase, PanelPhase::Empty);
        assert_eq!(pane.scene, ComposerScene::Office);
        assert!(pane.editor(&app).text().is_empty());
        assert!(pane.files(&app).is_empty());
    }
}

#[test]
fn split_starters_and_attachments_follow_their_own_drafts() {
    let mut app = App::new().0;
    let _ = app.navigation_tabs.begin_project("/workspace");
    app.navigation_tabs.screen = crate::app::Screen::Project;
    let project = app.navigation_tabs.active_tab_id.clone().unwrap();
    app.current_session_runtime_mut().input_editor = Content::with_text("project draft");
    app.session_state.files = vec!["project.txt".into()];
    app.session_state.input_popovers.scene = ComposerScene::Design;
    app.session_state.input_popovers.category = Some(1);
    let _ = update(&mut app, Event::SplitMain(project.clone(), Direction::Down));
    let id = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenChat(id));
    let chat = app.navigation_tabs.active_tab_id.clone().unwrap();
    assert_eq!(app.session_state.input_popovers.scene, ComposerScene::Office);
    assert!(app.session_state.input_popovers.category.is_none());
    assert!(app.current_session_runtime().input_editor.text().is_empty());
    assert!(app.session_state.files.is_empty());

    app.current_session_runtime_mut().input_editor = Content::with_text("chat draft");
    app.session_state.files = vec!["chat.txt".into()];
    app.session_state.input_popovers.scene = ComposerScene::Development;
    app.session_state.input_popovers.category = Some(2);
    app.session_state.input_popovers.recommended_prompt = true;
    app.input_suggestions.show_slash_palette = true;
    app.session_state.input_context_menu.open(10.0, 10.0);
    app.popover_visibility.model = true;
    let upper = composer(&app, Some("/workspace"), None);
    assert_eq!(upper.editor(&app).text(), "project draft");
    assert_eq!(upper.files(&app), ["project.txt"]);
    assert_eq!((upper.scene, upper.category), (ComposerScene::Design, Some(1)));

    for (tab, scene, category, draft, file) in [
        (project, ComposerScene::Design, 1, "project draft", "project.txt"),
        (chat, ComposerScene::Development, 2, "chat draft", "chat.txt"),
    ] {
        let _ = tabs::update(&mut app, ViewMessage::TabSelected(tab));
        let active = ComposerPane::active(&app);
        assert_eq!((active.scene, active.category), (scene, Some(category)));
        assert_eq!(active.editor(&app).text(), draft);
        assert_eq!(active.files(&app), [file]);
        assert!(!app.session_state.input_popovers.recommended_prompt);
        assert!(!app.input_suggestions.show_slash_palette);
        assert!(!app.session_state.input_context_menu.open);
        assert!(!app.popover_visibility.model);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn split_chat_keeps_both_editors_when_focus_changes() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::{Operation, Tree, operation};
    use iced::advanced::{Layout, layout};
    use iced::{Font, Pixels, Rectangle, Size};

    #[derive(Default)]
    struct Editors(Vec<(Id, Rectangle)>);
    impl Operation for Editors {
        fn focusable(
            &mut self,
            id: Option<&Id>,
            bounds: Rectangle,
            _: &mut dyn operation::Focusable,
        ) {
            if let Some(id) = id
                && bounds.width > 300.0
            {
                self.0.push((id.clone(), bounds));
            }
        }
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self);
        }
    }

    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let editor = |mut view: Element<'_, Message>| {
        let mut tree = Tree::new(view.as_widget());
        let limits = layout::Limits::new(Size::ZERO, Size::new(840.0, 460.0));
        let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let mut editors = Editors::default();
        view.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut editors);
        assert_eq!(editors.0.len(), 1);
        editors.0.pop().unwrap()
    };
    let mut app = App::new().0;
    let _ = app.navigation_tabs.begin_project("/workspace");
    app.navigation_tabs.screen = crate::app::Screen::Project;
    let project = app.navigation_tabs.active_tab_id.clone().unwrap();
    app.current_session_runtime_mut().input_editor = Content::with_text("project draft");
    let _ = update(&mut app, Event::SplitMain(project.clone(), Direction::Down));
    let id = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenChat(id));
    let live = app.session_state.input_editor_id.clone();
    let (upper, upper_bounds) = editor(project_view(&app, "/workspace"));
    let (lower, lower_bounds) = editor(crate::app::resource_tabs::view(&app, id));
    assert_ne!(upper, live);
    assert_eq!(lower, live);
    let _ = tabs::update(&mut app, ViewMessage::TabSelected(project));
    let (upper, restored_upper) = editor(crate::app::views::project::chat_tab(&app));
    let (lower, restored_lower) = editor(crate::app::resource_tabs::view(&app, id));
    assert_eq!(upper, live);
    assert_ne!(lower, live);
    assert_eq!(upper_bounds, restored_upper);
    assert_eq!(lower_bounds, restored_lower);
}

#[test]
fn late_history_cannot_replace_a_stream_or_the_focused_conversation() {
    let mut app = App::new().0;
    let _ = app.navigation_tabs.begin_project("/workspace");
    app.navigation_tabs.screen = crate::app::Screen::Project;
    let _ = update(&mut app, Event::NewMain);
    let chat = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenChat(chat));
    app.session_state.active_session_id = Some("first".into());
    let source = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Event::SplitMain(source, Direction::Right));
    let current = active_promoted(&app).unwrap();
    let _ = update(&mut app, Event::OpenChat(current));
    app.session_state.active_session_id = Some("second".into());
    let _ = sync(&mut app);
    let request = app.main_tabs.parked_chats["first"].scroll.clone();
    let messages = vec![ChatMessage {
        role: ChatRole::Assistant,
        content: "partial answer".into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }];
    app.store_session_chat_snapshot("first".into(), messages.into(), vec![None]);
    let _ = sync(&mut app);
    let _ = loaded(&mut app, PreviewLoaded { session: "first".into(), request, transcript: None });

    let preview = &app.main_tabs.parked_chats["first"];
    assert!(!preview.pending);
    assert!(!preview.transcript.as_ref().unwrap().is_empty());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("second"));
    assert!(app.chat_view.chat.is_empty());
}
