use super::*;
use std::os::unix::fs::symlink;

#[test]
fn acp_linux_qoder_profile_uses_pinned_native_entry() {
    let review = manifest().unwrap();
    assert_eq!(review.runtime.package, "@qoder-ai/qodercli");
    assert_eq!(review.runtime.version, "1.1.88");
    assert_eq!(review.runtime.bin, "bundle/qodercli.js");
    assert_eq!(ARGS, ["--acp"]);
    for (arch, npm) in [("x86_64", "x64"), ("aarch64", "arm64")] {
        assert_eq!(npm_target(arch).unwrap().0, npm);
        let helper = &review.ripgrep[npm];
        assert_eq!(helper.package, format!("@qoder-ai/qodercli-ripgrep-linux-{npm}"));
        assert!(helper.integrity.starts_with("sha512-"));
    }
    assert!(npm_target("riscv64").is_none());
    assert!(super::super::linux_native_only("qoder"));
    assert_eq!(crate::builtin_agent_install_supported("qoder"), LINUX_GNU);
}

#[test]
fn acp_linux_qoder_rejects_stale_or_redirected_managed_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let review = manifest().unwrap();
    let directory = root.join(&review.revision);
    let entry =
        directory.join("node_modules").join(review.runtime.package).join(review.runtime.bin);
    let old = root.join("qoder-1.1.88-model-source-v2/bundle/qodercli.js");
    let args = ["--acp".into()];
    assert!(discover(root).unwrap().is_none());
    assert!(verify_launch(root, &old, &args).is_err());
    assert!(verify_launch(root, &entry, &["acp".into()]).is_err());
    assert!(verify_launch(root, &entry, &args).is_err());
    assert!(verify_launch(root, &root.join("external/qodercli"), &args).is_ok());

    symlink(root, directory).unwrap();
    assert!(verify_launch(root, &entry, &args).is_err());
    if LINUX_GNU {
        assert!(discover(root).is_err());
    }
}

#[test]
fn acp_linux_qoder_verifies_lock_and_current_helper_before_use() {
    if !LINUX_GNU {
        return;
    }
    let mut review = manifest().unwrap();
    let (arch, machine) = npm_target(std::env::consts::ARCH).unwrap();
    let helper = review.ripgrep.get_mut(arch).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().canonicalize().unwrap().join(&review.revision);
    let modules = directory.join("node_modules");
    let package = modules.join(&review.runtime.package);
    let rg = modules.join(&helper.package).join("bin/rg");
    let mut bytes = [0; 64];
    bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    bytes[18..20].copy_from_slice(&machine.to_le_bytes());
    helper.sha256 = hex::encode(Sha256::digest(bytes));
    fs::create_dir_all(rg.parent().unwrap()).unwrap();
    fs::write(&rg, bytes).unwrap();
    fs::set_permissions(&rg, fs::Permissions::from_mode(0o700)).unwrap();

    for (file, hash) in &mut review.runtime.files {
        let path = package.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, file).unwrap();
        *hash = hex::encode(Sha256::digest(file.as_bytes()));
    }
    let entry = package.join(&review.runtime.bin);
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    let mut packages = serde_json::Map::new();
    for (name, integrity) in
        [(&review.runtime.package, &review.integrity), (&helper.package, &helper.integrity)]
    {
        packages.insert(
            format!("node_modules/{name}"),
            serde_json::json!({
                "version": review.runtime.version,
                "integrity": integrity,
            }),
        );
    }
    let lock = directory.join("package-lock.json");
    fs::write(&lock, serde_json::json!({ "packages": packages }).to_string()).unwrap();
    assert_eq!(verify(&directory, &review).unwrap(), entry);

    bytes[18] ^= 1;
    fs::write(&rg, bytes).unwrap();
    assert_eq!(verify(&directory, &review).unwrap_err(), "Qoder ripgrep architecture mismatch");
    fs::write(&lock, "{}").unwrap();
    assert_eq!(verify(&directory, &review).unwrap_err(), "Qoder npm archive identity mismatch");
}
