#[cfg(test)]
pub(crate) mod types {
    pub use tool_files::file_edit::types::{FileDescriptor, StructuredPatch};
}
pub type FileEditTool = tool_files::file_edit::FileEditTool<super::context::AgentContextHost>;
