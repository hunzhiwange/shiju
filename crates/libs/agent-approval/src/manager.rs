use super::{ApprovalLogEntry, ApprovalResponse, PendingNonCliApprovalRequest};
use config_security::AutonomyLevel;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct ApprovalManager {
    pub(super) auto_approve: RwLock<HashSet<String>>,
    pub(super) always_ask: RwLock<HashSet<String>>,
    pub(super) autonomy_level: AutonomyLevel,
    pub(super) session_allowlist: Mutex<HashSet<String>>,
    pub(super) non_cli_allowlist: Mutex<HashSet<String>>,
    pub(super) non_cli_allow_all_once_remaining: Mutex<u32>,
    pub(super) pending_non_cli_requests: Mutex<HashMap<String, PendingNonCliApprovalRequest>>,
    pub(super) resolved_non_cli_requests: Mutex<HashMap<String, ApprovalResponse>>,
    pub(super) audit_log: Mutex<Vec<ApprovalLogEntry>>,
}
