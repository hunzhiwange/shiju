use app_usage_store::store::{self, StoredUsageRecord, UsageFailure, UsageSourceIdentity};
use std::time::{Duration, Instant};
use {vw_api_transport::id::ProjectScope, vw_api_usage::*};

tokio::task_local! {
    static SESSION: String;
}

pub async fn with_session<T>(session: String, future: impl std::future::Future<Output = T>) -> T {
    SESSION.scope(session, future).await
}

pub struct NativeRequest {
    database: fn() -> anyhow::Result<agent_database::GlobalDatabase>,
    scope: ProjectScope,
    host: String,
    id: String,
    app: String,
    provider: UsageProvider,
    model: Option<String>,
    session: Option<String>,
    started: i64,
    clock: Instant,
    text_timing: Option<(Duration, Duration)>,
    measured_latency: bool,
    finished: bool,
}

impl NativeRequest {
    pub fn begin(
        scope: ProjectScope,
        host: String,
        database: fn() -> anyhow::Result<agent_database::GlobalDatabase>,
        provider: &str,
        model: &str,
        session: Option<&str>,
    ) -> Self {
        Self {
            app: "shiju".into(),
            scope,
            host,
            database,
            id: format!("shiju-attempt:{}", uuid::Uuid::new_v4()),
            provider: if provider.is_empty() {
                UsageProvider::Unknown
            } else {
                UsageProvider::Known { provider_id: provider.to_owned() }
            },
            model: (!model.is_empty()).then(|| model.to_owned()),
            session: session
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| SESSION.try_with(Clone::clone).ok()),
            started: runtime_time::unix_seconds(),
            clock: Instant::now(),
            text_timing: None,
            measured_latency: true,
            finished: false,
        }
    }

    pub fn native_identity(&mut self, app: &str, id: &str) {
        self.measured_latency = false;
        self.app = app.to_owned();
        self.id = id.to_owned();
    }

    pub fn complete(&mut self, tokens: Option<UsageTokens>) {
        self.complete_stream(tokens, None);
    }

    pub fn observe_text(&mut self) {
        let now = self.clock.elapsed();
        self.text_timing.get_or_insert((now, now)).1 = now;
    }

    pub fn complete_stream(&mut self, tokens: Option<UsageTokens>, text_tokens: Option<u64>) {
        self.save(UsageRequestStatus::Succeeded, tokens, text_tokens);
    }

    pub fn fail(&mut self) {
        self.save(UsageRequestStatus::Failed, None, None);
    }

    fn save(
        &mut self,
        status: UsageRequestStatus,
        tokens: Option<UsageTokens>,
        text_tokens: Option<u64>,
    ) {
        if self.finished {
            return;
        }
        self.finished = true;
        let source = UsageSourceRef {
            source_id: self.id.clone(),
            kind: UsageSourceKind::Shiju,
            app: self.app.clone(),
            native_request_id: Some(self.id.clone()),
            native_session_id: self.session.clone(),
        };
        let value = StoredUsageRecord {
            record: UsageRecord {
                id: uuid::Uuid::new_v4().to_string(),
                started_at_unix_seconds: UsageUnixSeconds(self.started),
                provider: self.provider.clone(),
                sources: vec![source],
                models: UsageModels {
                    request_model: self.model.clone(),
                    response_model: None,
                    pricing_model: None,
                    pricing_multiplier: None,
                    multiplier_basis: None,
                },
                status,
                billable: tokens.as_ref().is_some_and(|t| {
                    [
                        t.input,
                        t.output,
                        t.cache_read,
                        t.cache_creation,
                        t.cache_creation_1h,
                        t.reasoning,
                    ]
                    .into_iter()
                    .flatten()
                    .any(|n| n > 0)
                }),
                tokens,
                cost: UsageCost { source: UsageCostSource::Unknown, amount_usd: None },
                performance: UsagePerformance {
                    first_token_ms: self
                        .text_timing
                        .map(|(first, _)| measured(first.as_secs_f64() * 1000.0)),
                    latency_ms: self
                        .measured_latency
                        .then(|| measured(self.clock.elapsed().as_secs_f64() * 1000.0)),
                    output_tokens_per_second: self.text_timing.zip(text_tokens).and_then(
                        |((first, last), count)| {
                            let seconds = (last - first).as_secs_f64();
                            (seconds > 0.0 && count > 0).then(|| measured(count as f64 / seconds))
                        },
                    ),
                },
                suspected_duplicate_of: None,
            },
            status_code: None,
            failure: match status {
                UsageRequestStatus::Failed => Some(UsageFailure::Upstream),
                UsageRequestStatus::Cancelled => Some(UsageFailure::Cancelled),
                _ => None,
            },
        };
        let identity = UsageSourceIdentity {
            target_host: self.host.clone(),
            app: self.app.clone(),
            instance_id: "shiju".into(),
            kind: UsageSourceKind::Shiju,
            file_identity: "shiju-live-requests".into(),
            native_session_id: self.session.clone(),
            native_request_id: self.id.clone(),
        };
        let result = (|| -> anyhow::Result<()> {
            let database = (self.database)()?;
            crate::context::ensure_usage_store_schema(&database)?;
            database.with_sqlite_connection_mut(|connection| {
                store::save_usage_record(connection, &self.scope, &identity, &value)
                    .map_err(|error| anyhow::anyhow!("save native usage record: {error}"))?;
                Ok(())
            })
        })();
        if result.is_err() {
            tracing::warn!("native usage observation could not be persisted");
        }
    }
}

impl Drop for NativeRequest {
    fn drop(&mut self) {
        if !self.finished {
            self.save(UsageRequestStatus::Cancelled, None, None);
        }
    }
}

fn measured(value: f64) -> UsageMeasurement {
    UsageMeasurement { value, kind: UsageMeasurementKind::Measured }
}

pub fn chat_tokens(usage: &serde_json::Value) -> Option<UsageTokens> {
    use app_usage_core::tokens::{UsageProtocol, parse_usage};
    parse_usage(UsageProtocol::OpenAi, usage)
}

pub fn ui_tokens(usage: &session_ui_types::TokenUsage) -> UsageTokens {
    let count = |n| u64::try_from(n).ok();
    UsageTokens {
        input: count(usage.input_tokens),
        output: count(usage.output_tokens),
        reasoning: count(usage.reasoning_tokens),
        cache_read: count(usage.cached_tokens),
        cache_creation: None,
        cache_creation_1h: None,
        input_semantics: UsageInputSemantics::Unknown,
        reasoning_semantics: UsageReasoningSemantics::Unknown,
    }
}
