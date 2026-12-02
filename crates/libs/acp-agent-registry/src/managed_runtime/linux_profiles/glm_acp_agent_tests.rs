use super::super::{Profile, profile};

#[test]
fn acp_linux_glm_acp_agent_installer_is_scoped_to_v5_targets() {
    let v5_target = cfg!(all(
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ));
    let registered = profile("glm-acp-agent");
    assert_eq!(matches!(registered, Profile::Existing), v5_target);
    assert_eq!(
        registered.install_supported(),
        if v5_target { None } else { Some(false) }
    );
}
