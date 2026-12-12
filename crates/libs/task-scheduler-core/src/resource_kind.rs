use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    WorkerSlot,
    Worktree,
    TeamCapacity,
    MergeTarget,
}

impl ResourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkerSlot => "worker_slot",
            Self::Worktree => "worktree",
            Self::TeamCapacity => "team_capacity",
            Self::MergeTarget => "merge_target",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "worker_slot" => Ok(Self::WorkerSlot),
            "worktree" => Ok(Self::Worktree),
            "team_capacity" => Ok(Self::TeamCapacity),
            "merge_target" => Ok(Self::MergeTarget),
            other => bail!("unsupported resource kind: {other}"),
        }
    }
}
