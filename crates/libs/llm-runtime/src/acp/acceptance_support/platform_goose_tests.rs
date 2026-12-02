use serde_json::Value;
use std::{path::Path, process::Command};

#[test]
#[ignore = "requires Linux GNU and current shiju, acp and aionrs-acp binaries"]
fn acp_platform_goose_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let output = tempfile::tempdir().unwrap();
    let report = output.path().join("goose-platform.json");
    let mut command = Command::new("python3");
    command.arg(root.join("scripts/verify_acp_linux_backend.py")).args(["--agent", "goose"]);
    for (flag, variable) in [
        ("--gateway-bin", "SHIJU_ACP_GOOSE_GATEWAY_BIN"),
        ("--acp-bin", "SHIJU_ACP_GOOSE_ACP_BIN"),
        ("--aionrs-bin", "SHIJU_ACP_GOOSE_AIONRS_BIN"),
    ] {
        let binary = std::env::var_os(variable).unwrap_or_else(|| panic!("set {variable}"));
        command.arg(flag).arg(Path::new(&binary).canonicalize().unwrap());
    }
    let status = command.arg("--output").arg(&report).status().unwrap();
    let evidence: Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    assert_eq!(evidence["architecture"], std::env::consts::ARCH);
    assert_eq!(evidence["gateway_cleanup"], "passed");
    let phases = &evidence["phases"];
    for phase in [
        "installation",
        "launch",
        "cli_local",
        "continuation",
        "cancellation",
        "recovery",
        "cleanup",
    ] {
        assert_eq!(phases[phase]["status"], "passed", "{phase}: {evidence}");
    }
    assert_eq!(phases["cli_local"]["upstream"], "loopback");
    for phase in ["session_model", "mounts", "approval"] {
        assert_eq!(phases[phase]["status"], "blocked", "{phase}: {evidence}");
    }
    assert_eq!(phases["session_model"]["rejections"], 1);
    assert_eq!(phases["mounts"]["rejections"], 2);
    assert_eq!(evidence["error"]["category"], "incomplete_acceptance");
    assert_eq!(status.code(), Some(1));
}
