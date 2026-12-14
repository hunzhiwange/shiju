mod builtins;
mod detect;
mod runtime;
mod state;

#[cfg(test)]
mod builtins_tests;
#[cfg(test)]
mod detect_tests;
#[cfg(test)]
mod runtime_tests;
#[cfg(test)]
mod state_tests;

pub use runtime::{init, status};
pub use state::{FormatterStatus, State};
