mod approval_commands;
mod approval_config;
pub(crate) mod catalog;
mod command;
mod handler;
mod history_commands;
pub(crate) mod project_commands;
mod session_commands;
mod session_lifecycle;
mod task_mode;

#[cfg(test)]
mod handler_tests;
#[cfg(test)]
#[path = "../../../libs/channel-runtime/src/runtime_command/session_commands_tests.rs"]
pub(crate) mod session_commands_tests;
#[cfg(test)]
#[path = "../../../libs/channel-runtime/src/runtime_command/task_mode_tests.rs"]
mod task_mode_tests;

#[allow(unused_imports)]
pub(crate) use approval_config::{
    describe_non_cli_approvals,
    persist_non_cli_approval_to_config, remove_non_cli_approval_from_config,
};
#[allow(unused_imports)]
pub(crate) use command::{
    ChannelRuntimeCommand, approval_target_label, is_approval_management_command, is_runtime_token,
    parse_runtime_command,
};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use handler::handle_runtime_command_if_needed;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use session_lifecycle::{is_session_lifecycle_command, persist_current_route};
