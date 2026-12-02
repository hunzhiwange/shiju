use serde_json::Value;
use std::{env, path::Path, process::Command};

#[test]
#[ignore = "requires Linux GNU, the pinned Nova archive, Node.js and authorized test consent"]
fn acp_linux_nova_native_candidate_contract() {
    let archive = env::var_os("SHIJU_ACP_NOVA_ARCHIVE")
        .expect("set SHIJU_ACP_NOVA_ARCHIVE to the pinned Nova 1.1.65 archive");
    let consent = env::var_os("ACP_NOVA_TEST_CONSENT")
        .expect("set ACP_NOVA_TEST_CONSENT to the authorized test consent file");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let result = Command::new("python3")
        .env("PYTHONPATH", root.join("scripts"))
        .args(["-m", "acp_skill_coexistence.nova_linux_acceptance", "--archive"])
        .arg(archive)
        .arg("--consent")
        .arg(consent)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "Nova candidate acceptance failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let evidence: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(evidence["scope"], "native_candidate");
    assert_eq!(evidence["architecture"], std::env::consts::ARCH);
    assert_eq!(evidence["artifact"]["version"], "1.1.65");
    assert_eq!(evidence["artifact"]["revision"], "nova-1.1.65-model-source-v5");
    assert_eq!(
        evidence["artifact"]["files"]["dist/cli.js"],
        "904c873dae2a9eba307496bfa72bbbf3df84372711166a0540a1b58bbd077249"
    );

    let turns = evidence["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 4);
    for (turn, phase) in turns.iter().zip(["baseline", "mounted", "rejected", "removed"]) {
        assert_eq!(turn["phase"], phase);
        let tool_results = if matches!(phase, "mounted" | "rejected") { 7 } else { 4 };
        assert_eq!(turn["tool_results"], tool_results);
        assert!(turn["model_requests"].as_u64().unwrap() > tool_results);
        assert_eq!(turn["continuation_requests"], 1);
        assert_eq!(turn["mcp_executions"], u64::from(phase == "mounted"));
        assert_eq!(
            turn["approvals"],
            match phase {
                "mounted" => serde_json::json!(["allow_once"]),
                "rejected" => serde_json::json!(["reject_once"]),
                _ => serde_json::json!([]),
            }
        );
        if phase == "mounted" {
            assert_eq!(turn["recovered_without_mounts"], 1);
        }
    }
}
