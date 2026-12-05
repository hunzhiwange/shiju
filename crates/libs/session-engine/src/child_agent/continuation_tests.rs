use super::*;

fn followup(prompt: &str) -> ChildAgentFollowup {
    ChildAgentFollowup { prompt: prompt.into(), scope: None }
}

#[tokio::test]
async fn agcollab_followup_reuses_session_with_new_turn() {
    let coordinator = ChildAgentCoordinator::new(128);
    coordinator.register("parent", "child", "worker", "first").unwrap();
    let mut receiver = coordinator.attach_continuation("child");
    coordinator.mark_succeeded("parent", "child", "first result").unwrap();
    coordinator.followup_task("parent", "child", followup("second")).unwrap();
    let prompt = receiver.recv().await.unwrap().prompt;
    let old_token = coordinator.turn_cancellation("child").unwrap();
    coordinator.begin_followup("parent", "child", &prompt).unwrap();
    assert!(old_token.is_cancelled());
    assert!(!coordinator.turn_cancellation("child").unwrap().is_cancelled());
    let tasks = coordinator.snapshots("parent", &["child".into()]).unwrap();
    assert_eq!(tasks[0].child_session_id, "child");
    assert_eq!(tasks[0].turn, 2);
    assert!(!coordinator.finish_turn("parent", "child", 1, Some("stale".into()), None).unwrap());
    assert_eq!(tasks[0].output, None);
    assert_eq!(tasks[0].state, ChildAgentTaskState::Running);
    assert!(coordinator.followup_task("stranger", "child", followup("bad")).is_err());
    coordinator.cancel("parent", "child").unwrap();
    assert!(coordinator.followup_task("parent", "child", followup("bad")).is_err());
}

#[test]
fn agcollab_followup_rejects_missing_runtime() {
    let coordinator = ChildAgentCoordinator::new(128);
    coordinator.register("parent", "child", "worker", "first").unwrap();
    assert!(coordinator.followup_task("parent", "child", followup("second")).is_err());
}

#[tokio::test]
async fn pending_followups_match_persisted_messages_by_id_and_expire_with_their_turn() {
    use session_port::child_agent::{ChildAgentRunResult, ChildAgentTerminalState};

    let coordinator = ChildAgentCoordinator::new(8);
    coordinator.register("parent", "child", "worker", "first").unwrap();
    let mut receiver = coordinator.attach_continuation("child");
    for _ in 0..2 {
        coordinator.followup_task("parent", "child", followup("same message")).unwrap();
    }
    assert!(coordinator.pending_followup_messages("other", "child").is_empty());
    let queued = coordinator.pending_followup_messages("parent", "child");
    assert_eq!(queued.len(), 2);
    assert!(queued.iter().all(|message| message.prompt() == "same message"));

    let scope = receiver.recv().await.unwrap().scope.unwrap();
    scope(Box::pin(async {
        record_followup_user_message("other-child", "unrelated");
        record_followup_user_message("child", "stored-first");
        Ok(ChildAgentRunResult {
            child_session_id: "child".into(),
            terminal_state: ChildAgentTerminalState::Succeeded,
            output: None,
            error: None,
        })
    }))
    .await
    .unwrap();
    assert!(queued[0].is_in_history(&[Some("stored-first".into())]));
    assert!(!queued[0].is_in_history(&[Some("unrelated".into())]));
    assert!(!queued[1].is_in_history(&[Some("stored-first".into())]));
    // Holding a history snapshot cannot keep a completed queue item visible to later reads.
    assert_eq!(coordinator.pending_followup_messages("parent", "child").len(), 1);
    drop(receiver);
    assert!(coordinator.pending_followup_messages("parent", "child").is_empty());
}

#[tokio::test]
async fn interrupt_targets_one_turn_and_keeps_the_followup_runtime() {
    let coordinator = ChildAgentCoordinator::new(128);
    let lifetime = coordinator.register("parent", "child", "worker", "first").unwrap();
    let mut receiver = coordinator.attach_continuation("child");
    let first_turn = coordinator.turn_cancellation("child").unwrap();
    assert_eq!(coordinator.interaction("parent", "child"), Some((1, true, true)));
    assert!(coordinator.interrupt_turn("other", "child", 1).is_err());
    assert!(coordinator.interrupt_turn("parent", "child", 1).unwrap());
    assert!(first_turn.is_cancelled());
    assert!(!lifetime.is_cancelled());
    assert!(!coordinator.interrupt_turn("parent", "child", 1).unwrap());

    coordinator.followup_task("parent", "child", followup("second")).unwrap();
    coordinator.finish_interrupted_turn("parent", "child", 1).unwrap();
    let task = coordinator.snapshot("parent", "child").unwrap();
    assert_eq!(task.state, ChildAgentTaskState::Cancelled);
    let prompt = receiver.recv().await.unwrap().prompt;
    coordinator.begin_followup("parent", "child", &prompt).unwrap();
    assert_eq!(coordinator.interaction("parent", "child"), Some((2, true, true)));
    assert!(!coordinator.interrupt_turn("parent", "child", 1).unwrap());
    assert!(!coordinator.turn_cancellation("child").unwrap().is_cancelled());

    coordinator.cancel("parent", "child").unwrap();
    assert!(lifetime.is_cancelled());
    assert_eq!(coordinator.interaction("parent", "child"), Some((2, false, false)));
}
