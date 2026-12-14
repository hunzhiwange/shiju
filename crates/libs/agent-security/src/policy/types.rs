pub use config_security::{AutonomyLevel, ShellRedirectPolicy};

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRiskLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolOperation {
    Read,
    Act,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteState {
    None,
    Single,
    Double,
}

impl fmt::Display for CommandRiskLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandRiskLevel::Low => write!(f, "low"),
            CommandRiskLevel::Medium => write!(f, "medium"),
            CommandRiskLevel::High => write!(f, "high"),
        }
    }
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
