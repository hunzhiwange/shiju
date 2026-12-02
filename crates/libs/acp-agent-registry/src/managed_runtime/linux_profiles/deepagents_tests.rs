use super::*;

#[test]
fn acp_linux_deepagents_installation_preserves_the_v5_route_on_gnu_targets() {
    assert_eq!(
        PROFILE.install_supported(),
        if cfg!(all(
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        )) {
            None
        } else {
            Some(false)
        }
    );
}
