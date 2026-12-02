use crate::{
    install::{builtin_agent_install_supported, manual_install_commands},
    managed_runtime::{discover_linux_builtin_command, reviewed_agent_command},
};

#[test]
fn acp_linux_pi_keeps_official_install_without_discovering_managed_runtime() {
    assert!(builtin_agent_install_supported("pi"));
    assert!(manual_install_commands("pi").iter().any(|command| command.contains("pi-acp")));
    assert_eq!(discover_linux_builtin_command("pi"), Ok(None));
    assert_eq!(reviewed_agent_command("pi"), Ok(None));
}
