use super::*;
use crate::app::resource_tabs as tabs;

fn type_char(ch: char) -> Action {
    Action::Edit(text_editor::Action::Edit(text_editor::Edit::Insert(ch)))
}

#[test]
fn split_stickies_share_text_but_keep_separate_search_and_selection() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    state.tabs.mount(&mut state.main, 1);
    let _ = state.edit(Action::Create);
    let _ = state.edit(type_char('A'));
    let _ = state.edit(Action::Search("A".into()));
    assert!(state.tabs.mount(&mut state.main, 2));
    state.select(Some(0), true);
    state.main.preview = false;
    let _ = state.edit(type_char('B'));
    let shared = state.board.notes[0].text.clone();
    assert!(shared.contains('B'));
    let _ = state.edit(Action::Create);
    let _ = state.edit(type_char('C'));
    assert!(!state.tabs.mount(&mut state.main, 1));
    assert_eq!(state.main.selected, Some(1));
    assert_eq!(state.main.query, "A");
    assert_eq!(state.main.editor.text(), shared);
    assert_eq!(state.tabs.parked[&2].editor.text(), "C");
    state.close_tab(1);
    assert_eq!(state.main.editor.text(), "C");
    assert!(state.tabs.parked.is_empty());
}

#[test]
fn placing_a_note_preserves_edit_time_and_duplication_uses_the_grid() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    let _ = state.edit(Action::Create);
    let modified = state.board.notes[0].modified;
    let generation = state.generation;
    let _ = state.edit(Action::Place(0, generation, 220, 312));
    assert!(state.board.notes[0].position == Some(BoardPosition { x: 220, y: 312, layer: 1 }));
    assert_eq!(state.board.notes[0].modified, modified);
    assert!(matches!(state.edits.as_slice(), [Edit::Create(note)] if note.position.is_some()));

    let _ = state.edit(Action::Duplicate);
    let _ = state.edit(Action::Place(0, generation, 10, 20));
    assert!(state.board.notes[0].position.is_none());
    assert!(state.board.notes[1].position.is_some());
}

#[test]
fn search_and_pin_keep_the_right_note_selected_across_folders() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    for event in [
        Action::Create,
        type_char('A'),
        Action::Color(Paper::Sky),
        Action::Pin,
        Action::Create,
        type_char('记'),
    ] {
        let _ = state.edit(event);
    }
    assert_eq!(state.visible(), [1, 0]);
    let _ = state.edit(Action::Search("a".into()));
    assert_eq!(state.main.selected, Some(1));
    assert_eq!(state.main.editor.text(), "A");
    let _ = state.edit(Action::Move(Folder::Archive));
    assert!(state.visible().is_empty());
    assert!(state.main.selected.is_none());
    let _ = state.edit(Action::Browse(Folder::Archive));
    assert_eq!(state.main.editor.text(), "A");
    assert!(state.board.notes[1].paper == Paper::Sky);
    let _ = state.edit(Action::Move(Folder::Trash));
    let _ = state.edit(Action::Browse(Folder::Trash));
    let _ = state.edit(type_char('B'));
    assert_eq!(state.main.editor.text(), "A");
    let _ = state.edit(Action::Delete(true));
    let _ = state.edit(Action::Delete(false));
    let _ = state.edit(Action::Move(Folder::Board));
    let _ = state.edit(Action::Browse(Folder::Board));
    assert_eq!(state.visible(), [1, 0]);
    assert!(!state.main.confirm_delete);
    let _ = state.edit(Action::Move(Folder::Trash));
    let _ = state.edit(Action::Browse(Folder::Trash));
    let _ = state.edit(Action::Delete(true));
    assert_eq!(state.board.notes.len(), 2);
    let _ = state.edit(Action::Delete(true));
    assert_eq!(state.board.notes.len(), 1);
    assert!(matches!(state.edits.last(), Some(Edit::Delete(1))));
    assert_eq!(state.board.notes[0].text, "记");
}

#[test]
fn card_menu_moves_the_clicked_note_across_folders() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    let _ = state.edit(Action::Create);
    let _ = state.edit(Action::Create);
    let menu = || Action::CardMenu(Some((1, iced::Point::ORIGIN)));

    let _ = state.edit(menu());
    assert_eq!(state.main.selected, Some(0));
    let _ = state.edit(Action::CardMenu(None));
    let _ = state.edit(Action::MoveFromCard(1, Folder::Trash));
    assert!(state.board.notes[1].folder == Folder::Board);

    let _ = state.edit(menu());
    let _ = state.edit(Action::MoveFromCard(1, Folder::Archive));
    assert!(state.board.notes[0].folder == Folder::Board);
    assert!(state.board.notes[1].folder == Folder::Archive);

    let _ = state.edit(Action::Browse(Folder::Archive));
    let _ = state.edit(menu());
    let _ = state.edit(Action::MoveFromCard(1, Folder::Trash));
    assert!(state.board.notes[1].folder == Folder::Trash);

    let _ = state.edit(Action::Browse(Folder::Trash));
    let _ = state.edit(menu());
    let _ = state.edit(Action::MoveFromCard(1, Folder::Board));
    assert!(state.board.notes[1].folder == Folder::Board);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn tab_restore_keeps_text_private_and_ignores_old_gateway_responses() {
    let mut app = App::new().0;
    let _ = tabs::update(&mut app, Event::NewMain);
    let id = tabs::active_promoted(&app).unwrap();
    let _ = tabs::update(&mut app, Event::OpenStickies(id));
    let generation = app.resource_tabs.stickies.generation;
    let _ = update(&mut app, Action::Loaded(generation, Some(Board::default())));
    let _ = update(&mut app, Action::Create);
    let _ = update(&mut app, type_char('山'));
    let board = app.resource_tabs.stickies.board.clone();
    assert_eq!(board.notes[0].text, "山");
    assert_eq!(
        serde_json::json!(tabs::promoted_target(&app, id)),
        serde_json::json!({"kind":"stickies"})
    );
    assert!(!format!("{:?}", Event::Sticky(Action::Search("山".into()))).contains('山'));
    tabs::clear_for_gateway_change(&mut app);
    let _ = update(&mut app, Action::Loaded(generation, Some(board)));
    assert!(app.resource_tabs.stickies.board.notes.is_empty());
    assert!(app.resource_tabs.stickies.sync == Sync::Idle);
}

#[test]
fn stale_save_results_and_conflicts_preserve_local_edits() {
    let mut app = App::new().0;
    let state = &mut app.resource_tabs.stickies;
    let _ = state.edit(Action::Create);
    state.sync = Sync::Saving(1);
    let _ = state.edit(type_char('A'));
    let _ = update(&mut app, Action::Saved(0, Ok(true)));
    assert!(app.resource_tabs.stickies.sync == Sync::Saving(1));
    let _ = update(&mut app, Action::Saved(1, Ok(false)));
    let state = &app.resource_tabs.stickies;
    assert!(state.sync == Sync::Conflict);
    assert_eq!(state.board.revision, 0);
    assert_eq!(state.board.notes[0].text, "A");
}

#[test]
fn nested_markdown_completion_preserves_other_text_and_code() {
    let mut text = String::from(
        "# 采购\r\n\r\n- [ ] 早餐\r\n  - [ ] **牛奶**\r\n  - [x] 面包\r\n\r\n```\r\n- [ ] 示例\r\n```",
    );
    assert_eq!(markdown::Document::parse(&text).progress(), (1, 3));
    assert!(markdown::toggle(&mut text, 1));
    assert!(text.contains("- [x] 早餐\r\n  - [x] **牛奶**"));
    assert_eq!(markdown::Document::parse(&text).progress(), (3, 3));
    assert!(markdown::toggle(&mut text, 0));
    assert_eq!(markdown::Document::parse(&text).progress(), (0, 3));
    assert!(text.ends_with("```\r\n- [ ] 示例\r\n```"));
    assert!(!markdown::toggle(&mut text, 3));
}

#[test]
fn markdown_spans_style_done_items_and_only_offer_web_links() {
    let doc = markdown::Document::parse(
        "# 计划\n\n- [x] **完成**\n\n[文档](https://example.org) [不可打开](file:///etc/hosts)",
    );
    assert_eq!(doc.lines[0].heading, Some(1));
    assert!(doc.lines[1].spans[0].strikethrough);
    assert_eq!(doc.lines[1].spans[0].font.unwrap().weight, iced::font::Weight::Bold);
    let links: Vec<_> = doc
        .lines
        .iter()
        .flat_map(|line| &line.spans)
        .filter_map(|span| span.link.as_deref())
        .collect();
    assert_eq!(links, ["https://example.org/"]);
}

#[test]
fn checklist_continues_on_enter_and_duplicate_has_independent_style_and_progress() {
    let mut state = State { sync: Sync::Ready, ..Default::default() };
    for action in [
        Action::Checklist,
        type_char('茶'),
        Action::Edit(text_editor::Action::Edit(text_editor::Edit::Enter)),
        type_char('水'),
        Action::Shape(Shape::Torn),
        Action::Ink(Ink::Sepia),
    ] {
        let _ = state.edit(action);
    }
    assert_eq!(state.document(0).progress(), (0, 2));
    let _ = state.edit(Action::ToggleTask(0, 1));
    assert_eq!(state.document(0).progress(), (1, 2));
    let _ = state.edit(Action::Duplicate);
    assert!(state.board.notes[0].shape == Shape::Torn);
    assert!(state.board.notes[0].ink == Ink::Sepia);
    let _ = state.edit(Action::ToggleTask(0, 0));
    assert_eq!(state.document(0).progress(), (2, 2));
    assert_eq!(state.document(1).progress(), (1, 2));
    let _ = state.edit(Action::Move(Folder::Archive));
    let _ = state.edit(Action::ShowAll);
    assert_eq!(state.visible().len(), 2);
    let _ = state.edit(Action::Move(Folder::Trash));
    assert_eq!(state.visible().len(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn folding_is_local_to_one_window_and_preserves_the_editor() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    for event in [Action::Create, Action::Float(0), Action::Create, Action::Float(0)] {
        let _ = state.edit(event);
    }
    let id = state.window_id(0).unwrap();
    let other = state.window_id(1).unwrap();
    let _ = state.window_edit(id, text_editor::Action::Edit(text_editor::Edit::Insert('猫')));
    let generation = state.generation;
    let size = iced::Size::new(461.0, 382.0);
    let _ = state.window_fold(id, Some(size));
    let _ = state.window_fold(id, Some(iced::Size::new(461.0, 36.0)));
    assert_eq!(state.windows[&id].expanded_size, Some(size));
    assert_eq!(state.windows[&other].expanded_size, None);
    let _ = state.window_fold(id, None);
    assert_eq!(state.windows[&id].expanded_size, None);
    assert_eq!(state.windows[&id].editor.as_ref().unwrap().text(), "猫");
    let _ = state.window_fold(id, Some(size));
    let _ = state.edit(Action::Float(0));
    assert_eq!(state.windows[&id].expanded_size, None);
    assert_eq!(state.generation, generation);
    state.close_note(0);
    let _ = state.window_fold(id, Some(size));
    assert!(!state.windows.contains_key(&id));
}

#[test]
fn folded_title_uses_the_first_visible_markdown_line() {
    let doc = markdown::Document::parse("\n# 今天的**安排**\n\n- [ ] 买菜");
    assert_eq!(doc.first_line().as_deref(), Some("今天的安排"));
    let doc = markdown::Document::parse("- [x] 整理文档\n- [ ] 发送");
    assert_eq!(doc.first_line().as_deref(), Some("整理文档"));
    assert_eq!(markdown::Document::parse("\n\n").first_line(), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn desktop_windows_follow_notes_through_insert_archive_and_gateway_change() {
    let mut state = State { sync: Sync::Ready, ..Default::default() };
    let _ = state.edit(Action::Create);
    let _ = state.edit(Action::Float(0));
    let window = state.window_id(0).unwrap();
    let _ = state.edit(Action::Create);
    assert_eq!(state.window_id(1), Some(window));
    let _ = state.window_edit(window, text_editor::Action::Edit(text_editor::Edit::Insert('猫')));
    assert_eq!(state.board.notes[1].text, "猫");
    assert!(state.board.notes[0].text.is_empty());
    let _ = state.edit(Action::Select(1));
    let _ = state.edit(Action::Move(Folder::Archive));
    assert!(state.windows.is_empty());
    assert!(state.closing.contains(&window));
    let _ = state.edit(Action::Remind(Some(0)));
    let _ = state.fire_reminders();
    assert!(state.board.notes[0].reminder.is_none());
    assert!(state.window_id(0).is_some());
    state.reset();
    assert!(state.windows.is_empty());
    assert!(state.board.notes.is_empty());
    assert_eq!(state.closing.len(), 2);
}

#[test]
fn failed_save_preserves_in_flight_create_and_later_optimistic_delete() {
    let mut app = App::new().0;
    let state = &mut app.resource_tabs.stickies;
    let _ = state.edit(Action::Create);
    let generation = state.generation;
    state.sent = state.edits.len();
    state.sync = Sync::Saving(generation);
    let _ = state.edit(type_char('A'));
    let _ = state.edit(Action::Move(Folder::Trash));
    let _ = state.edit(Action::Browse(Folder::Trash));
    let _ = state.edit(Action::Delete(true));
    let _ = state.edit(Action::Delete(true));
    assert!(state.board.notes.is_empty());
    let _ = update(&mut app, Action::Saved(generation, Err(())));
    let state = &app.resource_tabs.stickies;
    assert!(state.sync == Sync::SaveFailed);
    assert!(matches!(&state.edits[..state.sent], [Edit::Create(note)] if note.text.is_empty()));
    assert!(matches!(
        &state.edits[state.sent..],
        [Edit::Update(0, note), Edit::Move(0, Folder::Trash), Edit::Delete(0)] if note.text == "A"
    ));
}

#[test]
fn local_attachment_images_preserve_text_and_checklist_order() {
    let doc = markdown::Document::parse("前文\n\n![照片](note-attachment://abc)\n\n- [ ] 后文");
    assert_eq!(doc.lines[1].image.as_deref(), Some("abc"));
    assert_eq!(doc.lines[2].task, Some(0));
    assert_eq!(doc.progress(), (0, 1));
}

#[test]
fn sticky_text_color_replaces_the_selected_color_without_changing_the_paper_or_ink() {
    use markdown::{Command, Format, Menu};
    let mut state = State { sync: Sync::Ready, ..Default::default() };
    let _ = state.edit(Action::Create);
    let _ = state.edit(type_char('茶'));
    let _ = state.edit(Action::Edit(text_editor::Action::SelectAll));
    let generation = state.generation;
    let anchor = Some(iced::Point::new(80.0, 120.0));
    let _ = state.edit(Action::Format(None, Command::SelectionBar(anchor)));
    let _ = state.edit(Action::Format(None, Command::Menu(Menu::Color)));
    assert_eq!(state.main.toolbar.selection_anchor, anchor);
    let _ = state.edit(Action::Format(None, Command::Color("#EF4444".into())));
    assert_eq!(state.generation, generation);
    for color in [[239, 68, 68], [20, 184, 166]] {
        let _ = state.edit(Action::Format(None, Command::Apply(Format::TextColor(color))));
        assert_eq!(state.main.editor.selection().as_deref(), Some("茶"));
        assert_eq!(state.document(0).first_line().as_deref(), Some("茶"));
        assert_eq!(
            state.document(0).lines[0].spans[0].color,
            Some(iced::Color::from_rgb8(color[0], color[1], color[2]))
        );
    }
    let note = &state.board.notes[0];
    assert_eq!(note.text, r#"<span style="color:#14B8A6">茶</span>"#);
    assert!(note.paper == Paper::Lemon && note.ink == Ink::Graphite);
    assert!(state.main.toolbar.menu == Menu::Closed);
    assert!(state.main.toolbar.selection_anchor.is_none());
}

#[test]
fn sticky_inline_styles_preserve_checklist_offsets_and_code_literals() {
    use crate::app::components::markdown_editor::Script;
    let mut source =
        String::from("<u>H<sub>2</sub>O</u> x<sup>2</sup>\n\n- [ ] `<u>原样</u>` ==重点==");
    let doc = markdown::Document::parse(&source);
    let line = &doc.lines[0];
    assert!(line.spans[0].underline && line.spans[1].underline);
    assert!(line.scripts.contains(&Some(Script::Sub)));
    assert!(line.scripts.contains(&Some(Script::Super)));
    assert_eq!(doc.first_line().as_deref(), Some("H2O x2"));
    assert_eq!(doc.lines[1].spans[0].text.as_ref(), "<u>原样</u>");
    assert!(!doc.lines[1].spans[0].underline);
    assert!(doc.lines[1].spans.last().unwrap().highlight.is_some());
    assert!(markdown::toggle(&mut source, 0));
    assert!(source.contains("- [x] `<u>原样</u>`"));
}

#[test]
fn sticky_tables_preserve_empty_cells_and_formatted_content() {
    let doc = markdown::Document::parse("| 名称 | 数量 |\n| --- | --- |\n| | <u>两份</u> |");
    assert_eq!(doc.lines.len(), 2);
    assert!(doc.lines[0].header);
    assert_eq!(doc.lines[0].cells, [1, 2]);
    assert_eq!(doc.lines[1].cells, [0, 1]);
    assert!(doc.lines[1].spans[0].underline);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn formatting_a_floating_note_updates_the_matching_editor_and_preview() {
    use markdown::{Command, Format};
    let mut state = State { sync: Sync::Ready, ..Default::default() };
    let _ = state.edit(Action::Create);
    let _ = state.edit(Action::Float(0));
    let id = state.window_id(0).unwrap();
    let _ = state.window_edit(id, text_editor::Action::Edit(text_editor::Edit::Insert('猫')));
    assert!(!state.document(0).lines[0].spans[0].underline);
    let _ = state.window_edit(id, text_editor::Action::SelectAll);
    let anchor = Some(iced::Point::new(90.0, 110.0));
    let _ = state.window_format(id, Command::SelectionBar(anchor));
    assert_eq!(state.windows[&id].toolbar.selection_anchor, anchor);
    assert!(state.main.toolbar.selection_anchor.is_none());
    let _ = state.window_format(id, Command::Apply(Format::Underline));
    assert!(state.windows[&id].toolbar.selection_anchor.is_none());
    assert_eq!(state.main.editor.text(), "<u>猫</u>");
    assert!(state.document(0).lines[0].spans[0].underline);
    let _ = state.window_preview(id);
    let _ = state.window_format(id, Command::Apply(Format::Italic));
    assert_eq!(state.board.notes[0].text, "<u>猫</u>");
}

#[test]
fn sticky_preview_renders_named_colors_and_restores_normal_text() {
    let doc = markdown::Document::parse(r#"<span style="color:red">中文 VPN</span> 正文"#);
    assert_eq!(doc.first_line().as_deref(), Some("中文 VPN 正文"));
    let spans = &doc.lines[0].spans;
    assert_eq!(spans[0].color, Some(iced::Color::from_rgb8(255, 0, 0)));
    assert_eq!(spans.last().unwrap().color, None);
}

#[test]
fn highlights_can_wrap_formatted_text_and_leave_unpaired_markers_visible() {
    let doc =
        markdown::Document::parse(r#"==<span style="color:#EF4444">**本周**</span>== 未闭合=="#);
    assert_eq!(doc.first_line().as_deref(), Some("本周 未闭合=="));
    let span = &doc.lines[0].spans[0];
    assert!(span.highlight.is_some());
    assert_eq!(span.color, Some(iced::Color::from_rgb8(239, 68, 68)));
    assert_eq!(span.font.unwrap().weight, iced::font::Weight::Bold);
}

#[test]
fn batch_moves_visible_cards_and_confirms_permanent_deletion() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    for ch in ['A', 'B', 'B'] {
        let _ = state.edit(Action::Create);
        let _ = state.edit(type_char(ch));
    }
    let _ = state.edit(Action::Search("b".into()));
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::CardMenu(Some((1, iced::Point::ORIGIN))));
    let _ = state.edit(Action::BatchMove(Folder::Trash));
    assert!(state.board.notes[2].folder == Folder::Board);
    let _ = state.edit(Action::Browse(Folder::Trash));
    assert_eq!(state.visible().len(), 2);
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::Batch(BatchCommand::Delete));
    let _ = state.edit(Action::Batch(BatchCommand::Cancel));
    let _ = state.edit(Action::Batch(BatchCommand::Confirm));
    assert_eq!(state.board.notes.len(), 3);
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::Batch(BatchCommand::Delete));
    let _ = state.edit(Action::Batch(BatchCommand::Confirm));
    assert_eq!(state.board.notes.len(), 1);
    assert_eq!(state.board.notes[0].text, "A");
    assert!(matches!(state.edits.as_slice(), [.., Edit::Delete(1), Edit::Delete(0)]));
}

#[test]
fn batch_right_click_outside_selection_and_mixed_folder_moves() {
    let mut state = State { sync: Sync::Ready, ..State::default() };
    for event in [
        Action::Create,
        Action::Move(Folder::Archive),
        Action::Create,
        Action::Create,
        Action::ShowAll,
        Action::Batch(BatchCommand::Toggle(0)),
        Action::CardMenu(Some((1, iced::Point::ORIGIN))),
    ] {
        let _ = state.edit(event);
    }
    assert_eq!(state.main.batch.selected.iter().copied().collect::<Vec<_>>(), [1]);
    let _ = state.edit(Action::Batch(BatchCommand::Invert));
    let _ = state.edit(Action::BatchMove(Folder::Archive));
    assert!(state.board.notes[0].folder == Folder::Archive);
    assert!(state.board.notes[1].folder == Folder::Board);
    assert!(state.board.notes[2].folder == Folder::Archive);
    assert!(!state.main.batch.active);
}

#[test]
fn note_diagram_keeps_source_and_does_not_change_following_blocks() {
    let doc = markdown::Document::parse(
        "~~~mermaid title\nflowchart TD\n A --> B\n~~~\n\n~~~rust\nlet x = 1;\n~~~\n\n正文",
    );
    assert_eq!(doc.lines[0].code_language.as_deref(), Some("mermaid"));
    let source = doc.lines[0].spans.iter().map(|s| s.text.as_ref()).collect::<String>();
    assert_eq!(source.trim_end(), "flowchart TD\n A --> B");
    assert_eq!(doc.lines[1].code_language.as_deref(), Some("rust"));
    assert_eq!(doc.lines[2].code_language, None);
}

#[cfg(unix)]
#[test]
fn inline_note_paths_exclude_code_blocks_and_blocked_link_labels() {
    let doc = markdown::Document::parse(concat!(
        "`/Users/test/中文 目录/` `~/skills/` `relative/file` [`/tmp/label`](file:///tmp/x)\n\n",
        "```\n/tmp/code\n```",
    ));
    let links: Vec<_> = doc.lines.iter().flat_map(|line| &line.spans)
        .filter_map(|span| span.link.as_deref())
        .collect();
    assert_eq!(links, ["/Users/test/中文 目录/", "~/skills/"]);
}

#[test]
fn quick_add_prepends_sticky_note_and_preserves_open_selection() {
    let mut app = App::new().0;
    let scope = preferences_scope(&gateway_client_endpoint());
    let mut state = State { sync: Sync::Ready, scope: Some(scope.clone()), ..State::default() };
    state.board.notes.push(Note {
        text: "原便签".into(),
        created: 10,
        modified: 10,
        folder: Folder::Board,
        ..Note::default()
    });
    state.documents.push(OnceCell::new());
    state.select(Some(0), true);
    app.resource_tabs.stickies = state;

    let created = gateway_desktop_settings::CreatedNote {
        revision: 1,
        note: Note {
            text: "来自回复的便签".into(),
            paper: Paper::Rose,
            created: 20,
            modified: 20,
            folder: Folder::Board,
            ..Note::default()
        },
    };
    let _ = update(&mut app, Action::QuickAdded(scope, Ok(created)));
    let state = &app.resource_tabs.stickies;
    assert_eq!(state.board.revision, 1);
    assert_eq!(state.board.notes.len(), 2);
    assert_eq!(state.board.notes[0].text, "来自回复的便签");
    assert_eq!(state.main.selected, Some(1));
    assert_eq!(state.main.editor.text(), "原便签");

    let _ = app.resource_tabs.stickies.edit(type_char('!'));
    assert!(app.resource_tabs.stickies.sync == Sync::Pending);
    let _ = quick_add(&mut app, "待保存时新增便签".into());
    let state = &app.resource_tabs.stickies;
    assert_eq!(state.board.notes.len(), 3);
    assert_eq!(state.board.notes[0].text, "待保存时新增便签");
    assert_eq!(state.main.selected, Some(2));
}
