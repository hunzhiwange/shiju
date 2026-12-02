use serde_json::Value;
use std::{path::Path, process::Command};

#[test]
#[ignore = "requires Linux gateway, ACP binaries, and access to the pinned npm release"]
fn acp_platform_grok_contract() {
    let binary = |name| {
        let path =
            std::env::var_os(name).unwrap_or_else(|| panic!("set {name} to the Linux binary"));
        Path::new(&path).canonicalize().unwrap()
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let temp = tempfile::tempdir().unwrap();
    let report = temp.path().join("grok.json");
    let status = Command::new("/usr/bin/python3")
        .arg(root.join("scripts/verify_acp_linux_backend.py"))
        .args(["--agent", "grok", "--gateway-bin"])
        .arg(binary("SHIJU_ACP_GROK_GATEWAY_BIN"))
        .arg("--acp-bin")
        .arg(binary("SHIJU_ACP_GROK_ACP_BIN"))
        .arg("--aionrs-bin")
        .arg(binary("SHIJU_ACP_GROK_AIONRS_BIN"))
        .arg("--output")
        .arg(&report)
        .status()
        .unwrap();
    let evidence: Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();

    assert_eq!(status.code(), Some(1), "{evidence}");
    assert_eq!(evidence["error"]["category"], "incomplete_acceptance", "{evidence}");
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
        assert_eq!(phases[phase]["status"], "passed", "{evidence}");
        assert!(phases[phase]["effects"].as_u64().unwrap() > 0);
    }
    assert_eq!(phases["cli_local"]["upstream"], "loopback");
    for phase in ["session_model", "mounts", "approval"] {
        assert_eq!(phases[phase]["status"], "blocked", "{evidence}");
        assert!(phases[phase]["rejections"].as_u64().unwrap() > 0);
    }
}
