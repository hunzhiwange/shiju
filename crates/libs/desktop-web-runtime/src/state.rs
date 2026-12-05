//! Docked browser input, error and focus state.

#[derive(Debug)]
pub struct WorkBrowserState {
    pub address: String,
    pub error: Option<String>,
    pub window_focused: bool,
    pub closed: bool,
    pub code_viewport: Option<iced::Rectangle>,
}

impl Default for WorkBrowserState {
    fn default() -> Self {
        Self { address: String::new(), error: None, window_focused: true, closed: true, code_viewport: None }
    }
}
