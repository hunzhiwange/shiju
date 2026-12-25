use std::{
    io,
    sync::{Arc, Mutex},
};

use axum::http::StatusCode;
use model_transport::{
    RelayIdentity,
    relay_diagnostics::{self, Phase, Rejection},
};
use tracing::Level;

struct Capture(Arc<Mutex<Vec<u8>>>);

impl io::Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn trace_rejections(level: Level) -> String {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(level)
        .with_writer(move || Capture(writer.clone()))
        .finish();
    let mut identity = RelayIdentity {
        tenant: vw_api_transport::TenantScope::new("private-platform", "private-company").unwrap(),
        project: "private-project".into(),
        session: "private-session:auggie".into(),
        provider: "private-provider".into(),
        model: "private-model".into(),
        generation: 1739,
    };
    tracing::subscriber::with_default(subscriber, || {
        relay_diagnostics::reject(
            &identity,
            Phase::BeforeCredential,
            Rejection::ProviderMissing,
            StatusCode::FORBIDDEN,
        );
        relay_diagnostics::reject(
            &identity,
            Phase::AfterCredential,
            Rejection::ModelUnavailable,
            StatusCode::FORBIDDEN,
        );
        relay_diagnostics::reject(
            &identity,
            Phase::Request,
            Rejection::UpstreamTarget,
            StatusCode::FORBIDDEN,
        );
        relay_diagnostics::reject(
            &identity,
            Phase::Request,
            Rejection::UpstreamHttp,
            StatusCode::FORBIDDEN,
        );
        relay_diagnostics::reject(
            &identity,
            Phase::Request,
            Rejection::UpstreamHttp,
            StatusCode::OK,
        );
        identity.session = "private-session:aionrs".into();
        relay_diagnostics::reject(
            &identity,
            Phase::Request,
            Rejection::IngressProtocol,
            StatusCode::FORBIDDEN,
        );
    });
    String::from_utf8(captured.lock().unwrap().clone()).unwrap()
}

#[test]
fn auggie_relay_diagnostics_are_closed_set_and_debug_only() {
    assert!(trace_rejections(Level::INFO).is_empty());
    let output = trace_rejections(Level::DEBUG);
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 4, "{output}");
    for (line, phase, reason) in [
        (lines[0], "before_credential", "provider_missing"),
        (lines[1], "after_credential", "model_unavailable"),
        (lines[2], "request", "upstream_target"),
        (lines[3], "request", "upstream_http"),
    ] {
        assert!(line.contains("acp_model_relay_diagnostic"));
        assert!(line.contains(&format!("phase=\"{phase}\"")));
        assert!(line.contains(&format!("reason=\"{reason}\"")));
        assert!(line.contains("status=403"));
    }
    assert!(!output.contains("private-"));
    assert!(!output.contains("1739"));
}
