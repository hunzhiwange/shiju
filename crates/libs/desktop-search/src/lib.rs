pub mod components {
    pub mod search_panel;
    #[cfg(test)]
    mod search_panel_tests;
}
pub mod message;
pub use components::search_panel::{CachedViewData, SearchResultsCache, SessionSearchMatch};
pub use message::{Effect, FileTarget, SearchMessage, State, update};

#[cfg(test)]
mod desktop_split_09_tests;
