use super::{Manifest, discover, verify, verify_launch};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[test]
fn acp_linux_junie_launch_rejects_nonentry_paths_and_arguments() {
    let root = tempfile::tempdir().unwrap();
    let manifest = Manifest::load().unwrap();
    let directory = root.path().join(&manifest.native_revision);
    fs::create_dir(&directory).unwrap();
    let alternate = directory.join("alternate");
    fs::write(&alternate, "unexpected").unwrap();
    let external_alias = root.path().join("alias");
    symlink(&alternate, &external_alias).unwrap();

    assert!(discover(root.path()).is_err());
    for command in [&alternate, &external_alias] {
        assert_eq!(
            verify_launch(root.path(), command, &manifest.args).unwrap_err(),
            "Unexpected Junie Linux ACP executable"
        );
    }
    assert_eq!(
        verify_launch(root.path(), &directory.join(&manifest.entry), &[]).unwrap_err(),
        "Unexpected Junie Linux ACP arguments"
    );
    assert!(verify_launch(root.path(), Path::new("/opt/junie/junie"), &manifest.args).is_ok());
}

#[test]
fn acp_linux_junie_tree_verifies_payload_and_rejects_link_substitution() {
    let directory = tempfile::tempdir().unwrap();
    let mut manifest = Manifest::load().unwrap();
    manifest.entry = "junie".into();
    let entry = directory.path().join(&manifest.entry);
    fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(&entry, b"fixture").unwrap();
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
    let mut tree = Sha256::new();
    tree.update(b"junie\x001");
    tree.update(Sha256::digest(b"fixture"));
    manifest.targets.get_mut(std::env::consts::ARCH).unwrap().tree_sha256 =
        hex::encode(tree.finalize());

    assert!(verify(directory.path(), &manifest).is_ok());
    fs::write(&entry, b"changed").unwrap();
    assert_eq!(
        verify(directory.path(), &manifest).unwrap_err(),
        "Junie Linux runtime tree checksum mismatch"
    );
    let moved = directory.path().join("moved");
    fs::rename(&entry, &moved).unwrap();
    symlink(&moved, entry).unwrap();
    assert!(verify(directory.path(), &manifest).is_err());
}
