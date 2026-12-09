//! Ordinary browser lifecycle and event-loop orchestration.
#![cfg(not(any(target_arch = "wasm32", coverage)))]

mod launch;
#[cfg(all(unix, not(target_os = "macos")))]
mod gtk_hover;
#[cfg(target_os = "macos")]
mod macos_hover;
#[cfg(target_os = "macos")]
mod macos_http_links;
#[cfg(target_os = "macos")]
mod macos_visibility;
mod control_pipe;
mod downloads;
mod page_find;
mod window_events;
mod runtime;

pub use runtime::run;

#[cfg(test)]
mod runtime_tests;
