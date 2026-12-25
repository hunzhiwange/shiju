use crate::security::SecurityPolicy;
pub use tool_files::external_directory::{Kind, Options};
pub async fn assert_external_directory(
    security: &SecurityPolicy,
    target: Option<&str>,
    options: Option<Options>,
) -> Result<(), String> {
    tool_files::external_directory::assert_external_directory::<super::context::AgentContextHost>(
        security, target, options,
    )
    .await
}
