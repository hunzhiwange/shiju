use serde::{Deserialize, Serialize};
use tool_types::ToolSpec;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedDynamicTools {
    pub version: u64,
    pub specs: Vec<ToolSpec>,
}
