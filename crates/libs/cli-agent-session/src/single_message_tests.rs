use super::setup::CliSetup;
use super::single_message::run_single_message;
use vw_agent::config::Config;
use vw_agent::observability::traits::ObserverMetric;
use vw_agent::observability::{Observer, ObserverEvent};
use model_types::Provider;
use std::any::Any;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
struct ProviderCall {
    system_prompt: Option<String>,
    message: String,
    model: String,
    temperature: f64,
}

enum ProviderOutcome {
    Reply(String),
    Error(String),
}

struct RecordingProvider {
    outcome: ProviderOutcome,
    calls: Arc<Mutex<Vec<ProviderCall>>>,
}

#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
impl Provider for RecordingProvider {
    async fn chat_with_system(
        &self,
        system_prompt: Option<&str>,
        message: &str,
        model: &str,
        temperature: f64,
    ) -> anyhow::Result<String> {
        self.calls.lock().expect("provider calls lock should be available").push(ProviderCall {
            system_prompt: system_prompt.map(str::to_string),
            message: message.to_string(),
            model: model.to_string(),
            temperature,
        });

        match &self.outcome {
            ProviderOutcome::Reply(response) => Ok(response.clone()),
            ProviderOutcome::Error(message) => Err(anyhow::anyhow!(message.clone())),
        }
    }
}

#[derive(Default)]
struct RecordingObserver {
    events: Mutex<Vec<ObserverEvent>>,
}

impl RecordingObserver {
    fn turn_complete_count(&self) -> usize {
        self.events
            .lock()
            .expect("observer events lock should be available")
            .iter()
            .filter(|event| matches!(event, ObserverEvent::TurnComplete))
            .count()
    }
}

impl Observer for RecordingObserver {
    fn record_event(&self, event: &ObserverEvent) {
        self.events.lock().expect("observer events lock should be available").push(event.clone());
    }

    fn record_metric(&self, _metric: &ObserverMetric) {}

    fn name(&self) -> &str {
        "single-message-test"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn provider(outcome: ProviderOutcome) -> (Box<dyn Provider>, Arc<Mutex<Vec<ProviderCall>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let provider = RecordingProvider { outcome, calls: Arc::clone(&calls) };
    (Box::new(provider), calls)
}

fn setup(
    provider: Box<dyn Provider>,
    observer: Arc<dyn Observer>,
) -> CliSetup {
    CliSetup {
        observer,
        provider,
        tools_registry: Vec::new(),
        provider_name: "test-provider".to_string(),
        model_name: "test-model".to_string(),
        system_prompt: "test-system-prompt".to_string(),
        _approval_manager: None,
        channel_name: "cli",
    }
}

#[tokio::test]
async fn run_single_message_returns_provider_response() {
    let config = Config::default();
    let message = "界".repeat(20);
    let observer = Arc::new(RecordingObserver::default());
    let (provider, provider_calls) =
        provider(ProviderOutcome::Reply("provider response".to_string()));
    let setup = setup(provider, observer.clone());

    let response = run_single_message(&config, &setup, message.clone(), 0.25)
        .await
        .expect("provider response should be returned");

    assert_eq!(response, "provider response");

    let calls = provider_calls.lock().expect("provider calls lock should be available");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].system_prompt.as_deref(), Some("test-system-prompt"));
    assert_eq!(calls[0].model, "test-model");
    assert_eq!(calls[0].temperature, 0.25);
    assert!(calls[0].message.starts_with('['));
    assert!(calls[0].message.ends_with(&format!("] {message}")));
    assert!(!calls[0].message.contains("[Memory context]"));
    assert_eq!(observer.turn_complete_count(), 1);
}
#[tokio::test]
async fn run_single_message_propagates_provider_error_without_recording_turn_complete() {
    let config = Config::default();
    let observer = Arc::new(RecordingObserver::default());
    let (provider, provider_calls) =
        provider(ProviderOutcome::Error("provider unavailable".to_string()));
    let setup = setup(provider, observer.clone());

    let error = run_single_message(&config, &setup, "hello".to_string(), 1.0)
        .await
        .expect_err("provider error should be propagated");

    assert_eq!(error.to_string(), "provider unavailable");
    assert_eq!(provider_calls.lock().expect("provider calls lock should be available").len(), 1);
    assert_eq!(observer.turn_complete_count(), 0);
}
