#[allow(dead_code)]
pub mod theme;
#[cfg(test)]
#[path = "theme_tests.rs"]
mod theme_tests;

#[allow(dead_code)]
pub(crate) mod tui_utils;
#[cfg(test)]
#[path = "tui_utils_tests.rs"]
mod tui_utils_tests;

#[allow(dead_code)]
pub(crate) mod render;
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;

#[allow(dead_code)]
pub(crate) mod logo;
#[cfg(test)]
#[path = "logo_tests.rs"]
mod logo_tests;
