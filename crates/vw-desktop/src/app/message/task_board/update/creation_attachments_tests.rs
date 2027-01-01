use std::sync::Arc;

use crate::app::App;
use crate::app::i18n::I18n;
use crate::app::message::{TaskBoardMessage, task_board};
use desktop_task_board::creation::{DraftAttachment, DraftAttachmentSource, Event, PasteOutcome};
use desktop_task_board::detail::{PromptContextMenuEvent, PromptEditorEvent};
use vw_api_agent_scheduler::MAX_TASK_ATTACHMENTS;

use super::{
    encode_clipboard_image, inspect_paths, next_clipboard_image_name, rewrite_prompt_attachment_ids,
};

#[test]
fn inspect_paths_validates_deduplicates_and_enforces_remaining_limit() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("notes.txt");
    let second = dir.path().join("中文说明.md");
    std::fs::write(&first, b"hello").unwrap();
    std::fs::write(&second, b"world!").unwrap();

    let i18n = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let (accepted, failures) =
        inspect_paths(vec![first.clone(), first.clone(), second.clone()], &[], 2, i18n).unwrap();
    assert!(failures.is_empty());
    assert_eq!(accepted.len(), 2);
    assert_eq!(accepted[0].name, "notes.txt");
    assert_eq!(accepted[0].size_bytes, 5);
    assert_eq!(accepted[1].name, "中文说明.md");
    assert_eq!(accepted[1].size_bytes, 6);

    let existing = match &accepted[0].source {
        DraftAttachmentSource::LocalPath(path) => vec![path.clone()],
        DraftAttachmentSource::Bytes(_) => panic!("expected local path"),
    };
    let (deduped, failures) =
        inspect_paths(vec![first, second.clone()], &existing, 1, i18n).unwrap();
    assert!(failures.is_empty());
    assert_eq!(deduped.len(), 1);
    assert_eq!(deduped[0].name, "中文说明.md");

    let missing = dir.path().join("missing.txt");
    let (accepted, failures) = inspect_paths(vec![missing], &[], 2, i18n).unwrap();
    assert!(accepted.is_empty());
    assert_eq!(failures.len(), 1);

    let third = dir.path().join("extra.txt");
    std::fs::write(&third, b"x").unwrap();
    assert!(inspect_paths(vec![second, third], &[], 1, i18n).is_err());
}

#[test]
fn encode_clipboard_image_assigns_sequential_png_names_and_checks_capacity() {
    let i18n = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let first = match encode_clipboard_image(1, 1, &[12, 34, 56, 255], &[], i18n) {
        PasteOutcome::Attachments { mut files, failures } => {
            assert!(failures.is_empty());
            files.pop().unwrap()
        }
        other => panic!("unexpected paste outcome: {other:?}"),
    };
    assert_eq!(first.name, "clipboard-1.png");
    assert!(first.size_bytes > 0);
    assert!(matches!(first.source, DraftAttachmentSource::Bytes(_)));

    assert_eq!(next_clipboard_image_name(std::slice::from_ref(&first)), "clipboard-2.png");

    let invalid = encode_clipboard_image(2, 2, &[0, 0, 0], &[], i18n);
    assert!(matches!(invalid, PasteOutcome::Error(_)));

    let full: Vec<DraftAttachment> = (0..MAX_TASK_ATTACHMENTS)
        .map(|index| DraftAttachment {
            id: format!("id-{index}"),
            name: format!("file-{index}.txt"),
            size_bytes: 1,
            source: DraftAttachmentSource::Bytes(Arc::from([1u8].as_slice())),
        })
        .collect();
    assert!(matches!(
        encode_clipboard_image(1, 1, &[0, 0, 0, 255], &full, i18n),
        PasteOutcome::Error(_)
    ));
}

#[test]
fn prompt_selection_bar_formats_only_selected_text_and_preserves_undo() {
    use desktop_editor::components::markdown_editor::MarkdownFormat;
    use desktop_task_board::detail::PromptToolbarMenu;
    use iced::widget::text_editor::{Action, Edit};

    let (mut app, _) = App::new();
    app.task_board.task_board_create_modal_open = true;
    let send = |app: &mut App, event| {
        let _ = task_board::update(app, TaskBoardMessage::FormPrompt(event));
    };
    let anchor = Some(PromptToolbarMenu::Selection(iced::Point::new(90.0, 80.0)));
    send(&mut app, PromptEditorEvent::Edit(Action::Edit(Edit::Insert('茶'))));
    send(&mut app, PromptEditorEvent::SetMenu(anchor));
    assert!(app.task_board.form_prompt.toolbar_menu.is_none());
    send(&mut app, PromptEditorEvent::Edit(Action::SelectAll));
    send(&mut app, PromptEditorEvent::SetMenu(anchor));
    assert_eq!(app.task_board.form_prompt.toolbar_menu, anchor);
    assert_eq!(app.task_board.task_board_draft.prompt, "茶");
    send(&mut app, PromptEditorEvent::Format(MarkdownFormat::Bold));
    assert!(app.task_board.form_prompt.toolbar_menu.is_none());
    assert_eq!(app.task_board.task_board_draft.prompt, "**茶**");
    send(&mut app, PromptEditorEvent::ContextMenu(PromptContextMenuEvent::Undo));
    assert_eq!(app.task_board.task_board_draft.prompt, "茶");
}

#[test]
fn form_prompt_history_syncs_draft_and_editor_with_or_without_an_open_menu() {
    use iced::widget::text_editor::{Action, Edit};

    let (mut app, _) = App::new();
    app.task_board.task_board_create_modal_open = true;
    let send = |app: &mut App, event| {
        let _ = task_board::update(app, TaskBoardMessage::FormPrompt(event));
        assert_eq!(app.task_board.task_board_draft.prompt, app.task_board.task_board_prompt_editor.text());
    };
    let insert = |c| PromptEditorEvent::Edit(Action::Edit(Edit::Insert(c)));
    let menu = PromptEditorEvent::ContextMenu;
    send(&mut app, insert('甲'));
    send(&mut app, menu(PromptContextMenuEvent::Open(iced::Point::ORIGIN)));
    send(&mut app, menu(PromptContextMenuEvent::Undo));
    assert!(!app.task_board.form_prompt.context_menu.menu.open);
    assert!(app.task_board.task_board_draft.prompt.is_empty());
    send(&mut app, menu(PromptContextMenuEvent::Redo));
    assert_eq!(app.task_board.task_board_draft.prompt, "甲");
    send(&mut app, menu(PromptContextMenuEvent::Undo));
    send(&mut app, insert('乙'));
    send(&mut app, menu(PromptContextMenuEvent::Redo));
    assert_eq!(app.task_board.task_board_draft.prompt, "乙");
}

#[test]
fn creation_paste_drop_and_remove_attachment_update_draft_state_and_inline_image_markdown() {
    let (mut app, _) = App::new();
    app.task_board.task_board_create_modal_open = true;

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::FormPrompt(PromptEditorEvent::ContextMenu(PromptContextMenuEvent::Open(
            iced::Point::new(10.0, 10.0),
        ))),
    );
    assert!(app.task_board.form_prompt.context_menu.menu.open);

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::FormPrompt(PromptEditorEvent::ContextMenu(PromptContextMenuEvent::Paste)),
    );
    assert!(!app.task_board.form_prompt.context_menu.menu.open);
    let generation = app.task_board.create.attachment_request.expect("paste request started");

    let image_attachment = DraftAttachment {
        id: "draft-1".into(),
        name: "clipboard-1.png".into(),
        size_bytes: 128,
        source: DraftAttachmentSource::Bytes(Arc::from([1u8, 2, 3].as_slice())),
    };
    let doc_attachment = DraftAttachment {
        id: "draft-2".into(),
        name: "需求文档.pdf".into(),
        size_bytes: 256,
        source: DraftAttachmentSource::Bytes(Arc::from([4u8, 5, 6].as_slice())),
    };
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::PasteResolved {
            generation,
            outcome: PasteOutcome::Attachments {
                files: vec![image_attachment, doc_attachment],
                failures: Vec::new(),
            },
        }),
    );
    assert!(app.task_board.create.attachment_request.is_none());
    assert_eq!(app.task_board.create.attachments.len(), 2);
    assert_eq!(app.task_board.task_board_draft.prompt, "![clipboard-1.png](attachment:draft-1)");

    app.task_board.create.attachment_request = Some(generation + 1);
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::PasteAttachmentsOnlyResolved {
            generation: generation + 1,
            outcome: PasteOutcome::Text("未聚焦编辑器时忽略纯文本".into()),
        }),
    );
    assert_eq!(app.task_board.task_board_draft.prompt, "![clipboard-1.png](attachment:draft-1)");

    app.task_board.create.attachment_request = Some(generation + 2);
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::PasteResolved {
            generation: generation + 2,
            outcome: PasteOutcome::Text("\n补充说明".into()),
        }),
    );
    assert_eq!(
        app.task_board.task_board_draft.prompt,
        "![clipboard-1.png](attachment:draft-1)\n补充说明"
    );

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::DropAttachment("/tmp/a.png".into())),
    );
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::DropAttachment("/tmp/b.pdf".into())),
    );
    assert_eq!(app.task_board.create.pending_dropped_paths.len(), 2);
    assert!(app.task_board.create.drop_flush_scheduled);

    app.task_board.create.attachment_request = Some(generation + 3);
    let dropped_img = DraftAttachment {
        id: "draft-3".into(),
        name: "拖入截图.png".into(),
        size_bytes: 64,
        source: DraftAttachmentSource::Bytes(Arc::from([7u8].as_slice())),
    };
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::DroppedAttachmentsInspected {
            generation: generation + 3,
            result: Ok((vec![dropped_img], Vec::new())),
        }),
    );
    assert!(app.task_board.task_board_draft.prompt.contains("![拖入截图.png](attachment:draft-3)"));

    let rewritten = rewrite_prompt_attachment_ids(
        &app.task_board.task_board_draft.prompt,
        &[("draft-1".into(), "server-uuid-1".into()), ("draft-3".into(), "server-uuid-3".into())],
    );
    assert!(rewritten.contains("![clipboard-1.png](attachment:server-uuid-1)"));
    assert!(rewritten.contains("![拖入截图.png](attachment:server-uuid-3)"));

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Creation(Event::RemoveAttachment("draft-1".into())),
    );
    assert_eq!(app.task_board.create.attachments.len(), 2);
}
