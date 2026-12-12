use super::create_runtime;
use config_security::SandboxConfig;

#[test]
fn sandbox_switch_selects_runtime_and_uses_sandbox_quota() {
    let mut sandbox = SandboxConfig::default();
    assert_eq!(create_runtime(&sandbox).name(), "native");
    sandbox.enabled = true;
    sandbox.docker.memory_limit_mb = Some(256);
    let runtime = create_runtime(&sandbox);
    assert_eq!(runtime.name(), "docker");
    assert_eq!(runtime.memory_budget(), 256 * 1024 * 1024);
}
