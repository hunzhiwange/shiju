pub use observer_backends::log;
pub use observer_backends::multi;
pub use observer_backends::noop;
#[cfg(feature = "observability-otel")]
pub use observer_otel as otel;
pub use observer_prometheus as prometheus;
pub mod runtime_trace;
pub mod traits;
pub use observer_backends::verbose;

#[allow(unused_imports)]
pub use self::log::LogObserver;

#[allow(unused_imports)]
pub use self::multi::MultiObserver;

pub use noop::NoopObserver;

#[cfg(feature = "observability-otel")]
pub use otel::OtelObserver;

pub use prometheus::PrometheusObserver;

pub use traits::{Observer, ObserverEvent};

#[allow(unused_imports)]
pub use verbose::VerboseObserver;

use config_observability::ObservabilityConfig;

pub fn create_observer(config: &ObservabilityConfig) -> Box<dyn Observer> {
    match config.backend.as_str() {
        "log" => Box::new(LogObserver::new()),

        "prometheus" => Box::new(PrometheusObserver::new()),

        "otel" | "opentelemetry" | "otlp" => {
            #[cfg(feature = "observability-otel")]
            {
                match OtelObserver::new(
                    config.otel_endpoint.as_deref(),
                    config.otel_service_name.as_deref(),
                ) {
                    Ok(obs) => {
                        let endpoint =
                            config.otel_endpoint.as_deref().unwrap_or("http://localhost:4318");
                        tracing::info!(endpoint = endpoint, "OpenTelemetry observer initialized");
                        Box::new(obs)
                    }
                    Err(e) => {
                        tracing::error!(
                            "Failed to create OTel observer: {e}. Falling back to noop."
                        );
                        Box::new(NoopObserver)
                    }
                }
            }

            #[cfg(not(feature = "observability-otel"))]
            {
                tracing::warn!(
                    "OpenTelemetry backend requested but this build was compiled without `observability-otel`; falling back to noop."
                );
                Box::new(NoopObserver)
            }
        }

        "none" | "noop" => Box::new(NoopObserver),

        _ => {
            tracing::warn!(
                "Unknown observability backend '{}', falling back to noop",
                config.backend
            );
            Box::new(NoopObserver)
        }
    }
}

#[cfg(test)]
mod tests;
