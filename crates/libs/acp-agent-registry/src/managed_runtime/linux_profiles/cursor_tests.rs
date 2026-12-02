use super::*;

#[test]
fn acp_linux_cursor_native_files_exclude_model_bridge() {
    let manifest = Manifest::load().unwrap();
    assert_eq!(manifest.targets.len(), 2);
    for arch in ["x86_64", "aarch64"] {
        let target = &manifest.targets[arch];
        assert_eq!(target.version, manifest.version);
        assert_eq!(target.bin, "dist-package/cursor-agent");
        assert!(target.files.contains_key(MODEL_BRIDGE));
        let native = native_files(target);
        assert!(!native.contains_key(MODEL_BRIDGE));
        for (name, expected) in &target.original {
            let name = format!("dist-package/{name}");
            assert_eq!(&native[&name], expected);
            assert_ne!(&target.files[&name], expected);
        }
    }
    assert_ne!(
        manifest.targets["x86_64"].files["dist-package/node"],
        manifest.targets["aarch64"].files["dist-package/node"]
    );
}

#[test]
fn acp_linux_cursor_rejects_managed_candidate_and_noncanonical_args() {
    let root = Path::new("/cursor-test/acp-runtime");
    let manifest = Manifest::load().unwrap();
    let candidate =
        root.join(format!("cursor-{}-model-source-v6/dist-package/cursor-agent", manifest.version));
    assert!(verify_launch(root, &candidate, &["acp".into()]).is_err());
    let native = root.join(manifest.directory()).join("dist-package/cursor-agent");
    assert!(verify_launch(root, &native, &["acp".into(), "--force".into()]).is_err());
    let custom = Path::new("/opt/cursor/bin/cursor-agent");
    assert!(verify_launch(root, custom, &["acp".into()]).is_ok());
}
