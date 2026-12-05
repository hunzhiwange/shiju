//! 聊天工具卡片共享的文件变更、探索项与命令摘要类型。

/// 单个文件的增删统计及差异预览正文。
#[derive(Clone)]
pub struct ChangeFile {
    /// 文件路径（相对路径）
    pub path: String,
    /// 新增的代码行数
    pub additions: usize,
    /// 删除的代码行数
    pub deletions: usize,
    /// 变更前的完整文件内容
    pub before: String,
    /// 变更后的完整文件内容
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeFileSummary {
    pub kind: char,
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
}

/// 探索组中的原始工具块及其在消息中的索引。
pub struct ExploreItem {
    /// 产生此探索项的工具索引
    pub tool_idx: usize,
    /// 原始数据字符串
    pub raw: String,
}

/// 连续命令摘要中的单条命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandItem {
    /// 原始工具块在消息中的工具索引。
    pub tool_idx: usize,
    /// 原始工具块，用于复用单条 Bash 视图。
    pub raw: String,
}

/// 探索组的哨兵索引，区别于消息中的单个工具索引。
pub const EXPLORE_GROUP_TOOL_IDX: usize = u32::MAX as usize;
