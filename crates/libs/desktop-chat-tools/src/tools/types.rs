#[derive(Clone)]
pub struct ChangeFile {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeFileSummary {
    pub kind: char,
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
}

pub struct ExploreItem {
    pub tool_idx: usize,
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandItem {
    pub tool_idx: usize,
    pub raw: String,
}

pub const EXPLORE_GROUP_TOOL_IDX: usize = u32::MAX as usize;
