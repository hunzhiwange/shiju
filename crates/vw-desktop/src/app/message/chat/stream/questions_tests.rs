#![allow(unused_must_use)]
#[test]
fn questions_tests_module_is_wired() {
    assert!(module_path!().ends_with("questions_tests"));
}

#[test]
fn question_poll_tick_schedules_gateway_refresh() {
    let task = super::handle_question_poll_tick();

    assert!(iced_runtime::task::into_stream(task.collect()).is_some());
}

#[test]
fn reply_and_reject_results_accept_success_and_error_outcomes() {
    let _success_reply = super::handle_question_reply_submitted(Ok(()));
    let _failed_reply = super::handle_question_reply_submitted(Err("reply failed".to_string()));
    let _success_reject = super::handle_question_rejected(Ok(()));
    let _failed_reject = super::handle_question_rejected(Err("reject failed".to_string()));
}
