use std::env;
use std::fs;
use std::path::PathBuf;

const WINDOWS_CONTRACT_KEYS: &[&str] = &[
    "aionrs",
    "amp-acp",
    "antigravity",
    "auggie",
    "autohand",
    "claude",
    "codebuddy",
    "codex",
    "copilot",
    "cortex-code",
    "corust-agent",
    "cursor",
    "deepagents",
    "dimcode",
    "dirac",
    "droid",
    "employee-acp",
    "gemini",
    "glm-acp-agent",
    "goose",
    "grok",
    "harn",
    "hermes",
    "iflow",
    "junie",
    "kilocode",
    "kimi",
    "kiro",
    "mimo-code",
    "nova",
    "omp",
    "openclaw",
    "opencode",
    "pi",
    "poolside",
    "qoder",
    "qwen",
    "sigit",
    "snow",
    "stakpak",
    "trae",
    "vibe",
    "vtcode",
];

// Level 9 activates longer-distance matching across x86_64/aarch64 manifest tables,
// shrinking the 27.5 MB JSON set to ~3.1 MB (~88.5% reduction) in ~0.5s.
const ZSTD_COMPRESSION_LEVEL: i32 = 9;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let windows_dir = manifest_dir.join("src/managed_runtime/windows");
    println!("cargo:rerun-if-changed={}", windows_dir.display());

    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let output_dir = out_dir.join("windows_contracts");
    fs::create_dir_all(&output_dir).expect("create windows_contracts output dir");

    for key in WINDOWS_CONTRACT_KEYS {
        let source_path = windows_dir.join(format!("{key}.json"));
        println!("cargo:rerun-if-changed={}", source_path.display());

        let raw = fs::read(&source_path)
            .unwrap_or_else(|err| panic!("read {}: {err}", source_path.display()));
        let compressed = zstd::encode_all(raw.as_slice(), ZSTD_COMPRESSION_LEVEL)
            .unwrap_or_else(|err| panic!("compress {}: {err}", source_path.display()));
        let output_path = output_dir.join(format!("{key}.json.zst"));
        fs::write(&output_path, compressed)
            .unwrap_or_else(|err| panic!("write {}: {err}", output_path.display()));
    }
}
