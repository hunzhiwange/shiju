use iced::widget::text_editor;

pub fn copy_input_selection(editor: &text_editor::Content) -> String {
    editor.selection().unwrap_or_default()
}

pub fn cut_input_selection(editor: &mut text_editor::Content) -> String {
    let selected = copy_input_selection(editor);
    if !selected.is_empty() {
        editor.perform(text_editor::Action::Edit(text_editor::Edit::Backspace));
    }
    selected
}

pub fn select_all_input(editor: &mut text_editor::Content) {
    editor.perform(text_editor::Action::SelectAll);
}

#[derive(Debug, Clone, Default)]
pub struct InputContextMenuState {
    pub open: bool,
    pub position: Option<(f32, f32)>,
}

impl InputContextMenuState {
    pub fn open(&mut self, x: f32, y: f32) {
        self.open = true;
        self.position = Some((x, y));
    }

    pub fn close(&mut self) {
        self.open = false;
        self.position = None;
    }
}

pub use desktop_chat_tools::card_input::FileMenuAction;

#[derive(Clone)]
pub enum FileMenuResult {
    Done,
    Text(String),
    GitHub(String),
    Saved,
    Failed(&'static str),
}

// File contents, paths and URLs must never enter the chat event log.
impl std::fmt::Debug for FileMenuResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileMenuResult")
    }
}

#[derive(Clone)]
pub struct FileMenu {
    pub directory: String,
    pub path: String,
    pub github_commit: Option<String>,
}

impl std::fmt::Debug for FileMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileMenu")
    }
}

#[derive(Debug, Clone, Default)]
pub struct MessageContextMenuState {
    pub file: Option<FileMenu>,
    pub target: Option<u64>,
    pub position: Option<(f32, f32)>,
    pub text: String,
}

impl MessageContextMenuState {
    pub fn open_file(
        &mut self,
        directory: String,
        request: desktop_chat_tools::card_input::FileMenuRequest,
    ) {
        self.close();
        self.position = Some((request.point.x, request.point.y));
        self.file = Some(FileMenu { directory, path: request.path, github_commit: None });
    }

    pub fn open(&mut self, target: u64, x: f32, y: f32, text: String) {
        self.file = None;
        self.target = Some(target);
        self.position = Some((x, y));
        self.text = text;
    }

    pub fn close(&mut self) {
        self.file = None;
        self.target = None;
        self.position = None;
        self.text.clear();
    }

    pub fn take_text(&mut self) -> String {
        self.file = None;
        self.target = None;
        self.position = None;
        std::mem::take(&mut self.text)
    }
}
