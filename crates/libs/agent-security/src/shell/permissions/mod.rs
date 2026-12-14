use std::path::PathBuf;

use crate::policy::AutonomyLevel;
use crate::shell::security::SecurityFinding;

pub mod mode;
pub mod rules;
pub mod sandbox_allow;
pub mod warning;

pub use mode::PermissionMode;
pub use rules::{PermissionRule, RuleAction, RuleCondition, RuleEngine, RulePattern};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Permission {
    Allow,
    Deny { reason: String },
    Ask { reason: String, warning: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PermissionResult {
    pub permission: Option<Permission>,
    pub security_findings: Vec<SecurityFinding>,
}

impl PermissionResult {
    pub fn allow() -> Self {
        Self { permission: Some(Permission::Allow), security_findings: Vec::new() }
    }

    pub fn deny(reason: impl Into<String>) -> Self {
        Self {
            permission: Some(Permission::Deny { reason: reason.into() }),
            security_findings: Vec::new(),
        }
    }

    pub fn ask(reason: impl Into<String>, warning: Option<String>) -> Self {
        Self {
            permission: Some(Permission::Ask { reason: reason.into(), warning }),
            security_findings: Vec::new(),
        }
    }

    pub fn with_findings(mut self, findings: Vec<SecurityFinding>) -> Self {
        self.security_findings = findings;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionContext {
    pub autonomy: AutonomyLevel,
    pub in_sandbox: bool,
    pub mode: PermissionMode,
    pub approved: bool,
    pub workspace_dir: PathBuf,
    pub allowed_roots: Vec<PathBuf>,
}

impl PermissionContext {
    pub fn new(autonomy: AutonomyLevel, workspace_dir: PathBuf) -> Self {
        Self {
            autonomy,
            in_sandbox: false,
            mode: PermissionMode::Normal,
            approved: false,
            workspace_dir,
            allowed_roots: Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod rules_tests;

#[cfg(test)]
#[path = "sandbox_allow_tests.rs"]
mod sandbox_allow_tests;

#[cfg(test)]
#[path = "mode_tests.rs"]
mod mode_tests;

#[cfg(test)]
#[path = "warning_tests.rs"]
mod warning_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
