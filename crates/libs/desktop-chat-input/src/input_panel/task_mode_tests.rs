use super::reasoning_selector::{
    model_reasoning_effort_options, reasoning_effort_label, reasoning_effort_options,
};
use vw_api_chat_identity::ReasoningEffortDto;
#[test]
fn task_mode_reasoning_effort_option_displays_every_shared_label() {
    let cases = [
        (None, "最低"),
        (Some(ReasoningEffortDto::None), "None"),
        (Some(ReasoningEffortDto::Low), "Low"),
        (Some(ReasoningEffortDto::Medium), "Medium"),
        (Some(ReasoningEffortDto::High), "High"),
        (Some(ReasoningEffortDto::Xhigh), "Xhigh"),
        (Some(ReasoningEffortDto::Max), "Max"),
    ];

    for (effort, expected) in cases {
        assert_eq!(reasoning_effort_label(effort), expected);
    }
}
#[test]
fn task_mode_reasoning_effort_handles_missing_and_claude_agents() {
    assert_eq!(model_reasoning_effort_options(&[], "auto"), vec![None]);
    assert_eq!(
        reasoning_effort_options(" CLAUDE-CODE ").to_vec(),
        vec![None, Some(ReasoningEffortDto::High), Some(ReasoningEffortDto::Max),]
    );
}
#[test]
fn task_mode_reasoning_effort_uses_shared_agent_fallback_options() {
    assert_eq!(
        reasoning_effort_options("codex").to_vec(),
        vec![
            None,
            Some(ReasoningEffortDto::None),
            Some(ReasoningEffortDto::Low),
            Some(ReasoningEffortDto::Medium),
            Some(ReasoningEffortDto::High),
            Some(ReasoningEffortDto::Xhigh),
        ]
    );
    assert_eq!(reasoning_effort_options("unknown").to_vec(), vec![None]);
}
#[test]
fn task_mode_reasoning_effort_accepts_codex_cli_alias() {
    assert_eq!(
        reasoning_effort_options(" CoDeX CLI ").to_vec(),
        vec![
            None,
            Some(ReasoningEffortDto::None),
            Some(ReasoningEffortDto::Low),
            Some(ReasoningEffortDto::Medium),
            Some(ReasoningEffortDto::High),
            Some(ReasoningEffortDto::Xhigh),
        ]
    );
}
