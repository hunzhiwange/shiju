use super::*;
use desktop_ui_controls::agent_icons::native_default;
use iced::widget::text_editor::Motion;
use session_ui_types::CollaborationDraftSnapshot;

fn chat_tags(searching: bool) -> FileTags {
    FileTags::Chat {
        searching,
        i18n: desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
    }
}

fn view(content: &Content, draft: &CollaborationDraft, searching: bool) -> InlineView<'static> {
    InlineView::new(
        content,
        draft,
        chat_tags(searching),
        native_default,
        vec![],
        Rc::new(text_editor::default),
    )
    .unwrap()
}

#[test]
fn files_use_names_and_locations_without_rewriting_queries_or_identities() {
    let body = "@same.rs @same.rs @失效 @\"目录/a b.rs:12:3\"\nuser@example.com @src/q";
    let draft = CollaborationDraft::restore(CollaborationDraftSnapshot {
        body: body.into(),
        mentions: serde_json::from_value(serde_json::json!([{
            "key": "custom", "label": "@same.rs", "start": 0, "end": 8
        }]))
        .unwrap(),
        selection: body.len()..body.len(),
        workbench: Default::default(),
        unresolved: vec![18..25],
    })
    .unwrap();
    let mut content = Content::new();
    super::super::agent_tags::sync_content(&draft, &mut content);
    let files = view(&content, &draft, true);
    assert_eq!(files.spans.len(), 3);
    assert!(matches!(files.spans[0].kind, SpanKind::Agent(Icon::Robot)));
    assert!(files.spans[0].tip.is_empty());
    assert_eq!(files.spans[1].source, 9..17);
    assert!(matches!(&files.spans[2].kind, SpanKind::File(path) if path == "目录/a b.rs:12:3"));
    assert_eq!(
        files.content.text().split_whitespace().collect::<Vec<_>>(),
        ["@same.rs", "same.rs", "@失效", "a", "b.rs", "12:3", "user@example.com", "@src/q"]
    );
    assert_eq!(content.text(), body);
    assert_eq!(files.content.cursor().position.column, "user@example.com @src/q".len());
}

#[tokio::test]
async fn file_navigation_selection_and_deletion_round_trip_the_source() {
    use iced::advanced::renderer::Headless;
    use iced::{Font, Pixels};
    let _renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    let mut draft = CollaborationDraft::default();
    let mut content = Content::new();
    let prefix = "看 @first/config.yml\n是 ";
    let path = "@.github/ISSUE_TEMPLATE/config.yml";
    let body = format!("{prefix}{path}");
    draft.paste(&body).unwrap();
    super::super::agent_tags::sync_content(&draft, &mut content);
    let apply = |action, draft: &mut CollaborationDraft, content: &mut Content| {
        view(content, draft, false)
            .action(action, 300.0, Font::DEFAULT)
            .apply(draft, content)
            .unwrap();
    };
    apply(Action::Move(Motion::Left), &mut draft, &mut content);
    assert_eq!(content.cursor().position.column, "是 ".len());
    apply(Action::Select(Motion::Right), &mut draft, &mut content);
    assert_eq!(content.selection().as_deref(), Some(path));
    assert_eq!(view(&content, &draft, false).spans[1].tip, ".github/ISSUE_TEMPLATE/config.yml");
    apply(Action::Move(Motion::Right), &mut draft, &mut content);
    apply(Action::Edit(Edit::Backspace), &mut draft, &mut content);
    assert_eq!(content.text(), prefix);
    AgentEdit::Undo.apply(&mut draft, &mut content).unwrap();
    assert_eq!(content.text(), body);
}

#[test]
fn context_tags_interleave_with_files_without_changing_source_selection() {
    let mut draft = CollaborationDraft::default();
    let body = "请看 @src/lib.rs 然后修改";
    draft.paste(body).unwrap();
    let mut content = Content::with_text(body);
    let item = ManualContextItem::Skill("review".into());
    let at = "请看 @src/lib.rs 然后".len();
    content.move_to(Cursor { position: position(body, at), selection: None });
    let context = vec![
        ContextTag {
            item: item.clone(),
            label: "代码 审查".into(),
            byte: at,
            selected: false,
            after_cursor: false,
        },
        ContextTag {
            item: ManualContextItem::Tool("read".into()),
            label: "读取".into(),
            byte: "请看".len(),
            selected: false,
            after_cursor: false,
        },
    ];
    let display = InlineView::new(
        &content,
        &draft,
        chat_tags(false),
        native_default,
        context,
        Rc::new(text_editor::default),
    )
    .unwrap();
    assert_eq!(display.context_to_remove(&Action::Edit(Edit::Backspace)), Some(item));
    assert_eq!(display.content.cursor().position.column, display.spans[2].display.end);
    assert_eq!(
        &display.text[display.spans[2].display.clone()],
        format!("{SIDE_PADDING}{ICON}代码\u{a0}审查{SIDE_PADDING}")
    );
    assert_eq!(
        display.text.split_whitespace().collect::<Vec<_>>(),
        ["请看", "读取", "lib.rs", "然后", "代码", "审查", "修改"]
    );
    let file = &display.spans[1];
    display.select(file.source.clone(), false).apply(&mut draft, &mut content).unwrap();
    assert_eq!(content.selection().as_deref(), Some("@src/lib.rs"));
    assert_eq!(draft.body(), body);
}

#[tokio::test]
async fn arrow_keys_cross_context_in_both_directions_at_the_same_source_byte() {
    use iced::advanced::renderer::Headless;
    use iced::{Font, Pixels};
    let _renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    let mut draft = CollaborationDraft::default();
    draft.paste("首行\n前后").unwrap();
    let mut content = Content::with_text(draft.body());
    let at = "首行\n前".len();
    let caret = position(draft.body(), at);
    content.move_to(Cursor { position: caret, selection: None });
    let item = ManualContextItem::Tool("read".into());
    let display = |after_cursor| {
        InlineView::new(
            &content,
            &draft,
            chat_tags(false),
            native_default,
            vec![ContextTag {
                item: item.clone(),
                label: "读取".into(),
                byte: at,
                selected: false,
                after_cursor,
            }],
            Rc::new(text_editor::default),
        )
        .unwrap()
    };
    for (before, motion, expected_next) in
        [(false, Motion::Left, Some(item.clone())), (true, Motion::Right, None)]
    {
        let view = display(before);
        let edit = if before { Edit::Delete } else { Edit::Backspace };
        assert_eq!(view.context_to_remove(&Action::Edit(edit)), Some(item.clone()));
        let AgentEdit::InlineCursor { cursor, next, .. } =
            view.action(Action::Move(motion), 500.0, Font::DEFAULT)
        else {
            panic!("expected cursor motion")
        };
        assert_eq!(cursor.position, caret);
        assert_eq!(next, expected_next);
    }
}

#[test]
fn agent_padding_and_icon_are_display_only_even_next_to_a_file() {
    let label = "@代码 探索";
    let body = format!("{label}看 @src/main.rs");
    let draft = CollaborationDraft::restore(CollaborationDraftSnapshot {
        body: body.clone(),
        mentions: serde_json::from_value(serde_json::json!([{
            "key": "explore", "label": label, "start": 0, "end": label.len()
        }]))
        .unwrap(),
        selection: 0..label.len(),
        workbench: Default::default(),
        unresolved: vec![],
    })
    .unwrap();
    let mut content = Content::new();
    super::super::agent_tags::sync_content(&draft, &mut content);
    let chat = view(&content, &draft, false);
    assert!(matches!(chat.spans[0].kind, SpanKind::Agent(Icon::Globe)));
    assert!(matches!(chat.spans[1].kind, SpanKind::File(_)));
    assert_eq!(
        chat.content.selection().unwrap(),
        format!("{SIDE_PADDING}{ICON}@代码\u{a0}探索{SIDE_PADDING}")
    );
    assert_eq!(content.selection().as_deref(), Some(label));
    assert_eq!(content.text(), body);
    let workbench = InlineView::new(
        &content,
        &draft,
        FileTags::Off,
        |_| Icon::Star,
        vec![],
        Rc::new(text_editor::default),
    )
    .unwrap();
    assert_eq!(workbench.spans.len(), 1);
    assert!(matches!(workbench.spans[0].kind, SpanKind::Agent(Icon::Star)));
    assert!(workbench.text.ends_with("看 @src/main.rs"));
}

#[test]
fn workbench_model_is_in_the_tooltip_only() {
    use session_ui_types::{WorkbenchRuntime, WorkbenchTarget};
    let mut draft = CollaborationDraft::default();
    draft
        .insert_workbench(
            "acp-x",
            "Nova",
            WorkbenchTarget {
                project: "project".into(),
                directory: "/repo".into(),
                runtime: WorkbenchRuntime::ClientAcp {
                    backend: "nova".into(),
                    model: Some("provider/review".into()),
                },
            },
        )
        .unwrap();
    let content = Content::with_text(draft.body());
    let display = view(&content, &draft, false);
    assert_eq!(content.text(), "@Nova");
    assert_eq!(display.spans[0].tip, "@Nova · ACP · acp-x\nprovider/review");
    assert!(!display.text.contains("provider/review"));
}

#[test]
fn selection_can_cover_only_one_of_two_tags_at_the_same_position() {
    let body = "前后";
    let mut editor = Content::with_text(body);
    let at = "前".len();
    editor.move_to(Cursor { position: position(body, at), selection: None });
    let skill = ManualContextItem::Skill("review".into());
    let display = InlineView::new(
        &editor,
        &CollaborationDraft::default(),
        chat_tags(false),
        native_default,
        vec![
            ContextTag {
                item: ManualContextItem::Tool("read".into()),
                label: "读取".into(),
                byte: at,
                selected: false,
                after_cursor: false,
            },
            ContextTag {
                item: skill,
                label: "审查".into(),
                byte: at,
                selected: true,
                after_cursor: false,
            },
        ],
        Rc::new(text_editor::default),
    )
    .unwrap();
    assert_eq!(display.content.selection().unwrap().trim(), "审查");
    assert!(editor.selection().is_none());
}

#[test]
fn sent_agent_label_is_not_a_file_link() {
    let body = "@review @src/lib.rs";
    let display = InlineView::new(
        &Content::with_text(body),
        &CollaborationDraft::default(),
        FileTags::Sent { agent_offsets: vec![0] },
        native_default,
        vec![],
        Rc::new(text_editor::default),
    )
    .unwrap();
    assert_eq!(display.spans.len(), 1);
    assert!(matches!(&display.spans[0].kind, SpanKind::File(path) if path == "src/lib.rs"));
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_layout_with_five_file_tags_hits_inline_and_measure_caches() {
    use super::super::agent_tags::{measure_tags_calls, reset_perf_counters};
    use super::super::{EditorState, build_input_editor_with_agents};
    use iced::advanced::renderer::Headless;
    use iced::advanced::{layout, widget::Tree};
    use iced::{Font, Pixels, Size};

    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("renderer");

    let body = "请检查 @src/a.rs @src/b.rs @src/c.rs @src/d.rs @src/e.rs 的实现";
    let mut draft = CollaborationDraft::default();
    draft.paste(body).unwrap();
    let content = Content::with_text(draft.body());
    let state = EditorState {
        show_slash_palette: false,
        show_file_search: false,
        input_editor_id: iced::widget::Id::unique(),
        i18n: desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        placeholder: "随便问点什么...",
        context_menu_position: None,
        context_menu_open: false,
    };

    reset_inline_perf_counters();
    reset_perf_counters();

    let mut first = build_input_editor_with_agents(
        state.clone(),
        &content,
        iced::widget::text_editor::default,
        &draft,
    );
    let mut tree = Tree::new(first.as_widget());
    let _ = first.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, Size::new(560.0, 400.0)),
    );
    assert_eq!(inline_content_builds(), 1);
    assert_eq!(measure_tags_calls(), 1);

    // Repeat frames with identical draft/cursor/width must hit both InlineView and measure_tags caches.
    for _ in 0..5 {
        let mut next = build_input_editor_with_agents(
            state.clone(),
            &content,
            iced::widget::text_editor::default,
            &draft,
        );
        tree.diff(next.as_widget());
        let _ = next.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(560.0, 400.0)),
        );
    }
    assert_eq!(
        inline_content_builds(),
        1,
        "steady-state frames must reuse cached derived InlineView Content"
    );
    assert_eq!(
        measure_tags_calls(),
        1,
        "steady-state Tagged::layout must reuse cached measure_tags geometry"
    );

    // Changing layout width must invalidate measure_tags while still reusing InlineView Content.
    let mut resized =
        build_input_editor_with_agents(state, &content, iced::widget::text_editor::default, &draft);
    tree.diff(resized.as_widget());
    let _ = resized.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, Size::new(320.0, 400.0)),
    );
    assert_eq!(inline_content_builds(), 1);
    assert_eq!(measure_tags_calls(), 2);
}

#[test]
fn sent_references_builds_readonly_tags_without_constructing_editor_content() {
    use desktop_ui_controls::selectable_text::markdown_selection::Selection;

    reset_inline_perf_counters();
    let body = "请看 @src/a.rs 和 @src/b.rs 的变更";
    let context = vec![ContextTag {
        item: ManualContextItem::Skill("review".into()),
        label: "代码审查".into(),
        byte: "请看 ".len(),
        after_cursor: false,
        selected: false,
    }];
    let elem =
        sent_references(body, context, vec![], &Theme::Dark, Selection::default(), |link| link);
    assert!(elem.is_some());
    assert_eq!(
        inline_content_builds(),
        0,
        "sent_references must never construct text_editor::Content"
    );
}
