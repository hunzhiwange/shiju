use super::{
    ApprovalLogEntry, ApprovalManager, ApprovalRequest, ApprovalResponse, prompt_cli_interactive,
    summarize_args,
};
use chrono::Utc;
use config_security::{AutonomyConfig, AutonomyLevel};
use std::collections::{HashMap, HashSet};

impl ApprovalManager {
    /// 从自主配置创建审批管理器实例。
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

    /// 检查工具调用是否需要交互式审批。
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

    /// 记录审批决策并更新会话状态。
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

    /// 获取审计日志的快照。
    pub fn audit_log(&self) -> Vec<ApprovalLogEntry> {
        self.audit_log.lock().clone()
    }

    /// 获取当前会话白名单的副本。
    pub fn session_allowlist(&self) -> HashSet<String> {
        self.session_allowlist.lock().clone()
    }

    /// 授予特定工具的会话级非 CLI 审批权限。
    pub fn grant_non_cli_session(&self, tool_name: &str) {
        let mut allowlist = self.non_cli_allowlist.lock();
        allowlist.insert(tool_name.to_string());
    }

    /// 撤销特定工具的会话级非 CLI 审批权限。
    pub fn revoke_non_cli_session(&self, tool_name: &str) -> bool {
        let mut allowlist = self.non_cli_allowlist.lock();
        allowlist.remove(tool_name)
    }

    /// 检查特定工具是否已获得非 CLI 会话审批。
    pub fn is_non_cli_session_granted(&self, tool_name: &str) -> bool {
        let allowlist = self.non_cli_allowlist.lock();
        allowlist.contains(tool_name)
    }

    /// 获取当前非 CLI 会话白名单的副本。
    pub fn non_cli_session_allowlist(&self) -> HashSet<String> {
        self.non_cli_allowlist.lock().clone()
    }

    /// 授予一个非 CLI"一次性允许所有工具"令牌。
    pub fn grant_non_cli_allow_all_once(&self) -> u32 {
        let mut remaining = self.non_cli_allow_all_once_remaining.lock();
        *remaining = remaining.saturating_add(1);
        *remaining
    }

    /// 消费一个非 CLI"一次性允许所有工具"令牌。
    pub fn consume_non_cli_allow_all_once(&self) -> bool {
        let mut remaining = self.non_cli_allow_all_once_remaining.lock();
        if *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        true
    }

    /// 获取剩余的非 CLI"一次性允许所有工具"令牌数。
    pub fn non_cli_allow_all_once_remaining(&self) -> u32 {
        *self.non_cli_allow_all_once_remaining.lock()
    }

    /// 应用运行时 + 持久化的审批授予语义。
    pub fn apply_persistent_runtime_grant(&self, tool_name: &str) {
        {
            let mut auto = self.auto_approve.write();
            auto.insert(tool_name.to_string());
        }

        let mut always = self.always_ask.write();
        always.remove(tool_name);
    }

    /// 应用运行时 + 持久化的审批撤销语义。
    pub fn apply_persistent_runtime_revoke(&self, tool_name: &str) -> bool {
        let mut auto = self.auto_approve.write();
        auto.remove(tool_name)
    }

    /// 从配置热重载替换运行时持久化的非 CLI 策略。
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

    /// 获取运行时自动批准工具列表的快照。
    pub fn auto_approve_tools(&self) -> HashSet<String> {
        self.auto_approve.read().clone()
    }

    /// 获取运行时始终询问工具列表的快照。
    pub fn always_ask_tools(&self) -> HashSet<String> {
        self.always_ask.read().clone()
    }

    /// 在 CLI 上提示用户并返回其决策。
    pub fn prompt_cli(&self, request: &ApprovalRequest) -> ApprovalResponse {
        prompt_cli_interactive(request)
    }
}
