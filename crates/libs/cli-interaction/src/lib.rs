#[cfg(any(test, target_arch = "wasm32"))]
use vw_tui::V3Surface;

pub(crate) mod app;
pub(crate) mod bridge;
pub(crate) mod commands;
pub(crate) mod controller;
mod request;

pub use app::run_tui;

#[cfg(test)]
#[path = "bridge_tests.rs"]
mod bridge_tests;

#[cfg(test)]
#[path = "parity_tests.rs"]
mod parity_tests;

#[cfg(test)]
#[path = "runner_tests.rs"]
mod runner_tests;

#[cfg(test)]
#[path = "interaction_tests.rs"]
mod interaction_tests;

#[cfg(test)]
#[path = "command_tests.rs"]
mod command_tests;

#[cfg(test)]
#[path = "session_restore_tests.rs"]
mod session_restore_tests;

#[cfg(test)]
#[path = "session_command_tests.rs"]
mod session_command_tests;

#[cfg(test)]
#[path = "settings_tests.rs"]
mod settings_tests;

#[cfg(test)]
#[path = "attachment_tests.rs"]
mod attachment_tests;

#[cfg(test)]
#[path = "integration_tests.rs"]
mod integration_tests;

#[cfg(test)]
#[path = "orchestration_tests.rs"]
mod orchestration_tests;

#[cfg(test)]
#[path = "plan_goal_tests.rs"]
mod plan_goal_tests;

#[cfg(test)]
pub(crate) fn build_surface() -> V3Surface {
    V3Surface::new()
}

#[cfg(test)]
mod gateway_composition_tests;

#[cfg(test)]
mod workflow_req_02_tests;

#[cfg(test)]
mod terminal_req_02_tests;

#[cfg(test)]
mod workflow_req_03_tests;

#[cfg(test)]
mod workflow_req_06_tests;

#[cfg(test)]
mod workflow_req_07_tests;

#[cfg(test)]
mod terminal_req_07_tests;

#[cfg(test)]
mod terminal_req_06_tests;

#[cfg(test)]
mod terminal_req_09_tests;

#[cfg(test)]
mod terminal_req_12_tests;

#[cfg(feature = "roundtrip-test-support")]
pub use app::roundtrip::terminal_turn;
