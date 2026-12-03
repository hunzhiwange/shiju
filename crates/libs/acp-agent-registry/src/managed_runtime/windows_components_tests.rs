use super::*;
use serde_json::{Value, json};

fn image(arch: &str, dll: bool) -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[68..70].copy_from_slice(&machine(arch).unwrap().to_le_bytes());
    bytes[84..86].copy_from_slice(&112u16.to_le_bytes());
    bytes[86..88].copy_from_slice(&(if dll { 0x2002u16 } else { 2u16 }).to_le_bytes());
    bytes[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    bytes
}

fn recipe(node: &[u8], addon: &[u8]) -> Value {
    let node_hash = hex::encode(Sha256::digest(node));
    let script = b"// fixed entry\n";
    let script_hash = hex::encode(Sha256::digest(script));
    let addon_hash = hex::encode(Sha256::digest(addon));
    json!({
        "status": "reviewed", "package": "@google/gemini-cli", "version": "fixture-v1",
        "layout": "standalone", "bin": "node.exe", "archive_format": "components",
        "script": "node_modules/@google/gemini-cli/bundle/gemini.js", "args": ["--experimental-acp"],
        "cli_local": false, "session_model": false,
        "components": [
            {"format": "raw", "url": "https://nodejs.org/fixture/node.exe",
             "sha256": node_hash, "size": node.len(),
             "files": {"node.exe": {"sha256": node_hash, "size": node.len()}}},
            {"format": "npm_tgz", "url": "https://registry.npmjs.org/fixture.tgz",
             "sha256": "a".repeat(64), "size": 256, "unpacked_size": 10240,
             "prefix": "node_modules/@google/gemini-cli",
             "files": {"bundle/gemini.js": {"sha256": script_hash, "size": script.len()}}},
            {"format": "npm_tgz", "url": "https://registry.npmjs.org/addon.tgz",
             "sha256": "b".repeat(64), "size": 128, "unpacked_size": 10240,
             "prefix": "node_modules/@lydell/node-pty-win32-fixture",
             "files": {"conpty.node": {"sha256": addon_hash, "size": addon.len()}}}
        ],
        "files": {"node.exe": node_hash,
                  "node_modules/@google/gemini-cli/bundle/gemini.js": script_hash,
                  "node_modules/@lydell/node-pty-win32-fixture/conpty.node": addon_hash}
    })
}

fn artifact(value: Value) -> Box<NativeArtifact> {
    let Target::Reviewed { artifact } = serde_json::from_value(value).unwrap() else {
        panic!("component fixture is not reviewed");
    };
    artifact
}

#[test]
fn windows_acp_components_select_gemini_both_architectures_with_complete_tree() {
    for arch in ["x86_64", "aarch64"] {
        let (Target::Reviewed { artifact }, (_, patch)) = select("gemini", arch).unwrap() else {
            panic!("Gemini component installation must be available");
        };
        assert!(matches!(artifact.archive_format, ArchiveFormat::Components));
        assert_eq!(artifact.components.len(), 5);
        assert_eq!(artifact.contract.files.len(), 475);
        assert_eq!(
            artifact.script.as_deref(),
            Some("node_modules/@google/gemini-cli/bundle/gemini.js")
        );
        assert!(artifact.contract.files.contains_key("LICENSE.node"));
        assert!(!artifact.cli_local && !artifact.session_model);
        assert!(artifact.archive_url.is_empty());
        assert!(artifact.validate(patch).is_ok());
    }
}

#[test]
fn windows_acp_components_require_complete_disjoint_pinned_inputs() {
    let valid = recipe(&image("x86_64", false), &image("x86_64", true));
    assert!(artifact(valid.clone()).validate(b"").is_ok());
    for (pointer, value) in [
        ("/components/0/size", json!(0)),
        ("/components/0/sha256", json!("invalid")),
        ("/components/0/url", json!("http://nodejs.org/node.exe")),
        ("/components/0/files/node.exe/size", json!(1)),
        ("/components/1/prefix", json!("../escape")),
        ("/components/1/unpacked_size", json!(512)),
        ("/archive_url", json!("https://example.invalid/unused.zip")),
        ("/archive_size", json!(100)),
        ("/files/extra.js", json!("a".repeat(64))),
        ("/script", json!("missing.js")),
    ] {
        let mut bad = valid.clone();
        // Some rejection cases add new fields rather than editing existing ones.
        if let Some(target) = bad.pointer_mut(pointer) {
            *target = value;
        } else if let Some(field) = pointer.strip_prefix("/files/") {
            bad["files"][field] = value;
        } else {
            bad[pointer.trim_start_matches('/')] = value;
        }
        assert!(artifact(bad).validate(b"").is_err(), "accepted {pointer}");
    }
    let mut overlap = valid.clone();
    let duplicate = overlap["components"][0].clone();
    overlap["components"].as_array_mut().unwrap().push(duplicate);
    assert!(artifact(overlap).validate(b"").is_err());
    let mut redirected = valid;
    redirected["components"][1]["prefix"] = "node.exe/child".into();
    assert!(artifact(redirected).validate(b"").is_err());
}

#[test]
fn windows_acp_components_patch_requires_exact_input_output_and_patch_identity() {
    let patch = b"fixed reviewed patch";
    let name = "node_modules/@google/gemini-cli/bundle/gemini.js";
    let mut value = recipe(&image("x86_64", false), &image("x86_64", true));
    value["original"] = json!({name: value["files"][name].clone()});
    value["files"][name] = "c".repeat(64).into();
    value["patch_sha256"] = hex::encode(Sha256::digest(patch)).into();
    assert!(artifact(value.clone()).validate(patch).is_ok());
    assert!(artifact(value.clone()).validate(b"different patch").is_err());
    value["original"][name] = "d".repeat(64).into();
    assert!(artifact(value).validate(patch).is_err());
}

#[test]
fn windows_gemini_managed_suffix_never_changes_interpreter_or_base_arguments() {
    let base = vec![r"C:\reviewed\bundle\gemini.js".into(), "--experimental-acp".into()];
    let mut managed = base.clone();
    managed.push("--shiju-model-source".into());
    assert_eq!(identity_arguments("gemini", Some(&managed), Some(true)), Some(base.as_slice()));
    assert_eq!(identity_arguments("gemini", Some(&managed), Some(false)), Some(managed.as_slice()));
    managed.push("--approval-mode=yolo".into());
    assert_eq!(identity_arguments("gemini", Some(&managed), Some(true)), Some(managed.as_slice()));
}

#[test]
fn windows_acp_components_verify_final_node_script_and_native_helper_on_both_targets() {
    for (arch, foreign) in [("x86_64", "aarch64"), ("aarch64", "x86_64")] {
        let node = image(arch, false);
        let addon = image(arch, true);
        let mut reviewed = artifact(recipe(&node, &addon));
        let root = tempfile::tempdir().unwrap();
        let script = root.path().join(reviewed.script.as_ref().unwrap());
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, b"// fixed entry\n").unwrap();
        std::fs::write(root.path().join("node.exe"), &node).unwrap();
        let native = root.path().join("node_modules/@lydell/node-pty-win32-fixture/conpty.node");
        std::fs::create_dir_all(native.parent().unwrap()).unwrap();
        std::fs::write(&native, &addon).unwrap();
        let identity = verify_native(root.path(), &reviewed, arch).unwrap();
        assert_eq!(
            identity.1,
            vec![script.to_str().unwrap().to_owned(), "--experimental-acp".into()]
        );
        assert!(verify_script_identity(identity.clone(), &identity.0, Some(&identity.1)).is_ok());
        assert!(verify_script_identity(identity.clone(), &identity.0, Some(&[])).is_err());
        assert!(verify_native(root.path(), &reviewed, foreign).is_err());
        std::fs::write(root.path().join("extra.js"), b"unreviewed").unwrap();
        assert!(verify_native(root.path(), &reviewed, arch).is_err());
        std::fs::remove_file(root.path().join("extra.js")).unwrap();
        std::fs::write(&native, image(foreign, true)).unwrap();
        // Pin the altered helper to prove architecture is checked beyond hashes.
        reviewed = artifact(recipe(&node, &image(foreign, true)));
        assert!(verify_native(root.path(), &reviewed, arch).is_err());
    }
}
