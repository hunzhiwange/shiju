use crate::bus;

pub const READY: bus::Definition = bus::Definition { r#type: "worktree.ready" };

pub const FAILED: bus::Definition = bus::Definition { r#type: "worktree.failed" };
