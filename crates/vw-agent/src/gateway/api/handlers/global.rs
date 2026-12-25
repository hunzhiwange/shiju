pub(crate) use gateway_global::router;

pub(crate) fn stateful_router() -> axum::Router<crate::gateway::AppState> {
    gateway_global::stateful_router(|runtime: &crate::hooks::HookRuntime, config| {
        let candidate = runtime
            .build_candidate(config)
            .map_err(|error| crate::config::Error::Invalid(error.to_string()))?;
        let runtime = runtime.clone();
        Ok(move || runtime.replace(candidate))
    })
}

#[cfg(test)]
use crate::config;
#[cfg(test)]
use axum::Router;

#[cfg(test)]
#[path = "global_tests.rs"]
mod global_tests;
