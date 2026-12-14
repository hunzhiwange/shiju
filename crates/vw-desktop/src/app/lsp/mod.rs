#![cfg(not(target_arch = "wasm32"))]

pub use iced_code_editor::LspEvent;

pub(crate) mod install;
pub(crate) use desktop_lsp::LspServiceManager;

pub mod config {
    pub use iced_code_editor::{
        LspCommand, LspLanguage, LspServerConfig, ensure_rust_analyzer_config,
        lsp_language_for_extension, lsp_language_for_path, lsp_server_config, resolve_lsp_command,
    };
}
#[cfg(test)]
mod tests;
