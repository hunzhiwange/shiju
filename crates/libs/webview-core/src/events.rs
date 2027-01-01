#[derive(Debug, PartialEq, Eq)]
pub enum PageFindEvent {
    Open,
    OpenFromHost,
    BarReady,
    DocumentReady,
    Query(String),
    Step(bool),
    Close,
    Result { revision: u32, current: u32, total: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadsEvent {
    Refresh,
    Folder,
    Open(String),
    Copy(String),
    Reveal(String),
    Remove(String),
    Clear,
    Close,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UserEvent {
    #[cfg(target_os = "macos")]
    BrowserVault(String),
    Resize(u32, u32),
    Move(i32, i32),
    OpenUrl(String),
    PopupClosed(u64),
    OpenExternal(String),
    OpenCurrentExternal,
    #[cfg(not(coverage))]
    ConfirmExternal,
    NavigationChanged(String),
    DocumentTitleChanged(String),
    ContentLoaded,
    #[cfg(target_os = "macos")]
    FrontmostApplicationChanged,
    #[cfg(target_os = "macos")]
    SetBrowserGroup(Vec<i32>),
    #[cfg(target_os = "macos")]
    ContentPointerEntered,
    ToolbarReady,
    OpenDownloads,
    Downloads(DownloadsEvent),
    DownloadFinished(bool),
    PageFind(PageFindEvent),
    SetLocale(config_ui::DesktopLocale),
    ClearBrowser,
    Back,
    Forward,
    Reload,
    SetAlwaysOnTop(bool),
    Show,
    Hide,
    Close,
}
