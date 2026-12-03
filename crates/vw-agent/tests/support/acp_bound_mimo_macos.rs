//! Bind MiMo fixtures only to independently reviewed executable digests.
use std::{fs, path::Path};

use serde_json::Value;
use sha2::{Digest, Sha256};

const CONTRACTS: &str =
    include_str!("../../../libs/acp-agent-registry/src/managed_runtime/contracts.json");
const ENTRY: &str = "config/acp-runtime/mimo-code-0.1.17-model-source-v1/mimo";
// Trust roots live in source, never in the supplied build receipt.
const HISTORICAL_SHA256: &str = "c086c1bd5c4ada962880f7636de5b07fc442db19edccf3e383887f6f3c47f7ae";
const REBUILT_SHA256: &str = "499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1";
const LOCK: &str = "5d28aa8cb809436d83dfa503d3dd48ca299b835a23d2e91adf255c87136baa18";

pub(super) fn prepare(bytes: &[u8], home: &Path) -> Result<Vec<u8>, String> {
    let read = |path| fs::read(path).map_err(|_| "MiMo reviewed build input missing".to_owned());
    let root = home.canonicalize().map_err(|_| "MiMo fixture HOME missing")?;
    let entry = root.join(ENTRY).canonicalize().map_err(|_| "MiMo executable missing")?;
    let receipt = root
        .join(ENTRY)
        .with_file_name("build-receipt.json")
        .canonicalize()
        .map_err(|_| "MiMo build receipt missing")?;
    if !entry.starts_with(&root) || !receipt.starts_with(&root) {
        return Err("MiMo build input escaped fixture HOME".into());
    }
    let receipt: Value =
        serde_json::from_slice(&read(receipt)?).map_err(|_| "Invalid MiMo build receipt")?;
    let executable = read(entry)?;
    if !executable.starts_with(&[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1]) {
        return Err("MiMo build is not native Darwin arm64".into());
    }
    let digest = hex::encode(Sha256::digest(&executable));
    bind_reviewed_card(bytes, &receipt, &digest)
}

fn bind_reviewed_card(bytes: &[u8], receipt: &Value, digest: &str) -> Result<Vec<u8>, String> {
    if !matches!(digest, HISTORICAL_SHA256 | REBUILT_SHA256) {
        return Err("MiMo executable is not an independently reviewed artifact".into());
    }
    let contracts: Value = serde_json::from_str(CONTRACTS).map_err(|_| "Invalid MiMo contract")?;
    let contract = &contracts["mimo-code"];
    for field in ["version", "source_sha256", "patch_sha256"] {
        if !contract[field].is_string() || receipt[field] != contract[field] {
            return Err(format!("MiMo build provenance mismatch: {field}"));
        }
    }
    if receipt["sha256"] != digest {
        return Err("MiMo build executable checksum mismatch".into());
    }
    // The original reviewed artifact predates these extra receipt fields. Its
    // fixed executable digest remains the trust root; reject conflicting extras.
    let rebuilt = digest == REBUILT_SHA256;
    for (field, expected) in [
        ("bun_sha256", contract["bun_sha256"].as_str().ok_or("Invalid MiMo Bun contract")?),
        ("host", "aarch64-apple-darwin"),
        ("lock_sha256", LOCK),
    ] {
        if (rebuilt || !receipt[field].is_null()) && receipt[field] != expected {
            return Err(format!("MiMo build provenance mismatch: {field}"));
        }
    }
    let mut card: Value = serde_json::from_slice(bytes).map_err(|_| "Invalid MiMo fixture")?;
    if card["platform"] != "macos" || card["key"] != "mimo-code" {
        return Err("MiMo fixture identity mismatch".into());
    }
    let runtime = &mut card["hosts"]["aarch64-apple-darwin"]["runtime"];
    if runtime["entry"] != ENTRY
        || runtime["version"] != contract["version"]
        || runtime["discovery"] != "reviewed"
    {
        return Err("MiMo fixture runtime identity mismatch".into());
    }
    // Production discovery and executable verification still run after this.
    // Only the two reviewed builds can reach this point, regardless of receipt claims.
    runtime["sha256"] = Value::String(digest.to_owned());
    serde_json::to_vec(&card).map_err(|_| "Cannot encode MiMo fixture".into())
}

#[cfg(test)]
#[path = "acp_bound_mimo_macos_tests.rs"]
mod tests;
