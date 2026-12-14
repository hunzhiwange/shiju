use crate::instructions::build_shell_policy_instructions;

#[test]
fn build_shell_policy_instructions_lists_allowlist() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Supervised,
        allowed_commands: vec!["grep".into(), "cat".into(), "grep".into()],
        ..config_security::AutonomyConfig::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("## Bash Policy"));
    assert!(instructions.contains("Autonomy level: `supervised`"));
    assert!(instructions.contains("`cat`"));
    assert!(instructions.contains("`grep`"));
}

#[test]
fn build_shell_policy_instructions_handles_wildcard() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::Full,
        allowed_commands: vec!["*".into()],
        ..config_security::AutonomyConfig::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("Autonomy level: `full`"));
    assert!(instructions.contains("wildcard `*`"));
}

#[test]
fn build_shell_policy_instructions_read_only_disables_shell() {
    let autonomy = config_security::AutonomyConfig {
        level: agent_security::AutonomyLevel::ReadOnly,
        ..config_security::AutonomyConfig::default()
    };

    let instructions = build_shell_policy_instructions(&autonomy);

    assert!(instructions.contains("Autonomy level: `read_only`"));
    assert!(instructions.contains("Bash execution is disabled"));
}
