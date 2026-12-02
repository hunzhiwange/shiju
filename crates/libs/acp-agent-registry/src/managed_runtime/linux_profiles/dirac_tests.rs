use super::*;
use sha2::{Digest, Sha256};
use std::os::unix::fs::symlink;

fn stage(directory: &Path, manifest: &mut Manifest) {
    let modules = directory.join("node_modules");
    let package = modules.join(&manifest.package);
    let engine = modules.join("@modelcontextprotocol/sdk");
    fs::create_dir_all(package.join("dist")).unwrap();
    fs::create_dir_all(&engine).unwrap();
    fs::create_dir(modules.join(".bin")).unwrap();
    fs::write(package.join("package.json"), r#"{"name":"dirac-cli","version":"0.5.24"}"#).unwrap();
    fs::write(
        engine.join("package.json"),
        r#"{"name":"@modelcontextprotocol/sdk","version":"1.32.2"}"#,
    )
    .unwrap();
    for (name, digest) in &mut manifest.files {
        fs::write(package.join(name), name).unwrap();
        *digest = hex::encode(Sha256::digest(name.as_bytes()));
    }
    for (arch, target) in &mut manifest.targets {
        target.sha256 = hex::encode(Sha256::digest(arch.as_bytes()));
    }
    fs::write(package.join(&manifest.rg), "x86_64").unwrap();
    for name in [&manifest.bin, &manifest.rg] {
        fs::set_permissions(package.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }
    symlink(Path::new("../dirac-cli").join(&manifest.bin), directory.join(LINK)).unwrap();
}

#[test]
fn acp_linux_dirac_rejects_the_wrong_helper_architecture_and_tampering() {
    let temp = tempfile::tempdir().unwrap();
    let mut manifest = manifest().unwrap();
    let directory = temp.path().join(&manifest.revision);
    stage(&directory, &mut manifest);
    let package = directory.join("node_modules").join(&manifest.package);
    assert_eq!(
        verified_entry(&directory, &manifest, "x86_64").unwrap(),
        package.join(&manifest.bin)
    );
    assert!(verified_entry(&directory, &manifest, "aarch64").is_err());
    assert!(verified_entry(&directory, &manifest, "riscv64").is_err());

    fs::write(package.join(&manifest.rg), "aarch64").unwrap();
    assert!(verified_entry(&directory, &manifest, "aarch64").is_ok());
    fs::write(package.join("dist/linux-session.mjs"), "tampered").unwrap();
    assert!(verified_entry(&directory, &manifest, "aarch64").is_err());
}

#[test]
fn acp_linux_dirac_rejects_redirected_files_even_when_the_digest_matches() {
    let temp = tempfile::tempdir().unwrap();
    let mut manifest = manifest().unwrap();
    let directory = temp.path().join(&manifest.revision);
    stage(&directory, &mut manifest);
    let helper = directory.join("node_modules").join(&manifest.package).join(&manifest.rg);
    let relocated = temp.path().join("helper");
    fs::rename(&helper, &relocated).unwrap();
    symlink(&relocated, &helper).unwrap();
    let error = verified_entry(&directory, &manifest, "x86_64").unwrap_err();
    assert!(error.contains("redirected"));
}

#[test]
fn acp_linux_dirac_preserves_custom_launches_and_refuses_missing_managed_launches() {
    let temp = tempfile::tempdir().unwrap();
    let manifest = manifest().unwrap();
    let command = temp.path().join(&manifest.revision).join(LINK);
    assert!(discover(temp.path()).unwrap().is_none());
    assert!(verify_launch(temp.path(), &command, &["--acp".into()]).is_err());
    assert!(verify_launch(temp.path(), &command, &["--other".into()]).is_err());
    assert!(verify_launch(temp.path(), &temp.path().join("custom-dirac"), &[]).is_ok());
}

#[test]
fn acp_linux_dirac_installation_does_not_publish_a_reviewed_host_entry() {
    let Profile::Reviewed(profile) = PROFILE else {
        panic!("Dirac must use the fixed Linux install route");
    };
    assert_eq!(
        profile.supports_current_target(),
        cfg!(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))
    );
    assert!(profile.discover_host.is_none());
    assert!(managed_runtime::linux_native_only("dirac"));
}
