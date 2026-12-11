#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTarget {
    NewTab(u64),
    Preview,
    #[cfg(not(target_arch = "wasm32"))]
    Checkout(u64),
}

#[derive(Debug, Clone)]
pub enum SearchMessage {
    /// 消费模态卡片点击。
    Ignore,
    /// 打开搜索面板
    ///
    /// 会清空上一次查询，让 Command+P 或顶部搜索按钮始终从空输入开始。
    Open,
    /// 仅搜索文件，选中后在发起搜索的标签栏打开。
    OpenFiles(FileTarget),

    /// 搜索输入框内容变更
    ///
    /// 当用户在搜索框中输入或修改文本时触发。
    /// 输入内容不控制搜索遮罩层，清空查询时弹窗仍保持打开。
    InputChanged(String),

    Navigate {
        down: bool,
    },
    SelectCurrent,

    /// 切换搜索遮罩层的显示状态
    ///
    /// 用于手动控制搜索遮罩层的显示或隐藏。
    Toggle(bool),

    /// 选择项目
    ///
    /// 当用户从搜索结果中选择一个项目时触发。
    /// 会打开该项目并建立索引。
    SelectProject(String),

    /// 选择文件
    ///
    /// 当用户从搜索结果中选择一个文件时触发。
    /// 会打开文件标签页。
    SelectFile(String),

    /// 选择会话
    ///
    /// 当用户从搜索结果中选择一个历史会话时触发。
    /// 通过项目导航入口验证来源后再打开会话。
    SelectSession(String),
}

#[derive(Debug, Default)]
pub struct State {
    pub search_text: String,
    pub show_search_overlay: bool,
    pub selected_result: Option<usize>,
    pub file_target: Option<FileTarget>,
}

impl State {
    pub fn dismiss(&mut self) {
        self.show_search_overlay = false;
        self.selected_result = None;
        self.file_target = None;
    }

    pub fn navigate(&mut self, down: bool, count: usize) -> Option<usize> {
        self.selected_result = count.checked_sub(1).map(|last| {
            match (self.selected_result.filter(|&index| index <= last), down) {
                (Some(index), true) => (index + 1).min(last),
                (Some(index), false) => index.saturating_sub(1),
                (None, true) => 0,
                (None, false) => last,
            }
        });
        self.selected_result
    }
}

pub enum Effect {
    None,
    RefreshFiles { focus: bool },
    Navigate { down: bool },
    SelectCurrent,
    OpenProject(String),
    OpenFile { path: String, target: Option<FileTarget> },
    OpenSession(String),
}

pub fn update(state: &mut State, message: SearchMessage) -> Effect {
    match message {
        SearchMessage::Ignore => Effect::None,
        SearchMessage::Open | SearchMessage::OpenFiles(_) => {
            state.search_text.clear();
            state.show_search_overlay = true;
            state.selected_result = None;
            state.file_target = match message {
                SearchMessage::OpenFiles(target) => Some(target),
                _ => None,
            };
            Effect::RefreshFiles { focus: true }
        }
        SearchMessage::InputChanged(value) => {
            state.search_text = value;
            state.selected_result = None;
            Effect::RefreshFiles { focus: false }
        }
        SearchMessage::Navigate { down } if state.show_search_overlay => Effect::Navigate { down },
        SearchMessage::SelectCurrent if state.show_search_overlay => Effect::SelectCurrent,
        SearchMessage::Navigate { .. } | SearchMessage::SelectCurrent => Effect::None,
        SearchMessage::Toggle(true) => {
            state.show_search_overlay = true;
            state.selected_result = None;
            Effect::None
        }
        SearchMessage::Toggle(false) => {
            state.dismiss();
            Effect::None
        }
        SearchMessage::SelectProject(_) | SearchMessage::SelectSession(_)
            if state.file_target.is_some() =>
        {
            Effect::None
        }
        SearchMessage::SelectProject(path) => {
            state.dismiss();
            Effect::OpenProject(path)
        }
        SearchMessage::SelectFile(path) => {
            let target = state.file_target;
            state.dismiss();
            Effect::OpenFile { path, target }
        }
        SearchMessage::SelectSession(id) => {
            state.dismiss();
            Effect::OpenSession(id)
        }
    }
}

#[cfg(test)]
mod tests;
