use super::*;
use serde_json::json;

const LINK: &str = "node_modules/@playwright/mcp/node_modules/.bin/playwright-core";
const SOURCE: &str = "node_modules/@playwright/mcp/node_modules/playwright-core/cli.js";

fn fixture_value() -> serde_json::Value {
    json!({
        "status": "reviewed", "layout": "standalone", "package": "fixture",
        "version": "1.2.46+123", "bin": "cortex.exe", "args": ["acp", "serve"],
        "archive_format": "tar_gz", "archive_url": "https://example.invalid/cortex.tar.gz",
        "archive_sha256": "a".repeat(64), "archive_size": 4096,
        "archive_unpacked_size": 10_240, "archive_root": "coco-1.2.46+123-windows-arm64",
        "archive_links": {(LINK): {"type": "symlink", "target": "../playwright-core/cli.js", "source": SOURCE}},
        "archive_empty_directories": ["resources/empty"],
        "files": {
            "cortex.exe": "b".repeat(64),
            (LINK): hex::encode(Sha256::digest(PLAYWRIGHT_FORWARD)),
            (SOURCE): hex::encode(Sha256::digest(b"// original module")),
        }
    })
}

fn artifact(value: serde_json::Value) -> Box<NativeArtifact> {
    let Target::Reviewed { artifact } = serde_json::from_value(value).unwrap() else { panic!("fixture") };
    artifact
}

#[test]
fn windows_cortex_code_contracts_pin_complete_architecture_specific_trees() {
    for (arch, count, empty) in [("x86_64", 14_129, 2), ("aarch64", 7_802, 1)] {
        let (Target::Reviewed { artifact }, _) = select("cortex-code", arch).unwrap() else {
            panic!("Cortex install contract missing");
        };
        assert_eq!(artifact.contract.version, "1.2.46+175654.6f8561fd271f");
        assert_eq!(artifact.contract.bin, "cortex.exe");
        assert_eq!(artifact.args, ["acp", "serve"]);
        assert_eq!(artifact.contract.files.len(), count);
        assert_eq!(artifact.archive_empty_directories.len(), empty);
        assert_eq!(artifact.archive_links.len(), 2);
        assert!(!artifact.cli_local && !artifact.session_model);
        assert!(artifact.validate(b"").is_ok());
    }
}

#[test]
fn windows_cortex_code_rejects_link_redirection_cycles_and_output_changes() {
    let original = fixture_value();
    assert!(artifact(original.clone()).validate(b"").is_ok());
    for (field, value) in [
        ("type", json!("hardlink")),
        ("target", json!("../../../../outside.js")),
        ("target", json!("C:/outside.js")),
        ("source", json!(LINK)),
        ("source", json!("missing.js")),
        ("source", json!("node_modules/other/cli.js")),
    ] {
        let mut invalid = original.clone();
        invalid["archive_links"][LINK][field] = value;
        assert!(artifact(invalid).validate(b"").is_err(), "{field}");
    }
    let mut invalid = original.clone();
    invalid["files"][LINK] = json!("c".repeat(64));
    assert!(artifact(invalid).validate(b"").is_err());
    for path in ["../escape", "node_modules", SOURCE, "C:/outside"] {
        let mut invalid = original.clone();
        invalid["archive_empty_directories"] = json!([path]);
        assert!(artifact(invalid).validate(b"").is_err(), "{path}");
    }
    let mut invalid = original.clone();
    invalid["archive_format"] = json!("zip");
    invalid.as_object_mut().unwrap().remove("archive_root");
    invalid.as_object_mut().unwrap().remove("archive_unpacked_size");
    invalid["version"] = json!("1.0.0");
    assert!(artifact(invalid).validate(b"").is_err());
    let mut invalid = original;
    invalid["archive_empty_directories"] = json!(["resources/empty", "resources/empty"]);
    assert!(artifact(invalid).validate(b"").is_err());
}

#[test]
fn windows_cortex_code_discovery_checks_materialized_files_and_empty_directories() {
    let mut value = fixture_value();
    let mut pe = vec![0u8; 200];
    pe[..2].copy_from_slice(b"MZ");
    pe[60..64].copy_from_slice(&64u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    pe[68..70].copy_from_slice(&0xaa64u16.to_le_bytes());
    pe[86..88].copy_from_slice(&2u16.to_le_bytes());
    pe[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    value["files"]["cortex.exe"] = json!(hex::encode(Sha256::digest(&pe)));
    let artifact = artifact(value);
    let runtime = tempfile::tempdir().unwrap();
    for (name, data) in [("cortex.exe", pe.as_slice()), (LINK, PLAYWRIGHT_FORWARD), (SOURCE, b"// original module")] {
        let path = runtime.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }
    assert!(verify_native(runtime.path(), &artifact, "aarch64").is_err());
    std::fs::create_dir_all(runtime.path().join("resources/empty")).unwrap();
    let (entry, args) = verify_native(runtime.path(), &artifact, "aarch64").unwrap();
    assert_eq!(Path::new(&entry), runtime.path().join("cortex.exe"));
    assert_eq!(args, ["acp", "serve"]);
    assert!(verify_native(runtime.path(), &artifact, "x86_64").is_err());
    std::fs::write(runtime.path().join(LINK), b"replaced forwarding code").unwrap();
    assert!(verify_native(runtime.path(), &artifact, "aarch64").is_err());
    std::fs::write(runtime.path().join(LINK), PLAYWRIGHT_FORWARD).unwrap();
    std::fs::write(runtime.path().join(SOURCE), b"replacement target").unwrap();
    assert!(verify_native(runtime.path(), &artifact, "aarch64").is_err());
}
