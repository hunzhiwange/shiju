pub(crate) mod interactive;
pub(crate) mod processor;
pub(crate) mod run;
#[cfg(test)]
#[path = "run_tests.rs"]
mod run_tests;
pub(crate) mod setup;
#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;
pub(crate) mod single_message;
#[cfg(test)]
#[path = "single_message_tests.rs"]
mod single_message_tests;
pub(crate) mod stats;
#[cfg(test)]
#[path = "stats_tests.rs"]
mod stats_tests;

mod collaboration;
#[cfg(test)]
mod collaboration_tests;

pub use run::{run, run_collaboration};
