use super::*;
use vw_api_acp_model::native_options::*;

fn native(id: &str) -> ReplyDraft {
    let mut reply = ReplyDraft {
        directory: Some(Box::new(Directory {
            agents: vec![],
            references: vec![],
            unavailable: vec![],
            session: None,
            execution: Some(AiDirectory {
                agents: vec![],
                selected: AiAgent { id: "agent".into(), label: "agent".into() },
                acp_backend: Some("backend".into()),
                acp_sources: None,
                models: None,
                default_model: None,
            }),
        })),
        ..Default::default()
    };
    reply.model.model =
        Some(AcpSessionModelSelection { source: AcpModelSource::CliLocal, ..Default::default() });
    reply.model.restore_native(Some(AcpNativeSelection {
        backend: "backend".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Model,
            value: AcpNativeValue::Select(id.into()),
        }],
    }));
    reply
}

#[test]
fn acp_native_24_reply_drafts_keep_raw_choices_across_popup_and_file_changes() {
    let mut first = CommentDraft { reply: native("模型 / A"), ..Default::default() };
    let second = native("模型 / B");
    let before = first.reply.options();
    first.reply.close_popups();
    first.file_ids.push("file".into());
    assert_eq!(first.reply.options(), before);
    assert_ne!(before, second.options());
    assert_eq!(before.acp_native_selection.as_ref(), first.reply.model.acp_native_selection());
    assert!(before.model.is_none() && before.reasoning_effort.is_none());
    assert!(!first.reply.settings_valid("agent"));
}

#[test]
fn acp_native_24_client_source_never_sends_native_values() {
    let mut draft = native("a/b");
    draft.model.model = Some(AcpSessionModelSelection::default());
    assert!(draft.options().acp_native_selection.is_none());
}
