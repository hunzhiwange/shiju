use crate::components::editor::Editor;
use iced::widget::Id;
pub mod editor;
pub mod links;
#[cfg(not(target_arch = "wasm32"))]
pub mod lsp;
pub mod snapshot;

pub struct PreviewTab {
    pub path: String,
    pub standalone_project_root: Option<String>,
    pub title: String,
    pub content: String,
    pub is_dirty: bool,
    pub truncated: bool,
    pub read_only: bool,
    pub auto_save_revision: u64,
    pub editor: Editor,
    pub scroll_id: Id,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_server_key: Option<&'static str>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_uri: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_language_id: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct LspHoverPending {
    pub path: String,
    pub position: iced_code_editor::LspPosition,
    pub point: iced::Point,
    pub ready_at: std::time::Instant,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct LspProgress {
    pub title: String,
    pub message: Option<String>,
    pub percentage: Option<u32>,
}

impl std::fmt::Debug for PreviewTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewTab").field("path", &self.path).field("title", &self.title).finish()
    }
}

pub mod message;

pub mod selection;

pub mod tab;

pub mod state;

pub mod file_validation;
