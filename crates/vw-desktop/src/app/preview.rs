pub use preview_content::{compute_search_matches, format_text_preview_content};

pub use desktop_editor::preview::PreviewTab;

pub use desktop_editor::preview::file_validation::{safe_preview_text, preview_open_error, preview_open_error_message};

pub use desktop_editor::preview::tab::safe_preview;


pub use desktop_editor::preview::tab::preview_description;

#[cfg(test)]
pub(crate) use desktop_editor::preview::LspProgress;
