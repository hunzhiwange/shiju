//! Native process acceptance driver. Keep the runner and its history private.
use super::{ActiveRunner, GatewayUiRuntime, TerminalMode, V3GatewayApp, startup, terminal};
use cli_gateway_transport::gateway::GatewaySessionSeed;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use vw_api_session::CollaborationStatus;
use vw_gateway_client::GatewayEndpoint;

/// Resume an existing parent or submit a fresh command through the keyboard loop.
pub fn terminal_turn(
    root: &Path,
    port: u16,
    pairing: &str,
    parent: Option<&str>,
    command: &str,
) -> serde_json::Value {
    let runtime = GatewayUiRuntime::from_endpoint(
        GatewayEndpoint::new("127.0.0.1", port)
            .with_auth(vw_gateway_client::GatewayAuth { skey: Some(pairing.into()) }),
        GatewaySessionSeed::new(root.to_owned()).with_id(parent.map(str::to_owned)),
    )
    .unwrap();
    let state = match parent {
        Some(id) => startup::load_resumed_state(&runtime, id).unwrap(),
        None => startup::initial_tui_state(&runtime),
    };
    let mut app = V3GatewayApp::new_with_terminal_mode(runtime, state, TerminalMode::Alternate);
    let mut runner = ActiveRunner::new();
    let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    let event = |app: &mut V3GatewayApp, runner: &mut ActiveRunner, e| {
        terminal::apply_ready_terminal_events(app, runner, e, || Ok(None)).unwrap();
    };
    if parent.is_none() {
        event(&mut app, &mut runner, Event::Paste(command.into()));
        app.widget_mut().flush_paste_burst_if_due(Instant::now() + Duration::from_secs(1));
        event(&mut app, &mut runner, key(KeyCode::Enter));
    }
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if parent.is_some() {
            app.poll_collaboration_history();
        }
        runner.drain(&mut app);
        if let Some((_, snapshot)) = app.bridge.collaboration_runs.last()
            && snapshot.run.status == CollaborationStatus::Succeeded
        {
            let result = serde_json::to_value(snapshot).unwrap();
            assert_eq!(app.bridge.collaboration_runs.len(), 1);
            let transcript =
                app.transcript_lines(120, true).iter().map(ToString::to_string).collect::<String>();
            assert!(transcript.contains("craft43"));
            event(&mut app, &mut runner, key(KeyCode::F(6)));
            assert!(app.widget().has_overlay());
            event(&mut app, &mut runner, key(KeyCode::Esc));
            return result;
        }
        assert!(Instant::now() < deadline, "terminal did not project successful run");
        std::thread::sleep(Duration::from_millis(15));
    }
}
