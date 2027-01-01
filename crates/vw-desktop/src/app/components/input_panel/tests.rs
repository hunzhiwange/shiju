use super::{
    ComposerPane,
    ManualContextItem, selected_context_tags, session_tool_tab_buttons, view,
};
use crate::app::state::{
    AcpHistoryReplayMode, ChatSendBehavior, SkillsCatalogItem, SkillsCatalogKind,
};
use crate::app::{Message, QueueItem, TodoPanelPlacement, message};
#[cfg(not(target_arch = "wasm32"))]
use iced::advanced::renderer::Headless;
#[cfg(not(target_arch = "wasm32"))]
use iced::advanced::{Layout, layout, widget::Tree};
use iced::{Element, Length, Theme};
#[cfg(not(target_arch = "wasm32"))]
use iced::{Font, Pixels, Size};
use todo_types::Todo;

fn catalog_skill(id: &str, title: &str) -> SkillsCatalogItem {
    SkillsCatalogItem {
        id: id.to_string(),
        title: title.to_string(),
        description: String::new(),
        kind: SkillsCatalogKind::Personal,
        resource_count: 0,
        installed: true,
        enabled: true,
        source: "workspace".to_string(),
        source_path: None,
    }
}

fn queue_item(query: &str) -> QueueItem {
    QueueItem {
        collaboration: None,
        knowledge: None,
        media_model: None,
        created_ms: 0,
        query: query.to_string(),
        attachments: Vec::new(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: AcpHistoryReplayMode::Discard,
        acp_recent_count: 3,
        full_access_enabled: false,
        send_behavior: ChatSendBehavior::Queue,
        request_history_override: None,
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
    }
}

fn todo(id: &str, status: &str, content: &str) -> Todo {
    Todo {
        id: id.to_string(),
        status: status.to_string(),
        content: content.to_string(),
        priority: "medium".to_string(),
    }
}



#[test]
fn optional_selector_buttons_reflect_app_state() {
    let mut app = crate::app::App::new().0;
    app.current_session_runtime_mut().acp_agent = None;
    assert!(session_tool_tab_buttons(&app, app.current_session_runtime_ref().unwrap(), false).1.is_some());
    assert!(super::reasoning_selector::session_reasoning(&app, &app.session_state.model).is_none());
    app.current_session_runtime_mut().tool_selector.toggle_manual_tool("read");
    assert!(!selected_context_tags(&app, ComposerPane::active(&app)).is_empty());

    for backend in ["claude-code", "codex"] {
        app.current_session_runtime_mut().acp_agent = Some(backend.into());
        assert!(session_tool_tab_buttons(&app, app.current_session_runtime_ref().unwrap(), false).1.is_none());
        assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn attachment_icon_reverses_without_resetting_when_the_menu_closes() {
    use iced::advanced::{Shell, clipboard, widget::tree::Tag};
    use iced::animation::Animation;
    use iced::time::{Duration, Instant};
    use iced::{Event, Rectangle, mouse, window};
    use std::f32::consts::FRAC_PI_4;

    fn animation(tree: &Tree) -> Option<&Animation<bool>> {
        if tree.tag == Tag::of::<Animation<bool>>() {
            Some(tree.state.downcast_ref())
        } else {
            tree.children.iter().find_map(animation)
        }
    }

    let mut app = crate::app::App::new().0;
    let renderer = <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("renderer");
    let mut tree = Tree::empty();
    let size = Size::new(320.0, 240.0);
    let mut frame = |expanded, now| {
        app.popover_visibility.file = expanded;
        let mut widget = super::attachment::attachment_button(
            &app, false, &app.session_state.files, app.popover_visibility.file,
        );
        tree.diff(widget.as_widget());
        let node = widget.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        widget.as_widget_mut().update(
            &mut tree,
            &Event::Window(window::Event::RedrawRequested(now)),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut Vec::new()),
            &Rectangle::with_size(size),
        );
        animation(&tree).expect("attachment animation").interpolate(0.0, FRAC_PI_4, now)
    };

    let start = Instant::now();
    assert_eq!(frame(false, start), 0.0);
    assert_eq!(frame(true, start), 0.0);
    let halfway = start + Duration::from_millis(100);
    let angle = frame(true, halfway);
    assert!(angle > 0.0 && angle < FRAC_PI_4);
    assert!((frame(false, halfway) - angle).abs() <= f32::EPSILON);
    assert_eq!(frame(false, halfway + Duration::from_millis(200)), 0.0);
}

#[test]
fn input_panel_layouts_do_not_render_acp_history_interactions() {
    fn tree_shape(tree: &Tree) -> Vec<usize> {
        fn visit(tree: &Tree, shape: &mut Vec<usize>) {
            shape.push(tree.children.len());
            for child in &tree.children {
                visit(child, shape);
            }
        }

        let mut shape = Vec::new();
        visit(tree, &mut shape);
        shape
    }

    fn app_for_layout(layout: &str, mode: AcpHistoryReplayMode) -> crate::app::App {
        let mut app = crate::app::App::new().0;
        app.session_state.acp_agent = Some("codex".to_string());
        app.session_state.acp_history_mode = mode;
        app.session_state.acp_recent_count = 7;
        app.general_settings.quick_messages.clear();

        match layout {
            "standard" => {}
            "queue" => app.current_session_runtime_mut().request_lifecycle.queue = vec![queue_item("queued")],
            "todo" => {
                app.session_state.active_session_id = Some("session".to_string());
                app.todo_state.chat_todo_session_id = Some("session".to_string());
                app.todo_state.chat_todo_items = vec![todo("1", "pending", "next")];
                app.todo_state.chat_todo_placement = TodoPanelPlacement::InputBottom;
            }
            _ => unreachable!(),
        }
        app
    }

    for layout in ["standard", "queue", "todo"] {
        let baseline_app = app_for_layout(layout, AcpHistoryReplayMode::Discard);
        let baseline_element = view(&baseline_app);
        let baseline = tree_shape(&Tree::new(baseline_element.as_widget()));

        for mode in [
            AcpHistoryReplayMode::Summary,
            AcpHistoryReplayMode::Full,
            AcpHistoryReplayMode::Recent,
        ] {
            let app = app_for_layout(layout, mode);
            let element = view(&app);
            assert_eq!(tree_shape(&Tree::new(element.as_widget())), baseline, "layout={layout}");
        }
    }
}

#[test]
fn context_tags_are_absent_without_runtime_manual_context() {
    let app = crate::app::App::new().0;

    assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());
}

#[test]
fn input_panel_view_falls_back_when_active_session_has_no_runtime() {
    let mut app = crate::app::App::new().0;
    app.session_state.active_session_id = Some("missing-runtime".to_string());

    assert!(app.current_session_runtime_ref().is_none());
    assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());

    let element = view(&app);
    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn input_panel_aligns_with_chat_column_on_wide_and_narrow_layouts() {
    const EXPECTED_MAX_WIDTH: f32 = 880.0;
    const CHAT_AREA_HORIZONTAL_PADDING: f32 = 16.0;
    const INPUT_ALIGNMENT_INSET: f32 = 2.0;

    async fn input_column_bounds(viewport_width: f32) -> iced::Rectangle {
        let renderer =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
                .await
                .expect("tiny-skia headless renderer should be available");
        let (mut app, _) = crate::app::App::new();
        app.general_settings.quick_messages.clear();
        let mut element: Element<'_, Message> = iced::widget::container(view(&app))
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: CHAT_AREA_HORIZONTAL_PADDING,
                bottom: 0.0,
                left: CHAT_AREA_HORIZONTAL_PADDING,
            })
            .into();
        let limits = layout::Limits::new(Size::ZERO, Size::new(viewport_width, 600.0));
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let panel_shell =
            Layout::new(&node).children().next().expect("chat area should contain the input shell");

        panel_shell
            .children()
            .next()
            .expect("input shell should contain the aligned panel column")
            .bounds()
    }

    let wide = input_column_bounds(1_200.0).await;
    assert_eq!(wide.width, EXPECTED_MAX_WIDTH);
    assert_eq!(wide.x, (1_200.0 - EXPECTED_MAX_WIDTH) / 2.0);

    let narrow = input_column_bounds(540.0).await;
    let expected_padding = CHAT_AREA_HORIZONTAL_PADDING + INPUT_ALIGNMENT_INSET;
    assert_eq!(narrow.width, 540.0 - expected_padding * 2.0);
    assert_eq!(narrow.x, expected_padding);
}

#[test]
fn tool_and_skill_selections_keep_their_own_cursor_locations_across_sessions() {
    use crate::app::message::chat::ChatMessage;
    use iced::widget::text_editor::{Content, Cursor, Position};

    let mut app = crate::app::App::new().0;
    let body = "前文\n请检查后文";
    app.current_session_runtime_mut().input_editor = Content::with_text(body);
    for (column, event) in [
        ("请检查".len(), ChatMessage::SessionSkillSelected("review".into())),
        ("请".len(), ChatMessage::SessionManualToolSelected("read".into())),
    ] {
        app.current_session_runtime_mut().input_editor.move_to(Cursor {
            position: Position { line: 1, column },
            selection: None,
        });
        let _ = crate::app::message::chat::update(&mut app, event);
    }
    let tags = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(tags[0].byte, "前文\n请".len());
    assert_eq!(tags[1].byte, "前文\n请检查".len());
    app.session_state.active_session_id = Some("other".into());
    assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());
    app.session_state.active_session_id = None;
    assert_eq!(selected_context_tags(&app, ComposerPane::active(&app)), tags);
    assert_eq!(app.current_session_runtime_ref().unwrap().input_editor.text(), body);
}

#[test]
fn context_tags_preserve_each_selection_identity() {
    let mut app = crate::app::App::new().0;
    app.skills_settings.catalog = vec![catalog_skill("review", "代码审查")];

    app.current_session_runtime_mut().tool_selector.toggle_manual_tool("read");
    let tags = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].item, ManualContextItem::Tool("read".into()));

    {
        let selector = &mut app.current_session_runtime_mut().tool_selector;
        selector.toggle_manual_tool("read");
        selector.toggle_manual_skill("review");
    }
    let tags = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].label, "代码审查");
    assert_eq!(tags[0].item, ManualContextItem::Skill("review".into()));

    app.current_session_runtime_mut().tool_selector.toggle_manual_tool("read");
    assert_eq!(selected_context_tags(&app, ComposerPane::active(&app)).len(), 2);
    for _ in 0..2 {
        let _ = crate::app::message::chat::update(
            &mut app,
            message::ChatMessage::SessionManualContextRemoved(ManualContextItem::Tool("read".into())),
        );
    }
    let remaining = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].item, ManualContextItem::Skill("review".into()));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn expert_package_selection_is_visible_and_cancellable_in_both_themes() {
    use iced::advanced::{mouse, renderer};
    use iced::{Color, Rectangle};
    use gateway_desktop_settings::DesktopSkillCatalogEntryDto;

    let mut app = crate::app::App::new().0;
    let id = "skillhub--skillset--fixture-suite";
    app.expert_hub.public_market.installed =
        crate::app::skill_hub::LoadState::Loaded(vec![DesktopSkillCatalogEntryDto {
            id: id.to_string(),
            title: "中文专家".to_string(),
            description: String::new(),
            kind: "personal".to_string(),
            resource_count: 0,
            installed: true,
            enabled: true,
            source: "skillhub".to_string(),
            source_path: None,
            origin: None,
            namespace: Some("skillset".to_string()),
            package_type: Some("meta-skill".to_string()),
            source_pack: Some("fixture-suite".to_string()),
        }]);
    app.current_session_runtime_mut().tool_selector.select_manual_skill(id);
    let tags = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(tags[0].label, "中文专家");
    for theme in [Theme::Light, Theme::Dark] {
        let mut element = super::input_editor::build_input_editor(
            &app, ComposerPane::active(&app), false, tags.clone(),
        );
        let mut renderer =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
                .await
                .expect("renderer");
        let bounds = Size::new(700.0, 120.0);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let viewport = Rectangle::with_size(bounds);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &viewport,
        );
        let pixels = renderer.screenshot(Size::new(700, 120), 1.0, Color::TRANSPARENT);
        assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] > 0));
        if let Ok(dir) = std::env::var("VW_EXPERT_SCREENSHOT_DIR") {
            let name = if theme == Theme::Light { "light" } else { "dark" };
            let path = std::path::Path::new(&dir).join(format!("expert-input-{name}.png"));
            image::save_buffer(path, &pixels, 700, 120, image::ColorType::Rgba8)
                .expect("expert input screenshot");
        }
    }
    let _ = crate::app::message::chat::update(
        &mut app,
        crate::app::message::chat::ChatMessage::SessionManualContextCleared,
    );
    assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());
}

#[test]
fn context_tags_include_multiple_shiju_functions() {
    let mut app = crate::app::App::new().0;
    app.current_session_runtime_mut().tool_selector.toggle_shiju_skill(
        crate::app::state::ShijuSkillSelection::new(
            43,
            "meeting-notes".to_string(),
            "会议纪要".to_string(),
        ),
    );
    app.current_session_runtime_mut().tool_selector.toggle_shiju_skill(
        crate::app::state::ShijuSkillSelection::new(
            42,
            "document-review".to_string(),
            "文档审查".to_string(),
        ),
    );

    let tags = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].item, ManualContextItem::Shiju(42));
    assert_eq!(tags[0].label, "文档审查");
    assert_eq!(tags[1].label, "会议纪要");
    let _ = crate::app::message::chat::update(
        &mut app,
        message::ChatMessage::SessionManualContextRemoved(ManualContextItem::Shiju(42)),
    );
    let remaining = selected_context_tags(&app, ComposerPane::active(&app));
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].item, ManualContextItem::Shiju(43));

    let selector = &mut app.current_session_runtime_mut().tool_selector;
    selector.toggle_manual_tool("read");
    selector.toggle_manual_skill("review");
    assert!(selector.toggle_bucket(desktop_chat_tools::state::SessionToolBucket::ALL[0]));

    let _ = crate::app::message::chat::update(
        &mut app,
        crate::app::message::chat::ChatMessage::SessionManualContextCleared,
    );

    assert!(selected_context_tags(&app, ComposerPane::active(&app)).is_empty());
    assert!(app.current_session_runtime().tool_selector.has_tool_filter());
}

#[test]
fn input_panel_view_renders_default_task_queue_and_overlay_states() {
    let mut app = crate::app::App::new().0;
    let default = view(&app);
    assert_eq!(default.as_widget().size().width, Length::Fill);
    drop(default);

    app.session_state.input_editor = iced::widget::text_editor::Content::with_text("@src/main.rs:1\nhello");
    app.session_state.files.push("/tmp/a.txt".to_string());
    app.popover_visibility.model = true;
    app.input_suggestions.show_file_search = true;
    app.navigation_tabs.project_path = Some("/repo".to_string());
    app.input_suggestions.file_search_query = "src".to_string();
    app.set_file_index("/repo", vec!["src/main.rs".to_string()]);
    let with_overlays = view(&app);
    assert_eq!(with_overlays.as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_view_renders_drag_hover_and_send_mode_state() {
    let mut app = crate::app::App::new().0;
    app.file_tree_interaction.dragging_file_paths = vec!["src/main.rs".to_string()];
    app.file_tree_interaction.input_drop_hovered = true;
    app.popover_visibility.send_mode = true;
    app.session_state.chat_send_behavior = ChatSendBehavior::StopAndSend;

    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_view_renders_app_level_acp_history_and_pending_drop_hover() {
    let mut app = crate::app::App::new().0;
    app.session_state.acp_agent = Some("codex".to_string());
    app.session_state.acp_history_mode = AcpHistoryReplayMode::Recent;
    app.session_state.acp_recent_count = 7;
    app.file_tree_interaction.pending_drop_file_paths = vec!["src/lib.rs".to_string()];
    app.file_tree_interaction.input_drop_hovered = true;
    app.todo_state.chat_todo_session_id = Some("other-session".to_string());
    app.todo_state.chat_todo_items = vec![todo("1", "pending", "hidden because session differs")];
    app.session_state.input_editor = iced::widget::text_editor::Content::with_text("hello");

    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_view_renders_nonempty_queue_while_requesting() {
    let mut app = crate::app::App::new().0;
    {
        let runtime = app.current_session_runtime_mut();
        runtime.request_lifecycle.queue = vec![queue_item("queued request")];
        runtime.request_lifecycle.is_requesting = true;
        runtime.request_lifecycle.submit_anim = 2;
        runtime.input_editor = iced::widget::text_editor::Content::with_text("next request");
        runtime.acp_agent = Some("codex".to_string());
    }

    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_quick_message_strip_renders_in_standard_queue_and_todo_layouts() {
    let mut app = crate::app::App::new().0;
    let with_quick_messages = view(&app);
    assert_eq!(with_quick_messages.as_widget().size().width, Length::Fill);
    assert_eq!(with_quick_messages.as_widget().children().len(), 2);
    drop(with_quick_messages);

    app.general_settings.quick_messages.clear();
    let without_quick_messages = view(&app);
    assert_eq!(without_quick_messages.as_widget().children().len(), 1);
    drop(without_quick_messages);
    app.general_settings.quick_messages = config_ui::AppSystemSettingsConfig::default().quick_messages;

    app.current_session_runtime_mut().request_lifecycle.queue = vec![queue_item("queued request")];
    assert_eq!(view(&app).as_widget().size().width, Length::Fill);

    app.session_state.active_session_id = Some("session".to_string());
    app.todo_state.chat_todo_session_id = Some("session".to_string());
    app.todo_state.chat_todo_items = vec![todo("1", "pending", "next")];
    app.todo_state.chat_todo_placement = TodoPanelPlacement::InputBottom;
    assert_eq!(view(&app).as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_view_renders_task_mode_instead_of_nonempty_queue() {
    let mut app = crate::app::App::new().0;
    {
        let runtime = app.current_session_runtime_mut();
        runtime.request_lifecycle.queue = vec![queue_item("queued request")];
        runtime.task_mode_enabled = true;
        runtime.input_editor = iced::widget::text_editor::Content::with_text("planned task");
    }

    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn input_panel_view_renders_matching_todos_at_input_bottom() {
    let mut app = crate::app::App::new().0;
    app.session_state.active_session_id = Some("session".to_string());
    app.todo_state.chat_todo_session_id = Some("session".to_string());
    app.todo_state.chat_todo_items = vec![todo("1", "in_progress", "working")];
    app.todo_state.chat_todo_placement = TodoPanelPlacement::InputBottom;
    app.todo_state.chat_todo_expanded = true;
    {
        let runtime = app.current_session_runtime_mut();
        runtime.acp_agent = Some("codex".to_string());
        runtime.tool_selector.toggle_manual_tool("read");
    }

    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
}

#[test]
fn agent_unified_selection_prompt_appends_to_existing_draft() {
    let (mut app, _) = crate::app::App::new();
    app.agents_settings
        .entries
        .iter_mut()
        .find(|entry| entry.key == "main")
        .unwrap()
        .recommended_prompts = vec!["检查项目结构".into()];
    let _ = crate::app::message::chat::session::update(
        &mut app,
        message::ChatMessage::AgentRecommendedPromptSelected(0),
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "检查项目结构");
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("我的草稿");
    let _ = crate::app::message::chat::session::update(
        &mut app,
        message::ChatMessage::AgentRecommendedPromptSelected(0),
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "我的草稿\n检查项目结构");
    assert_eq!(app.session_state.input_text, "我的草稿\n检查项目结构");
    assert!(app.chat_view.chat.is_empty());
}

#[test]
fn scene_recommendations_fill_the_draft_without_sending() {
    use desktop_chat_input::input_panel::starter::prompt_draft;
    use desktop_session::message::chat::input::popovers::ComposerScene;

    let (mut app, _) = crate::app::App::new();
    let scene = ComposerScene::Design;
    app.session_state.input_popovers.set_recommended_prompt(true);
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerSceneSelected(scene))));
    assert_eq!(app.session_state.input_popovers.scene, scene);
    assert!(!app.session_state.input_popovers.recommended_prompt);

    let category = Some(1);
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerCategoryMenuChanged(true))));
    assert!(app.session_state.input_popovers.category_menu_open);
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerCategorySelected(scene, category))));
    assert_eq!(app.session_state.input_popovers.category, category);
    assert!(!app.session_state.input_popovers.category_menu_open);
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let prompt = prompt_draft(i18n, scene, category, 0).expect("design category recommendation");
    assert_ne!(Some(prompt), prompt_draft(i18n, scene, None, 0));
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerPromptSelected(scene, None, 0))));
    assert!(app.current_session_runtime().input_editor.text().is_empty());
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerPromptSelected(scene, category, 0))));
    assert_eq!(app.current_session_runtime().input_editor.text(), prompt);
    assert_eq!(app.session_state.input_editor.text(), prompt);
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerPromptSelected(scene, category, 1))));
    let second_prompt = prompt_draft(i18n, scene, category, 1).expect("second category recommendation");
    let draft = format!("{prompt}\n{second_prompt}");
    assert_eq!(app.current_session_runtime().input_editor.text(), draft);
    assert_eq!(app.session_state.input_editor.text(), draft);
    assert_eq!(app.session_state.input_text, draft);
    assert!(app.chat_view.chat.is_empty());

    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerCategoryMenuChanged(true))));
    let _ = app.update(Message::Chat(Box::new(message::ChatMessage::ComposerSceneSelected(ComposerScene::Office))));
    assert_eq!(app.session_state.input_popovers.category, None);
    assert!(!app.session_state.input_popovers.category_menu_open);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_effort_entry_follows_verified_session_choices() {
    super::acp_options::ui_refresh_42_tests::verify_effort_entry(concat!(
        module_path!(),
        "::acp_effort_entry_follows_verified_session_choices"
    ))
    .await;
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "collaboration_render_tests.rs"]
mod collaboration_render_tests;
