#[cfg(any(test, target_arch = "wasm32"))]
use super::super::*;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use channel_runtime::runtime_command::project_commands::{handle_project_command};
