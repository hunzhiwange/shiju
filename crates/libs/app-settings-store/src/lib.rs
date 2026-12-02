//! Scoped application configuration persistence and shared post-commit hints.
pub mod settings_store;
pub mod change_events;

#[cfg(test)]
mod settings_store_tests;
