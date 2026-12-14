use super::{
    ApprovalLogEntry, ApprovalManager, ApprovalRequest, ApprovalResponse, prompt_cli_interactive,
    summarize_args,
};
use chrono::Utc;
use config_security::{AutonomyConfig, AutonomyLevel};
use std::collections::{HashMap, HashSet};

impl ApprovalManager {
    pub fn from_config(config: &AutonomyConfig) -> Self {
        Self {
            auto_approve: parking_lot::RwLock::new(config.auto_approve.iter().cloned().collect()),
            always_ask: parking_lot::RwLock::new(config.always_ask.iter().cloned().collect()),
            autonomy_level: config.level,
            session_allowlist: parking_lot::Mutex::new(HashSet::new()),
            non_cli_allowlist: parking_lot::Mutex::new(HashSet::new()),
            non_cli_allow_all_once_remaining: parking_lot::Mutex::new(0),
            pending_non_cli_requests: parking_lot::Mutex::new(HashMap::new()),
            resolved_non_cli_requests: parking_lot::Mutex::new(HashMap::new()),
            audit_log: parking_lot::Mutex::new(Vec::new()),
        }
    }

    pub fn needs_approval(&self, tool_name: &str) -> bool {
        if self.autonomy_level == AutonomyLevel::Full {
            return false;
        }

        if self.autonomy_level == AutonomyLevel::ReadOnly {
            return false;
        }

        if self.always_ask.read().contains(tool_name) {
            return true;
        }

        if self.auto_approve.read().contains(tool_name) {
            return false;
        }

        let allowlist = self.session_allowlist.lock();
        if allowlist.contains(tool_name) {
            return false;
        }

        true
    }

    pub fn record_decision(
        &self,
        tool_name: &str,
        args: &serde_json::Value,
        decision: ApprovalResponse,
        channel: &str,
    ) {
        if decision == ApprovalResponse::Always {
            let mut allowlist = self.session_allowlist.lock();
            allowlist.insert(tool_name.to_string());
        }

        let summary = summarize_args(args);
        let entry = ApprovalLogEntry {
            timestamp: Utc::now().to_rfc3339(),
            tool_name: tool_name.to_string(),
            arguments_summary: summary,
            decision,
            channel: channel.to_string(),
        };
        let mut log = self.audit_log.lock();
        log.push(entry);
    }

    pub fn audit_log(&self) -> Vec<ApprovalLogEntry> {
        self.audit_log.lock().clone()
    }

    pub fn session_allowlist(&self) -> HashSet<String> {
        self.session_allowlist.lock().clone()
    }

    pub fn grant_non_cli_session(&self, tool_name: &str) {
        let mut allowlist = self.non_cli_allowlist.lock();
        allowlist.insert(tool_name.to_string());
    }

    pub fn revoke_non_cli_session(&self, tool_name: &str) -> bool {
        let mut allowlist = self.non_cli_allowlist.lock();
        allowlist.remove(tool_name)
    }

    pub fn is_non_cli_session_granted(&self, tool_name: &str) -> bool {
        let allowlist = self.non_cli_allowlist.lock();
        allowlist.contains(tool_name)
    }

    pub fn non_cli_session_allowlist(&self) -> HashSet<String> {
        self.non_cli_allowlist.lock().clone()
    }

    pub fn grant_non_cli_allow_all_once(&self) -> u32 {
        let mut remaining = self.non_cli_allow_all_once_remaining.lock();
        *remaining = remaining.saturating_add(1);
        *remaining
    }

    pub fn consume_non_cli_allow_all_once(&self) -> bool {
        let mut remaining = self.non_cli_allow_all_once_remaining.lock();
        if *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        true
    }

    pub fn non_cli_allow_all_once_remaining(&self) -> u32 {
        *self.non_cli_allow_all_once_remaining.lock()
    }

    pub fn apply_persistent_runtime_grant(&self, tool_name: &str) {
        {
            let mut auto = self.auto_approve.write();
            auto.insert(tool_name.to_string());
        }

        let mut always = self.always_ask.write();
        always.remove(tool_name);
    }

    pub fn apply_persistent_runtime_revoke(&self, tool_name: &str) -> bool {
        let mut auto = self.auto_approve.write();
        auto.remove(tool_name)
    }

    pub fn replace_runtime_approval_lists(
        &self,
        auto_approve: &[String],
        always_ask: &[String],
    ) {
        {
            let mut auto = self.auto_approve.write();
            *auto = auto_approve.iter().cloned().collect();
        }
        {
            let mut always = self.always_ask.write();
            *always = always_ask.iter().cloned().collect();
        }
    }

    pub fn auto_approve_tools(&self) -> HashSet<String> {
        self.auto_approve.read().clone()
    }

    pub fn always_ask_tools(&self) -> HashSet<String> {
        self.always_ask.read().clone()
    }

    pub fn prompt_cli(&self, request: &ApprovalRequest) -> ApprovalResponse {
        prompt_cli_interactive(request)
    }
}
