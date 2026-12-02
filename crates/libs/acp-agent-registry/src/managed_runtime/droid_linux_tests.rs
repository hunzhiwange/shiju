use super::*;
use std::os::unix::fs::symlink;

const NATIVE: &[u8] = b"Factory original";
const PATCHED: &[u8] = b"Factory candidate";

fn fixture() -> (tempfile::TempDir, Manifest) {
    let root = tempfile::tempdir().unwrap();
    let mut manifest = Manifest::load().unwrap();
    let target = manifest.targets.get_mut(std::env::consts::ARCH).unwrap();
    target.source_sha256 = hex::encode(Sha256::digest(NATIVE));
    (root, manifest)
}

fn entry(root: &Path, revision: &str, bin: &str, bytes: &[u8]) -> PathBuf {
    let directory = root.join(revision);
    fs::create_dir(&directory).unwrap();
    let entry = directory.join(bin);
    fs::write(&entry, bytes).unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    entry
}

#[test]
fn acp_linux_droid_discovers_stock_and_preserves_the_candidate_boundary() {
    let (root, manifest) = fixture();
    let root = root.path();
    let candidate = entry(root, &manifest.revision, &manifest.bin, PATCHED);
    let args = ARGS.map(String::from);
    assert!(discover_native(root, &manifest).unwrap().is_none());
    assert!(verify_native_launch(root, &manifest, &candidate, &args).is_err());

    let original = entry(root, &manifest.native_revision, &manifest.bin, NATIVE);
    let (command, discovered_args) = discover_native(root, &manifest).unwrap().unwrap();
    assert_eq!(PathBuf::from(command), original.canonicalize().unwrap());
    assert_eq!(discovered_args.as_slice(), args.as_slice());
    assert!(verify_native_launch(root, &manifest, &original, &args).is_ok());
    assert!(verify_native_launch(root, &manifest, &original, &[]).is_err());
    assert!(verify_native_launch(root, &manifest, Path::new("/usr/local/bin/droid"), &[]).is_ok());
}

#[test]
fn acp_linux_droid_rejects_candidate_bytes_tampering_and_redirects() {
    let (root, manifest) = fixture();
    let root = root.path();
    let args = ARGS.map(String::from);
    let original = entry(root, &manifest.native_revision, &manifest.bin, PATCHED);
    assert!(discover_native(root, &manifest).is_err());
    assert!(verify_native_launch(root, &manifest, &original, &args).is_err());

    let foreign = entry(root, "foreign", &manifest.bin, NATIVE);
    fs::remove_file(&original).unwrap();
    symlink(&foreign, &original).unwrap();
    assert!(discover_native(root, &manifest).is_err());
    assert!(verify_native_launch(root, &manifest, &original, &args).is_err());

    fs::remove_file(&original).unwrap();
    fs::remove_dir(original.parent().unwrap()).unwrap();
    symlink(foreign.parent().unwrap(), original.parent().unwrap()).unwrap();
    assert!(discover_native(root, &manifest).is_err());
}
