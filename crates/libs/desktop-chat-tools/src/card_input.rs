use std::collections::HashSet;
#[derive(Clone)]
pub struct CardInput<'a> {
    pub i18n: desktop_i18n::I18n,
    pub hovered: Option<u64>,
    pub expand_shell_by_default: bool,
    pub expand_edits_by_default: bool,
    pub expanded: &'a HashSet<u64>,
    pub file_expanded: &'a HashSet<String>,
    pub project_path: Option<&'a str>,
    pub text: crate::tool_text_support::ToolTextState<'a>,
}

impl CardInput<'_> {
    // Each click toggles the item relative to its configured default.
    pub(crate) fn command_group_expanded(&self, key: u64) -> bool {
        self.expand_shell_by_default ^ self.expanded.contains(&key)
    }

    pub(crate) fn edit_diff_expanded(&self, key: &str) -> bool {
        self.expand_edits_by_default ^ self.file_expanded.contains(key)
    }
}

pub fn open_tool_detail_from_arc<Host>(
    msg_idx: usize,
    tool_idx: usize,
    raw: std::sync::Arc<str>,
) -> impl Fn() -> Message<Host> {
    move || Message::OpenToolDetail(msg_idx, tool_idx, raw.to_string())
}

#[derive(Debug, Clone)]
pub enum Message<Host = std::convert::Infallible> {
    OpenToolDetail(usize, usize, String),
    OpenSubagent(String),
    ToolHover(usize, usize),
    ToolHoverLeave,
    ToolFilesFilterChanged(String),
    ToolFileHover(String),
    ToolFileHoverLeave,
    ToggleExploreSummary(usize, usize),
    ToggleTool(usize, usize),
    ToggleToolFile(usize, usize, String),
    OpenMessageContextMenu { target: u64, x: f32, y: f32, text: String },
    FileMenu(FileMenuRequest),
    OpenPreview(String),
    OpenInlineYaml { workflow_yaml: String, focus_node_id: Option<String> },
    OpenChatTextDiff { title: String, file: String, before: String, after: String },
    Text(crate::tool_text_support::Message),
    Diff(Host),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileMenuAction {
    Preview,
    OpenEditor,
    Open(&'static str),
    GitHub,
    SaveAs,
    CopyPath,
    CopyContents,
    AddToChat,
    Reveal,
}

#[derive(Clone)]
pub struct FileMenuRequest {
    pub path: String,
    pub point: iced::Point,
}

impl std::fmt::Debug for FileMenuRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileMenuRequest")
    }
}

pub fn file_menu_area<'a, M: Clone + 'a>(
    content: impl Into<iced::Element<'a, M>>,
    path: String,
    emit: impl Fn(FileMenuRequest) -> M + 'a,
) -> iced::Element<'a, M> {
    desktop_ui_controls::right_click_area::RightClickArea::new(
        content.into(),
        Box::new(move |point| emit(FileMenuRequest { path: path.clone(), point })),
    )
    .use_global_position()
    .into()
}
