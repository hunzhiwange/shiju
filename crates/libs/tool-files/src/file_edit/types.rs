use serde::{Deserialize, Serialize};
use serde_json::Value;
use vw_api_tools::StructuredPatchHunkDto;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Args {
    #[serde(alias = "filePath", alias = "path")]
    pub file_path: String,
    #[serde(alias = "oldString")]
    pub old_string: String,
    #[serde(alias = "newString")]
    pub new_string: String,
    #[serde(default, alias = "replaceAll")]
    pub replace_all: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDescriptor {
    pub path: String,
    pub absolute_path: String,
    pub open: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StructuredPatch {
    pub hunks: Vec<StructuredPatchHunkDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum EditPayload {
    Update {
        file: FileDescriptor,
        replacements: usize,
        replace_all: bool,
        quote_normalized_match: bool,
        structured_patch: StructuredPatch,
        #[serde(skip_serializing_if = "Option::is_none")]
        read_state: Option<Value>,
    },
}
#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
