//! Concrete host binding; shared history algorithms live in agent-loop.
pub use agent_loop::history::{trim_history, apply_compaction_summary, build_compaction_transcript};
