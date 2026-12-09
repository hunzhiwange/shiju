//! WebView 工具栏资源、安全 IPC 与纯布局。

mod ipc;
mod layout;
mod page_find;
mod resources;

pub use ipc::{ToolbarAction, parse_toolbar_ipc_message};
pub use layout::{ViewRegion, window_regions};
pub use page_find::{
    PAGE_FIND_BAR_HTML, page_find_labels_script, page_find_query_script, page_find_reset_bar_script,
};
pub use resources::{
    toolbar_address_script, toolbar_download_script, toolbar_html, toolbar_html_with_locale, toolbar_locale_script,
};

#[cfg(test)]
mod toolbar_tests;
