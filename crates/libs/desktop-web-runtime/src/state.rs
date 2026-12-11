//! Docked browser input, error and focus state.

#[derive(Debug)]
pub struct WorkBrowserState {
    pub address: String,
    pub title: Option<String>,
    pub(crate) navigation_url: Option<String>,
    pub error: Option<String>,
    pub window_focused: bool,
    pub closed: bool,
    pub code_viewport: Option<iced::Rectangle>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) download_feedback: Option<(bool, std::time::Instant)>,
}

impl WorkBrowserState {
    /// The last navigation, independent of unsubmitted address-bar edits.
    pub fn navigation_url(&self) -> Option<&str> {
        self.navigation_url.as_deref()
    }

    pub fn page_host(&self) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let url = reqwest::Url::parse(self.navigation_url.as_deref()?).ok()?;
            url.host_str().map(str::to_owned)
        }
        #[cfg(target_arch = "wasm32")]
        None
    }
}

impl Default for WorkBrowserState {
    fn default() -> Self {
        Self {
            address: String::new(),
            title: None,
            navigation_url: None,
            error: None,
            window_focused: true,
            closed: true,
            code_viewport: None,
            #[cfg(not(target_arch = "wasm32"))]
            download_feedback: None,
        }
    }
}
