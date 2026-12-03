use super::*;

fn artifact(value: serde_json::Value) -> NativeArtifact {
    serde_json::from_value(value).unwrap()
}

fn node_image(arch: &str) -> Vec<u8> {
    let mut bytes = vec![0u8; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[68..70].copy_from_slice(&machine(arch).unwrap().to_le_bytes());
    bytes[86..88].copy_from_slice(&2u16.to_le_bytes());
    bytes[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    bytes
}

fn composite(node: &[u8]) -> serde_json::Value {
    let hash = hex::encode(Sha256::digest(node));
    serde_json::json!({
        "layout": "standalone", "package": "codex-fixture", "version": "1.0.0",
        "bin": "node/node.exe", "script": "dist/index.js", "engine": "engine/bin/codex.exe",
        "args": [], "cli_local": false, "session_model": false,
        "archive_url": "https://example.invalid/node.zip", "archive_size": 128,
        "archive_sha256": "a".repeat(64),
        "archive_components": [{
            "archive_url": "https://example.invalid/codex.tgz", "archive_size": 128,
            "archive_sha256": "b".repeat(64), "archive_format": "tar_gz",
            "members": {"package/dist/index.js": "dist/index.js",
                        "package/bin/codex.exe": "engine/bin/codex.exe"}
        }],
        "files": {"node/node.exe": hash, "engine/bin/codex.exe": hash,
                  "dist/index.js": hex::encode(Sha256::digest(b"// adapter"))}
    })
}

#[test]
fn windows_codex_composite_discovers_exact_node_script_and_engine_identity() {
    for arch in ["x86_64", "aarch64"] {
        let node = node_image(arch);
        let target = artifact(composite(&node));
        target.validate(b"").unwrap();
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("Codex 中文 & space");
        for (path, bytes) in [
            ("node/node.exe", node.as_slice()),
            ("engine/bin/codex.exe", node.as_slice()),
            ("dist/index.js", b"// adapter".as_slice()),
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }
        let installed = verify_native(&root, &target, arch).unwrap();
        assert_eq!(Path::new(&installed.0), root.join("node/node.exe"));
        assert_eq!(installed.1, [root.join("dist/index.js").to_str().unwrap().to_owned()]);
        assert!(
            verify_script_identity(installed.clone(), &installed.0, Some(&installed.1)).is_ok()
        );
        assert!(verify_script_identity(installed.clone(), "node.exe", Some(&installed.1)).is_err());
        let other = if arch == "x86_64" { "aarch64" } else { "x86_64" };
        assert!(verify_native(&root, &target, other).is_err());
        std::fs::write(root.join("engine/bin/codex.exe"), b"replacement").unwrap();
        assert!(verify_native(&root, &target, arch).is_err());
    }
}

#[test]
fn windows_codex_composite_rejects_ambiguous_or_unpinned_component_outputs() {
    let valid = composite(&node_image("x86_64"));
    for (path, value) in [
        ("/archive_components/0/archive_size", serde_json::json!(0)),
        ("/archive_components/0/archive_url", serde_json::json!("http://example.invalid/a")),
        ("/archive_components/0/archive_format", serde_json::json!("pe")),
        ("/archive_components/0/archive_sha256", serde_json::json!("bad")),
        ("/script", serde_json::Value::Null),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(artifact(invalid).validate(b"").is_err(), "{path}");
    }
    for (source, destination) in [
        ("package/../escape", "dist/index.js"),
        ("package/other.js", "dist/index.js"),
        ("package/node.exe", "node/node.exe"),
        ("package/unpinned", "not-reviewed.js"),
    ] {
        let mut invalid = valid.clone();
        invalid["archive_components"][0]["members"][source] = destination.into();
        assert!(artifact(invalid).validate(b"").is_err());
    }
}

#[test]
fn windows_codex_both_contracts_install_the_pinned_closure_without_advertising_models() {
    for arch in ["x86_64", "aarch64"] {
        let (target, (_, patch)) = select("codex", arch).unwrap();
        let Target::Reviewed { artifact } = target else { panic!("Codex installer missing") };
        artifact.validate(patch).unwrap();
        assert!(!artifact.cli_local && !artifact.session_model);
        assert_eq!(artifact.script.as_deref(), Some("dist/index.js"));
        assert_eq!(artifact.contract.engine.as_deref(), Some("engine/bin/codex.exe"));
        assert_eq!(artifact.archive_components.len(), 2);
        assert_eq!(artifact.contract.files.len(), 53);
        assert!(artifact.contract.files.contains_key("LICENSE"));
        assert!(artifact.contract.files.contains_key("engine/codex-resources/voice/NOTICE.md"));
        assert!(artifact.contract.files.keys().any(|path| path.ends_with("/LICENSE")));
    }
}

#[test]
fn windows_codex_managed_suffix_preserves_exact_script_identity() {
    let bare = vec!["C:/私有 runtime/dist/index.js".into()];
    let mut managed = bare.clone();
    managed.extend(["cli".into(), "--shiju-model-source".into()]);
    assert_eq!(identity_arguments("codex", Some(&managed), Some(true)), Some(bare.as_slice()));
    assert_eq!(identity_arguments("codex", Some(&managed), Some(false)), Some(managed.as_slice()));
    assert_eq!(identity_arguments("codex", Some(&managed), None), Some(managed.as_slice()));
    assert_eq!(identity_arguments("qwen", Some(&managed), Some(true)), Some(managed.as_slice()));
    let mut injected = vec!["--require=unreviewed.cjs".into()];
    injected.extend(managed.clone());
    assert_ne!(identity_arguments("codex", Some(&injected), Some(true)), Some(bare.as_slice()));
    managed.push("--other-model".into());
    assert_ne!(identity_arguments("codex", Some(&managed), Some(true)), Some(bare.as_slice()));
}
