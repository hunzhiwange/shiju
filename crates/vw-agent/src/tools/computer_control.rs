//! Computer tools use the shared capability library.
pub use tool_computer::{NativeBackend, NativeControlRuntime};
pub type ComputerControlTool = tool_computer::ComputerControlTool<super::context::AgentContextHost>;

pub(crate) fn enabled_tool(session: Option<&str>) -> Option<std::sync::Arc<dyn super::Tool>> {
    let runtime = NativeControlRuntime::shared_with_native_apps_enabled()?;
    Some(std::sync::Arc::new(ComputerControlTool::new(runtime, session.map(str::to_owned))))
}

#[cfg(test)]
#[path = "../../../libs/tool-computer/src/computer_control/chrome_tests.rs"]
mod chrome_tests;
