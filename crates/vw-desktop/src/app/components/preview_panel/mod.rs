mod lsp_overlay;
pub(super) mod tabs;
mod view;
mod widgets;

#[cfg(test)]
#[path = "lsp_overlay_tests.rs"]
mod lsp_overlay_tests;

pub(crate) use view::build_settings_overlay;
pub use view::view;
