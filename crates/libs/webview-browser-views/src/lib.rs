//! Browser view construction and native layout boundaries.

#![cfg(not(any(target_arch = "wasm32", coverage)))]

mod bounds;
mod content_view;
mod toolbar_view;
#[cfg(target_os = "windows")]
mod windows_find_shortcut;
#[cfg(target_os = "windows")]
mod windows_hover;

const PAGE_FIND_SHORTCUT: &str = include_str!("page_find_shortcut.js");

pub use bounds::to_wry_rect;
pub use content_view::build_content_view;
pub use toolbar_view::build_toolbar_view;
#[cfg(target_os = "windows")]
pub use windows_find_shortcut::{install_find_shortcut, is_browser_window_active};
#[cfg(target_os = "windows")]
pub use windows_hover::ContentHover;

#[cfg(test)]
mod bounds_tests;
