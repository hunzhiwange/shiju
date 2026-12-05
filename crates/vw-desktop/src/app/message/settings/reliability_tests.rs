use super::*;

fn app() -> App { App::new().0 }

#[test]
fn reliability_changes_schedule_persistence_tasks() {
    let mut app = app();

    for message in [
        SettingsMessage::ReliabilityProviderRetriesChanged(3),
        SettingsMessage::ReliabilityChannelInitialBackoffSecsChanged(5),
        SettingsMessage::ReliabilitySave,
    ] {
        let task = update(&mut app, message);
        assert!(iced_runtime::task::into_stream(task.collect()).is_some());
    }
}
