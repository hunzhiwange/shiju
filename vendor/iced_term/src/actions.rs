#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedLink {
    Path(String),
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Action {
    Shutdown,
    ChangeTitle(String),
    OpenPath(String),
    #[default]
    Ignore,
}
