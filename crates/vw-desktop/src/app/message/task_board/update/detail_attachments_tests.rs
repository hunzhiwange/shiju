use std::sync::Arc;

use crate::app::App;
use crate::app::message::{TaskBoardMessage, task_board};
use desktop_task_board::creation::{DraftAttachment, DraftAttachmentSource, PasteOutcome};
use desktop_task_board::detail::{
    AttachmentPasteTarget, AttachmentUploadResult, CommentEditorMenuAction, CommentTarget, Event,
    Operation, PromptInsertTarget,
};
use desktop_task_model::Task;
use iced::widget::text_editor;
use serde_json::json;
use vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto;

fn detail_fixture() -> App {
    let (mut app, _) = App::new();
    let mut task = Task::new(42);
    task.prompt = "初始正文".into();
    app.navigation_tabs.project_path = Some("/project".into());
    app.task_board.detail.project = "/project".into();
    app.task_board.detail.task_id = task.id.clone();
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.detail.data = Some(
        serde_json::from_value(json!({
            "created_at_ms": 1,
            "updated_at_ms": 1,
            "reply_agent": "profile:main",
            "reply_session": "missing",
            "collaboration": {
                "comments": [
                    {
                        "id": "comment-1",
                        "author": "user",
                        "body": "第一条评论",
                        "created_at_ms": 1
                    }
                ]
            }
        }))
        .unwrap(),
    );
    app
}

#[test]
fn detail_drop_and_paste_support_comment_remark_and_prompt_attachments() {
    let mut app = detail_fixture();
    let reply_target = CommentTarget::Reply("comment-1".into());
    app.task_board.detail.collapsed_comment_threads.insert("comment-1".into());

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::DropAttachment {
            target: AttachmentPasteTarget::Comment(reply_target.clone()),
            path: "/tmp/评论截图.png".into(),
        }),
    );
    assert!(!app.task_board.detail.collapsed_comment_threads.contains("comment-1"));
    assert!(app.task_board.detail.comment_drafts.contains_key(&reply_target));
    assert_eq!(app.task_board.detail.pending_dropped_uploads.len(), 1);
    assert!(!app.task_board.detail.can_collapse_comment(&reply_target));

    app.task_board.detail.pending_dropped_uploads.clear();
    app.task_board.detail.drop_flush_scheduled = false;

    let remark_target = CommentTarget::Task;
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::ExpandComment(remark_target.clone())),
    );
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::OpenCommentEditorMenu(
            remark_target.clone(),
            iced::Point::new(8.0, 8.0),
        )),
    );
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::CommentEditorMenu(
            remark_target.clone(),
            CommentEditorMenuAction::Paste,
        )),
    );
    let (paste_req, active_target) =
        app.task_board.detail.pending_paste.clone().expect("remark paste started");
    assert_eq!(active_target, AttachmentPasteTarget::Comment(remark_target.clone()));
    assert!(!app.task_board.detail.can_collapse_comment(&remark_target));

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteResolved {
            editor: Some(AttachmentPasteTarget::Comment(remark_target.clone())),
            request: paste_req,
            target: AttachmentPasteTarget::Comment(remark_target.clone()),
            outcome: PasteOutcome::Text("备注文本内容".into()),
        }),
    );
    assert_eq!(
        app.task_board.detail.comment_drafts[&remark_target].body.text().trim(),
        "备注文本内容"
    );

    let upload_req = 701;
    app.task_board.detail.request = Some((upload_req, Operation::UploadAttachment));
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::AttachmentUploadFinished {
            request: upload_req,
            target: Some(remark_target.clone()),
            prompt_insert: None,
            result: Ok(AttachmentUploadResult {
                uploaded: vec![AgentSchedulerTaskAttachmentDto {
                    id: "att-remark-1".into(),
                    name: "备注附件.pdf".into(),
                    size_bytes: 512,
                }],
                failures: Vec::new(),
            }),
        }),
    );
    assert_eq!(
        app.task_board.detail.comment_drafts[&remark_target].file_ids,
        vec!["att-remark-1".to_string()]
    );

    let _ = task_board::update(&mut app, TaskBoardMessage::Detail(Event::StartPromptEdit));
    app.task_board.detail.prompt_draft.as_mut().unwrap().body = text_editor::Content::new();
    let prompt_upload_req = 702;
    app.task_board.detail.request = Some((prompt_upload_req, Operation::UploadAttachment));
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::AttachmentUploadFinished {
            request: prompt_upload_req,
            target: None,
            prompt_insert: Some(PromptInsertTarget::Modal),
            result: Ok(AttachmentUploadResult {
                uploaded: vec![
                    AgentSchedulerTaskAttachmentDto {
                        id: "att-body-img".into(),
                        name: "正文架构图.png".into(),
                        size_bytes: 1024,
                    },
                    AgentSchedulerTaskAttachmentDto {
                        id: "att-body-doc".into(),
                        name: "正文规范.pdf".into(),
                        size_bytes: 2048,
                    },
                ],
                failures: Vec::new(),
            }),
        }),
    );
    assert_eq!(
        app.task_board.detail.prompt_draft.as_ref().unwrap().body.text(),
        "![正文架构图.png](attachment:att-body-img)"
    );
    assert_eq!(app.task_board.detail.data.as_ref().unwrap().attachments.len(), 3);

    app.task_board.detail.prompt_draft = None;
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteIntoTarget(AttachmentPasteTarget::TaskBody)),
    );
    let (body_paste_req, _) =
        app.task_board.detail.pending_paste.clone().expect("task body paste started");
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteResolved {
            editor: None,
            request: body_paste_req,
            target: AttachmentPasteTarget::TaskBody,
            outcome: PasteOutcome::Text("只读页面忽略纯文本".into()),
        }),
    );
    assert_eq!(app.task_board.task_board_viewing_logs.as_ref().unwrap().prompt, "初始正文");

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteIntoTarget(AttachmentPasteTarget::TaskBody)),
    );
    let (body_img_req, _) =
        app.task_board.detail.pending_paste.clone().expect("task body attachment paste started");
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteResolved {
            editor: None,
            request: body_img_req,
            target: AttachmentPasteTarget::TaskBody,
            outcome: PasteOutcome::Attachments {
                files: vec![DraftAttachment {
                    id: "draft-body-1".into(),
                    name: "clipboard-1.png".into(),
                    size_bytes: 64,
                    source: DraftAttachmentSource::Bytes(Arc::from([1u8, 2, 3].as_slice())),
                }],
                failures: Vec::new(),
            },
        }),
    );
    assert!(matches!(app.task_board.detail.request, Some((_, Operation::UploadAttachment))));
}

#[test]
fn inline_paste_opens_collapsed_remark_only_after_receiving_an_attachment() {
    let mut app = detail_fixture();
    app.task_board.work_detail_inline = true;
    let target = AttachmentPasteTarget::Comment(CommentTarget::Task);
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteAtPointer { target: target.clone(), editor: None }),
    );
    let (request, pending_target) = app.task_board.detail.pending_paste.clone().unwrap();
    assert_eq!(pending_target, target);
    assert!(!app.task_board.detail.comment_drafts.contains_key(&CommentTarget::Task));

    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::PasteResolved {
            editor: None,
            request,
            target,
            outcome: PasteOutcome::Attachments {
                files: vec![DraftAttachment {
                    id: "remark-image".into(),
                    name: "clipboard-1.png".into(),
                    size_bytes: 3,
                    source: DraftAttachmentSource::Bytes(Arc::from([1u8, 2, 3].as_slice())),
                }],
                failures: Vec::new(),
            },
        }),
    );
    assert!(app.task_board.detail.comment_drafts.contains_key(&CommentTarget::Task));
    assert!(matches!(app.task_board.detail.request, Some((_, Operation::UploadAttachment))));
}

#[test]
fn paste_over_collapsed_thread_keeps_text_in_remark_and_opens_reply_for_image() {
    let mut app = detail_fixture();
    let id = "comment-1".to_owned();
    let reply = CommentTarget::Reply(id.clone());
    let target = AttachmentPasteTarget::Comment(reply.clone());
    let editor = Some(AttachmentPasteTarget::Comment(CommentTarget::Task));
    app.task_board.detail.collapsed_comment_threads.insert(id.clone());
    let _ = task_board::update(
        &mut app,
        TaskBoardMessage::Detail(Event::ExpandComment(CommentTarget::Task)),
    );
    let paste = |app: &mut App, outcome| {
        let _ = task_board::update(
            app,
            TaskBoardMessage::Detail(Event::PasteAtPointer {
                target: target.clone(),
                editor: editor.clone(),
            }),
        );
        let (request, pending) = app.task_board.detail.pending_paste.clone().unwrap();
        assert_eq!(pending, target);
        let _ = task_board::update(
            app,
            TaskBoardMessage::Detail(Event::PasteResolved {
                request,
                target: pending,
                editor: editor.clone(),
                outcome,
            }),
        );
    };
    paste(&mut app, PasteOutcome::Text("备注内容".into()));
    assert!(app.task_board.detail.collapsed_comment_threads.contains(&id));
    assert!(!app.task_board.detail.comment_drafts.contains_key(&reply));
    assert_eq!(
        app.task_board.detail.comment_drafts[&CommentTarget::Task].body.text().trim(),
        "备注内容"
    );

    paste(
        &mut app,
        PasteOutcome::Attachments {
            files: vec![DraftAttachment {
                id: "reply-image".into(),
                name: "clipboard-1.png".into(),
                size_bytes: 3,
                source: DraftAttachmentSource::Bytes(Arc::from([1u8, 2, 3].as_slice())),
            }],
            failures: Vec::new(),
        },
    );
    assert!(!app.task_board.detail.collapsed_comment_threads.contains(&id));
    assert!(app.task_board.detail.comment_drafts.contains_key(&reply));
    assert!(matches!(app.task_board.detail.request, Some((_, Operation::UploadAttachment))));
}
