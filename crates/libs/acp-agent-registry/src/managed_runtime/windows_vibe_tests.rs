use super::*;

fn artifact() -> Box<NativeArtifact> {
    let (Target::Reviewed { artifact }, _) = select("vibe", "x86_64").unwrap() else {
        panic!("Vibe x64 must have a production stock installer");
    };
    artifact
}

#[test]
fn windows_vibe_stock_pins_full_python_tree_without_managed_models() {
    let artifact = artifact();
    assert!(is_stock(&artifact));
    assert_eq!(artifact.contract.files.len(), 423);
    assert_eq!(artifact.archive_size, Some(68_150_586));
    assert!(artifact.contract.files.contains_key("_internal/python312.dll"));
    assert!(artifact.contract.files.contains_key("_internal/vibe/_bin/vibe-rs.exe"));
    assert!(matches!(select("vibe", "aarch64").unwrap().0, Target::Pending));
    assert!(!artifact.cli_local && !artifact.session_model);
}

#[test]
fn windows_vibe_resource_exception_does_not_accept_other_spaces_or_aliases() {
    assert!(stock_path("_internal/setuptools/_vendor/jaraco/text/Lorem ipsum.txt"));
    for path in
        ["other space.txt", "../escape", "CON", "file:stream", "dir /file", "file.", "dir//file"]
    {
        assert!(!stock_path(path), "{path}");
    }
    let mut artifact = artifact();
    artifact.contract.files.insert("_INTERNAL/python312.dll".into(), "a".repeat(64));
    assert!(artifact.validate(b"").is_err());
}

#[test]
fn windows_vibe_pyd_exception_cannot_promote_stock_models_or_other_packages() {
    for field in ["session_model", "cli_local", "package", "archive_sha256"] {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("windows/vibe.json")).unwrap();
        value["x86_64"][field] = match field {
            "session_model" | "cli_local" => serde_json::json!(true),
            "package" => serde_json::json!("other"),
            _ => serde_json::json!("a".repeat(64)),
        };
        let contract: WindowsContract = serde_json::from_value(value).unwrap();
        let Target::Reviewed { artifact } = contract.x86_64 else { panic!() };
        assert!(artifact.validate(b"").is_err(), "{field}");
    }
}

#[test]
fn windows_vibe_checks_all_loader_images_and_dll_characteristics() {
    let temporary = tempfile::tempdir().unwrap();
    let mut artifact = artifact();
    artifact.contract.files.clear();
    artifact.contract.files.insert("python312.dll".into(), "a".repeat(64));
    let mut image = vec![0u8; 128];
    image[..2].copy_from_slice(b"MZ");
    image[60..64].copy_from_slice(&64u32.to_le_bytes());
    image[64..68].copy_from_slice(b"PE\0\0");
    image[68..70].copy_from_slice(&0x8664u16.to_le_bytes());
    image[86..88].copy_from_slice(&0x2002u16.to_le_bytes());
    image[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    let file = temporary.path().join("python312.dll");
    std::fs::write(&file, &image).unwrap();
    assert!(verify_images(temporary.path(), &artifact, "x86_64").is_ok());
    assert!(verify_images(temporary.path(), &artifact, "aarch64").is_err());
    image[86..88].copy_from_slice(&2u16.to_le_bytes());
    std::fs::write(&file, image).unwrap();
    assert!(verify_images(temporary.path(), &artifact, "x86_64").is_err());
}
