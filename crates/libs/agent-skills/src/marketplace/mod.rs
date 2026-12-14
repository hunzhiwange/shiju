#[cfg(not(target_arch = "wasm32"))]
pub mod install;
pub mod provider;
pub mod skillhub;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "install_tests.rs"]
mod install_tests;

#[cfg(test)]
#[path = "skillhub_tests.rs"]
mod skillhub_tests;
