//! 文件预览兼容入口；安全读取会截断过大文件，并清理 ANSI 与控制字符。
//! LSP 集成仅用于非 WASM 平台。

pub use preview_content::{compute_search_matches, format_text_preview_content};

pub use desktop_editor::preview::PreviewTab;

pub use desktop_editor::preview::file_validation::{safe_preview_text, preview_open_error, preview_open_error_message};

pub use desktop_editor::preview::tab::safe_preview;


/// Semantic metadata for previews that cannot display editable text.
pub use desktop_editor::preview::tab::preview_description;

#[cfg(test)]
pub(crate) use desktop_editor::preview::LspProgress;
