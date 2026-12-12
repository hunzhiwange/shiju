use super::*;

#[test]
fn autonomy_default_is_supervised() {
    assert_eq!(SecurityPolicy::default().autonomy, AutonomyLevel::Supervised);
    assert_eq!(AutonomyLevel::default(), AutonomyLevel::Full);
}

#[test]
fn autonomy_serde_roundtrip() {
    let json = serde_json::to_string(&AutonomyLevel::Full).unwrap();
    assert_eq!(json, "\"full\"");
    let parsed: AutonomyLevel = serde_json::from_str("\"readonly\"").unwrap();
    assert_eq!(parsed, AutonomyLevel::ReadOnly);
    let parsed2: AutonomyLevel = serde_json::from_str("\"supervised\"").unwrap();
    assert_eq!(parsed2, AutonomyLevel::Supervised);
}

#[test]
fn can_act_readonly_false() {
    assert!(!readonly_policy().can_act());
}

#[test]
fn can_act_supervised_true() {
    assert!(default_policy().can_act());
}

#[test]
fn can_act_full_true() {
    assert!(full_policy().can_act());
}

#[test]
fn enforce_tool_operation_read_allowed_in_readonly_mode() {
    let p = readonly_policy();
    assert!(p.enforce_tool_operation(ToolOperation::Read, "memory_recall").is_ok());
}

#[test]
fn enforce_tool_operation_act_blocked_in_readonly_mode() {
    let p = readonly_policy();
    let err = p.enforce_tool_operation(ToolOperation::Act, "memory_store").unwrap_err();
    assert!(err.contains("read-only mode"));
}

#[test]
fn readonly_only_allows_safe_readonly_commands() {
    let p = SecurityPolicy {
        autonomy: AutonomyLevel::ReadOnly,
        allowed_commands: vec!["ls".into(), "cat".into(), "touch".into()],
        ..SecurityPolicy::default()
    };
    assert!(p.is_command_allowed("ls"));
    assert!(p.is_command_allowed("cat"));
    assert!(!p.is_command_allowed("touch file.txt"));
    assert!(!p.can_act());
}

#[test]
fn supervised_allows_listed_commands() {
    let p = SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        allowed_commands: vec!["git".into()],
        ..SecurityPolicy::default()
    };
    assert!(p.is_command_allowed("git status"));
    assert!(!p.is_command_allowed("docker ps"));
}
