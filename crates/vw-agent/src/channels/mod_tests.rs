use super::*;

#[test]
fn root_module_reexports_core_channel_types() {
    fn assert_channel<T: Channel>(_channel: &T) {}

    let channel = CliChannel::new();
    let message = SendMessage::with_subject("hello", "stdout", "subject")
        .in_thread(Some("thread-1".to_string()));

    assert_channel(&channel);
    assert_eq!(channel.name(), "cli");
    assert_eq!(message.content, "hello");
    assert_eq!(message.recipient, "stdout");
    assert_eq!(message.subject.as_deref(), Some("subject"));
    assert_eq!(message.thread_ts.as_deref(), Some("thread-1"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_channel_reexports_are_constructible() {
    fn assert_channel<T: Channel>(_channel: &T) {}

    assert_channel(&DingTalkChannel::new("client-id".into(), "secret".into(), vec![]));
    assert_channel(&WeComChannel::new("bot-id".into(), "secret".into()));
}
