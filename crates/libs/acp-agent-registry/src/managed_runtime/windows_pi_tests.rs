use super::*;
use serde_json::json;

const ADAPTER: &str = "node_modules/pi-acp/dist/index.js";
const ENGINE: &str = "engine/node_modules/@mariozechner/pi-coding-agent/dist/cli.js";

#[test]
fn windows_pi_component_contract_binds_both_native_targets_without_model_advertising() {
    for arch in ["x86_64", "aarch64"] {
        let (Target::Reviewed { artifact }, (_, patch)) = select("pi", arch).unwrap() else {
            panic!("Pi requires the fixed upstream component installation");
        };
        assert!(matches!(artifact.archive_format, ArchiveFormat::Components));
        assert!(artifact.components.len() > 100);
        assert_eq!(artifact.contract.bin, "node.exe");
        assert_eq!(artifact.script.as_deref(), Some(ADAPTER));
        assert!(artifact.args.is_empty());
        assert_eq!(
            artifact.contract.files[ENGINE],
            "e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa"
        );
        assert!(!artifact.cli_local && !artifact.session_model);
        assert!(artifact.validate(patch).is_ok());
        assert_eq!(artifact.original.len(), 1);
        assert_ne!(artifact.original[ADAPTER], artifact.contract.files[ADAPTER]);
    }
}

fn node_image(arch: &str) -> Vec<u8> {
    let mut bytes = vec![0; 256];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[68..70].copy_from_slice(&machine(arch).unwrap().to_le_bytes());
    bytes[84..86].copy_from_slice(&112u16.to_le_bytes());
    bytes[86..88].copy_from_slice(&2u16.to_le_bytes());
    bytes[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    bytes
}

#[test]
fn windows_pi_installed_identity_checks_node_script_engine_and_complete_argv() {
    for arch in ["x86_64", "aarch64"] {
        let root = tempfile::tempdir().unwrap();
        let node = node_image(arch);
        let adapter = b"// fixed adapter\n";
        let engine = b"// fixed engine\n";
        let node_hash = hex::encode(Sha256::digest(&node));
        let adapter_hash = hex::encode(Sha256::digest(adapter));
        let engine_hash = hex::encode(Sha256::digest(engine));
        let value = json!({
            "layout": "standalone", "package": "pi-acp", "version": "fixture-v1",
            "bin": "node.exe", "script": ADAPTER, "args": [], "archive_format": "components",
            "components": [
                {"format": "raw", "url": "https://nodejs.org/fixture.exe", "size": node.len(),
                 "sha256": node_hash, "files": {"node.exe": {"sha256": node_hash, "size": node.len()}}},
                {"format": "npm_tgz", "url": "https://registry.npmjs.org/adapter.tgz",
                 "size": 128, "sha256": "a".repeat(64), "unpacked_size": 10240,
                 "prefix": "node_modules/pi-acp",
                 "files": {"dist/index.js": {"sha256": adapter_hash, "size": adapter.len()}}},
                {"format": "npm_tgz", "url": "https://registry.npmjs.org/engine.tgz",
                 "size": 128, "sha256": "b".repeat(64), "unpacked_size": 10240,
                 "prefix": "engine/node_modules/@mariozechner/pi-coding-agent",
                 "files": {"dist/cli.js": {"sha256": engine_hash, "size": engine.len()}}}
            ],
            "files": {"node.exe": node_hash, ADAPTER: adapter_hash, ENGINE: engine_hash}
        });
        let artifact: NativeArtifact = serde_json::from_value(value).unwrap();
        artifact.validate(b"").unwrap();
        for (name, bytes) in [
            ("node.exe", node.as_slice()),
            (ADAPTER, adapter.as_slice()),
            (ENGINE, engine.as_slice()),
        ] {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let installed = verify_native(root.path(), &artifact, arch).unwrap();
        assert_eq!(installed.1, vec![root.path().join(ADAPTER).to_str().unwrap().to_owned()]);
        verify_script_identity(installed.clone(), &installed.0, Some(&installed.1)).unwrap();
        assert!(verify_script_identity(installed.clone(), &installed.0, None).is_err());
        let mut extra = installed.1.clone();
        extra.push("--eval".into());
        assert!(verify_script_identity(installed.clone(), &installed.0, Some(&extra)).is_err());
        std::fs::write(root.path().join(ENGINE), b"changed engine").unwrap();
        assert!(verify_native(root.path(), &artifact, arch).is_err());
    }
}
