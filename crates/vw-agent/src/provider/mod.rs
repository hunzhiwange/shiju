#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod connections;
#[cfg(not(target_arch = "wasm32"))]
mod embedding;

#[cfg(all(not(target_arch = "wasm32"), feature = "model-connection-test-support"))]
#[doc(hidden)]
pub use connections::end_to_end_tests as model_connection_test_support;

pub mod error {
    pub use provider_errors::*;
}

pub mod models {
    pub use provider_model_cache::*;
}

pub(crate) mod model_catalog;
pub mod provider;

pub mod transform;

#[cfg(not(target_arch = "wasm32"))]
pub use agent_provider::voice;


#[cfg(all(test, not(target_arch = "wasm32")))]
mod model_catalog_tests;
