pub use observer_backends::log;
pub use observer_backends::multi;
pub use observer_backends::noop;
pub use observer_prometheus as prometheus;
pub mod runtime_trace;
pub mod traits;
pub use observer_backends::verbose;

#[allow(unused_imports)]
pub use self::log::LogObserver;

#[allow(unused_imports)]
pub use self::multi::MultiObserver;

pub use noop::NoopObserver;

pub use prometheus::PrometheusObserver;

pub use traits::{Observer, ObserverEvent};

#[allow(unused_imports)]
pub use verbose::VerboseObserver;

use config_observability::ObservabilityConfig;

pub fn create_observer(config: &ObservabilityConfig) -> Box<dyn Observer> {
    match config.backend.as_str() {
        "log" => Box::new(LogObserver::new()),

        "prometheus" => Box::new(PrometheusObserver::new()),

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
