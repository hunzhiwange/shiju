//! Git 面板的协议类型和界面状态；不执行仓库操作。
use std::collections::HashMap;

pub use vw_api_git::{
    GitHistoryDetailDto as HistoryDetail, GitRemoteAction as RemoteAction,
    GitRepositoryDto as RepositorySnapshot,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HistoryCopyKind {
    ShortHash,
    FullHash,
    Record,
    Message,
}

impl HistoryCopyKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ShortHash => "复制短提交哈希",
            Self::FullHash => "复制完整提交哈希",
            Self::Record => "复制提交记录",
            Self::Message => "复制提交信息",
        }
    }
}

pub(crate) fn short_commit_sha(sha: &str) -> String {
    sha.chars().take(8).collect()
}

pub fn remote_action_label(action: RemoteAction) -> &'static str {
    match action {
        RemoteAction::Fetch => "获取",
        RemoteAction::Pull => "拉取",
        RemoteAction::Push => "推送",
    }
}

#[derive(Debug, Default)]
pub struct RepositoryState {
    pub history: bool,
    pub repo_path: Option<String>,
    pub generation: u64,
    pub loading: bool,
    pub limit: usize,
    pub snapshot: RepositorySnapshot,
    pub selected: Option<String>,
    pub detail: Option<HistoryDetail>,
    pub selected_file: Option<usize>,
    pub file_menu: Option<usize>,
    pub detail_loading: bool,
    pub(crate) show_full_hash: bool,
    pub(crate) commit_menu: Option<(String, iced::Point)>,
    pub(crate) copy_request: u64,
    pub(crate) copied_hashes: HashMap<(String, HistoryCopyKind), u64>,
    pub error: Option<desktop_i18n::workflow::Feedback>,
    // 独立于视图刷新，切换仓库时仍保留正在执行的操作锁。
    pub remote_busy: bool,
    pub remote_action: Option<RemoteAction>,
    pub remote_animation_frame: u16,
}
