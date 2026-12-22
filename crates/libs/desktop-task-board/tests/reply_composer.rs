use desktop_task_board::creation::{AiAgent, AiDirectory};
use desktop_task_board::detail::reply::{Directory, Reference, ReferenceKind};
use desktop_task_board::detail::{CommentDelivery, CommentDraft, State};
use iced::widget::text_editor::Content;
use serde_json::json;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskReplyMode as Mode, AgentSchedulerTaskReplySession as Session,
    AgentSchedulerTaskReplyTarget as Target,
};

fn discussion() -> (State, CommentDraft) {
    let state = State {
        data: Some(
            serde_json::from_value(json!({
                "created_at_ms": 1, "updated_at_ms": 1, "reply_agent": "profile:main",
                "reply_session": "missing", "collaboration": {},
            }))
            .unwrap(),
        ),
        ..Default::default()
    };
    let draft = CommentDraft { body: Content::with_text("Follow up"), ..Default::default() };
    (state, draft)
}

#[test]
fn task_reply_composer_uses_session_defaults_and_explicit_comment_only() {
    let (mut state, mut draft) = discussion();
    assert!(!state.is_comment_only(&draft));
    assert_eq!(state.comment_delivery(&draft).unwrap().mode, Mode::Start);
    state.data.as_mut().unwrap().reply_session = Session::Busy;
    assert!(!state.is_comment_only(&draft));
    assert_eq!(state.comment_delivery(&draft).unwrap().mode, Mode::Queue);
    state.data.as_mut().unwrap().reply_session = Session::Unavailable;
    assert!(state.is_comment_only(&draft));
    state.data.as_mut().unwrap().reply_session = Session::Busy;
    draft.delivery = CommentDelivery::CommentOnly;
    assert!(state.is_comment_only(&draft));
    assert!(state.comment_delivery(&draft).is_none());
    assert!(state.can_post(&draft));
}

#[test]
fn task_reply_composer_scopes_options_and_restart_to_the_selected_agent() {
    let (mut state, mut draft) = discussion();
    let worker = AiAgent { id: "worker".into(), label: "Worker".into() };
    let agent = "profile:worker".to_owned();
    draft.delivery = CommentDelivery::Restart("active-turn".into());
    draft.reply.agent = Some(agent.clone());
    draft.reply.loaded_agent = Some(agent.clone());
    draft.reply.resources.tool_ids = Some(vec![]);
    draft.reply.resources.skill_ids = Some(vec!["review".into()]);
    draft.reply.directory = Some(Box::new(Directory {
        agents: vec![worker.clone()],
        execution: Some(AiDirectory {
            agents: vec![],
            selected: worker,
            default_model: None,
            acp_backend: None,
            acp_sources: None,
            models: None,
        }),
        references: vec![Reference {
            id: "review".into(),
            label: "Review".into(),
            description: String::new(),
            kind: ReferenceKind::Skill,
        }],
        unavailable: vec![],
        session: Some(Target {
            agent: Some(agent.clone()),
            session: Session::Busy,
            active_turn_id: Some("active-turn".into()),
        }),
    }));
    state.data.as_mut().unwrap().reply_active_turn_id = Some("unrelated-default-turn".into());
    assert!(state.can_post(&draft));
    let send = state.comment_delivery(&draft).unwrap();
    assert_eq!(send.agent, agent);
    assert_eq!(send.mode, Mode::Restart);
    assert_eq!(send.active_turn_id.as_deref(), Some("active-turn"));
    let options = send.execution.unwrap();
    assert_eq!(options.tool_ids, Some(vec![]));
    assert_eq!(options.skill_ids, Some(vec!["review".into()]));

    let directory = draft.reply.directory.as_mut().unwrap();
    directory.session.as_mut().unwrap().active_turn_id = Some("new-turn".into());
    assert!(!state.can_post(&draft));
    draft.delivery = CommentDelivery::Agent;
    assert!(state.can_post(&draft));
    draft.reply.directory.as_mut().unwrap().references.clear();
    assert!(!state.can_post(&draft));
    assert_eq!(draft.body.text().trim(), "Follow up");
    draft.delivery = CommentDelivery::CommentOnly;
    assert!(state.can_post(&draft));
    assert!(state.comment_delivery(&draft).is_none());
}
