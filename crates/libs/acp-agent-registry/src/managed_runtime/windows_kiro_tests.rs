use super::*;
use serde_json::json;

fn value() -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(include_bytes!("windows/kiro.json")).unwrap()["x86_64"].clone()
}

fn artifact(value: serde_json::Value) -> Box<NativeArtifact> {
    let Target::Reviewed { artifact } = serde_json::from_value(value).unwrap() else {
        panic!("MSI install contract expected");
    };
    artifact
}

#[test]
fn windows_kiro_installs_only_fixed_x64_msi_without_enabling_model_sources() {
    let (Target::Reviewed { artifact }, _) = select("kiro", "x86_64").unwrap() else {
        panic!("Kiro x64 MSI installer missing");
    };
    assert!(matches!(artifact.archive_format, ArchiveFormat::Msi));
    assert_eq!(artifact.contract.version, "3.0.0");
    assert_eq!(artifact.contract.bin, "kiro-cli.exe");
    assert_eq!(artifact.args, ["acp", "--agent-engine", "v3", "--auth-method", "cli"]);
    assert_eq!(artifact.archive_size, Some(385_466_368));
    assert_eq!(
        artifact.archive_sha256,
        "c2196d9c1337123be12b7fb74aa404b4207f337881a0f1e9dc1ad6e4db5c498d"
    );
    let msi = artifact.msi.as_ref().unwrap();
    assert_eq!(msi.cabinet, "cab1.cab");
    assert_eq!(msi.cabinet_size, 384_918_389);
    assert_eq!(
        msi.cabinet_sha256,
        "321bdcdffe10120ab859494b81eaaa48393a7997de47d6a028b8e36dc94b6a25"
    );
    assert_eq!(msi.member, "KiroCliExe");
    assert_eq!(msi.file_size, 520_421_560);
    assert!(!artifact.cli_local && !artifact.session_model);
    assert!(matches!(select("kiro", "aarch64").unwrap().0, Target::Pending));
}

#[test]
fn windows_kiro_msi_rejects_mixed_recipes_paths_and_model_advertising() {
    assert!(artifact(value()).validate(b"").is_ok());
    for (field, invalid) in [
        ("cli_local", json!(true)),
        ("session_model", json!(true)),
        ("archive_format", json!("zip")),
        ("archive_size", json!(0)),
        ("msi", json!(null)),
        ("engine", json!("kiro-cli.exe")),
        ("bin", json!("sub/kiro-cli.exe")),
    ] {
        let mut test = value();
        test[field] = invalid;
        assert!(artifact(test).validate(b"").is_err(), "{field}");
    }
    for (field, invalid) in [
        ("cabinet", json!("../outside.cab")),
        ("cabinet", json!("C:/outside.cab")),
        ("member", json!("../kiro-cli.exe")),
        ("cabinet_size", json!(0)),
        ("file_size", json!(0)),
        ("cabinet_sha256", json!("bad")),
        ("template", json!("Intel;1033")),
    ] {
        let mut test = value();
        test["msi"][field] = invalid;
        assert!(artifact(test).validate(b"").is_err(), "{field}");
    }
    let mut test = value();
    test["files"]["unreviewed.exe"] = json!("a".repeat(64));
    assert!(artifact(test).validate(b"").is_err());
}

#[test]
fn windows_kiro_msi_discovery_checks_exact_payload_size_hash_and_architecture() {
    let mut pe = vec![0u8; 128];
    pe[..2].copy_from_slice(b"MZ");
    pe[60..64].copy_from_slice(&64u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    pe[68..70].copy_from_slice(&0x8664u16.to_le_bytes());
    pe[86..88].copy_from_slice(&2u16.to_le_bytes());
    pe[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    let mut test = value();
    test["files"]["kiro-cli.exe"] = json!(hex::encode(Sha256::digest(&pe)));
    test["msi"]["file_size"] = json!(pe.len());
    let artifact = artifact(test.clone());
    let directory = tempfile::tempdir().unwrap();
    let entry = directory.path().join("kiro-cli.exe");
    assert!(verify_native(directory.path(), &artifact, "x86_64").is_err());
    std::fs::write(&entry, &pe).unwrap();
    let (command, args) = verify_native(directory.path(), &artifact, "x86_64").unwrap();
    assert_eq!(Path::new(&command), entry);
    assert_eq!(args, artifact.args);
    assert!(verify_native(directory.path(), &artifact, "aarch64").is_err());
    test["msi"]["file_size"] = json!(pe.len() + 1);
    assert!(verify_native(directory.path(), &self::artifact(test), "x86_64").is_err());
    pe[127] ^= 1;
    std::fs::write(&entry, &pe).unwrap();
    assert!(verify_native(directory.path(), &artifact, "x86_64").is_err());
    std::fs::write(&entry, &pe[..127]).unwrap();
    assert!(verify_native(directory.path(), &artifact, "x86_64").is_err());
}
