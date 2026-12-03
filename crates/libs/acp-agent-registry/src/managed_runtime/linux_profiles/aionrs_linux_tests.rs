use super::*;

fn fixture(root: &Path, target: &str) -> (Manifest, PathBuf, String) {
    let mut m = manifest().unwrap();
    let directory = root.join(&m.revision);
    fs::create_dir(&directory).unwrap();
    let mut elf = [0; 20];
    elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    elf[16..18].copy_from_slice(&2u16.to_le_bytes());
    elf[18..20].copy_from_slice(&m.targets[target].to_le_bytes());
    for (name, executable) in &output_layout(&m, target).unwrap() {
        if name == Path::new("build-receipt.json") {
            continue;
        }
        fs::create_dir_all(directory.join(name).parent().unwrap()).unwrap();
        fs::write(
            directory.join(name),
            if *executable { elf.as_slice() } else { b"independently reviewed companion data" },
        )
        .unwrap();
        fs::set_permissions(
            directory.join(name),
            fs::Permissions::from_mode(if *executable { 0o700 } else { 0o600 }),
        )
        .unwrap();
    }
    let bridge = hash_file(&directory.join("aionrs-acp"), true).unwrap();
    let pins = output_layout(&m, target)
        .unwrap()
        .iter()
        .filter(|(name, _)| {
            *name != Path::new("aionrs-acp") && *name != Path::new("build-receipt.json")
        })
        .map(|(name, executable)| {
            (name.clone(), hash_file(&directory.join(name), *executable).unwrap())
        })
        .collect();
    m.reviewed_files.insert(target.into(), pins);
    let template = serde_json::json!({"version":m.version,"target":target,"source_sha256":m.source_sha256,
        "prepared_tree_sha256":m.prepared_tree_sha256,"patches":m.patches,"compiler":{"release":m.toolchain},
        "recipe_sha256":recipe_digest().unwrap(),"sha256":null,"files":{"aionrs-acp":{"sha256":null,"executable":true}}});
    m.reviewed_receipts.insert(target.into(), template.clone());
    let mut actual = template;
    actual["sha256"] = bridge.clone().into();
    actual["files"]["aionrs-acp"]["sha256"] = bridge.clone().into();
    fs::write(directory.join("build-receipt.json"), receipt_bytes(actual).unwrap()).unwrap();
    (m, directory, bridge)
}

#[test]
fn acp_linux_aionrs_discovery_binds_every_companion_and_fixed_source_provenance() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (m, directory, bridge) = fixture(&root, target);
        assert_eq!(
            verified_entry(&root, &m, target, &bridge).unwrap(),
            Some(directory.join("aionrs-acp"))
        );
        fs::write(directory.join("rustcodegraph"), b"substituted").unwrap();
        assert!(verified_entry(&root, &m, target, &bridge).is_err());
    }
}

#[test]
fn acp_linux_aionrs_disk_receipts_cannot_create_the_independent_review_anchor() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let (mut m, directory, bridge) = fixture(&root, "x86_64-unknown-linux-gnu");
    let original = fs::read(directory.join("aionrs")).unwrap();
    let mut changed = original.clone();
    changed.extend_from_slice(b"same ELF header, different code");
    fs::write(directory.join("aionrs"), &changed).unwrap();
    let mut receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(directory.join("build-receipt.json")).unwrap()).unwrap();
    receipt["engine_sha256"] = hex::encode(Sha256::digest(changed)).into();
    fs::write(directory.join("build-receipt.json"), receipt_bytes(receipt).unwrap()).unwrap();
    assert!(verified_entry(&root, &m, "x86_64-unknown-linux-gnu", &bridge).is_err());
    m.reviewed_files.clear();
    assert!(verified_entry(&root, &m, "x86_64-unknown-linux-gnu", &bridge).unwrap().is_none());
}

#[test]
fn acp_linux_aionrs_packaged_bridge_template_breaks_the_self_digest_cycle() {
    let root = tempfile::tempdir().unwrap();
    let (mut m, _, bridge) = fixture(root.path(), "x86_64-unknown-linux-gnu");
    let first = reviewed_outputs(&m, "x86_64-unknown-linux-gnu", &bridge).unwrap().unwrap();
    let replacement = "a".repeat(64);
    let second = reviewed_outputs(&m, "x86_64-unknown-linux-gnu", &replacement).unwrap().unwrap();
    assert_eq!(first[Path::new("aionrs")], second[Path::new("aionrs")]);
    assert_ne!(first[Path::new("aionrs-acp")], second[Path::new("aionrs-acp")]);
    assert_ne!(first[Path::new("build-receipt.json")], second[Path::new("build-receipt.json")]);
    assert!(m.reviewed_receipts["x86_64-unknown-linux-gnu"]["sha256"].is_null());
    m.reviewed_files
        .get_mut("x86_64-unknown-linux-gnu")
        .unwrap()
        .insert("aionrs-acp".into(), bridge);
    assert!(reviewed_outputs(&m, "x86_64-unknown-linux-gnu", &replacement).is_err());
}

#[test]
fn acp_linux_aionrs_discovery_rejects_foreign_targets_and_receipt_symlinks() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let (mut m, directory, bridge) = fixture(&root, "x86_64-unknown-linux-gnu");
    let review = m.reviewed_files["x86_64-unknown-linux-gnu"].clone();
    let receipt = m.reviewed_receipts["x86_64-unknown-linux-gnu"].clone();
    m.reviewed_files.insert("aarch64-unknown-linux-gnu".into(), review);
    m.reviewed_receipts.insert("aarch64-unknown-linux-gnu".into(), receipt);
    assert!(verified_entry(&root, &m, "aarch64-unknown-linux-gnu", &bridge).is_err());
    fs::rename(directory.join("build-receipt.json"), root.join("receipt")).unwrap();
    std::os::unix::fs::symlink(root.join("receipt"), directory.join("build-receipt.json")).unwrap();
    assert!(verified_entry(&root, &m, "x86_64-unknown-linux-gnu", &bridge).is_err());
}

#[test]
fn acp_linux_aionrs_recipe_authorizes_building_without_publishing_unreviewed_outputs() {
    let mut m = manifest().unwrap();
    m.reviewed_files.clear();
    m.reviewed_receipts.clear();
    assert!(matches!(PROFILE, Profile::SourceBuiltDerived { .. }));
    for target in m.targets.keys() {
        let recipe = recipe_for(&m, target).unwrap().unwrap();
        assert!(recipe.files.contains_key(Path::new("rustcodegraph")));
        assert!(recipe.files.contains_key(Path::new("build-receipt.json")));
        assert_eq!(recipe.reviewed_files.is_some(), m.reviewed_files.contains_key(target));
    }
}

#[test]
fn acp_linux_aionrs_packaged_bridge_measurement_is_current_and_rejects_links() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let executable = root.join("shiju");
    let bridge = root.join("aionrs-acp");
    fs::write(&bridge, b"first reviewed companion").unwrap();
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
    let (path, first) = packaged_bridge_for(&executable).unwrap();
    assert_eq!(path, bridge);
    assert_eq!(first, hex::encode(Sha256::digest(b"first reviewed companion")));
    fs::write(&bridge, b"replacement companion").unwrap();
    let (_, second) = packaged_bridge_for(&executable).unwrap();
    assert_eq!(second, hex::encode(Sha256::digest(b"replacement companion")));
    assert_ne!(first, second);
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o720)).unwrap();
    assert!(packaged_bridge_for(&executable).is_err());
    fs::set_permissions(&bridge, fs::Permissions::from_mode(0o700)).unwrap();
    fs::rename(&bridge, root.join("other")).unwrap();
    std::os::unix::fs::symlink(root.join("other"), &bridge).unwrap();
    assert!(packaged_bridge_for(&executable).is_err());
}
