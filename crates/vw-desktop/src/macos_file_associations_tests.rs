use super::{installer_volume, is_installed_bundle, is_packaging_copy};
use std::path::Path;

#[test]
fn cleanup_starts_only_from_the_installed_app() {
    let home = Some(Path::new("/Users/test"));
    assert!(is_installed_bundle(Path::new("/Applications/ShiJu.app"), home));
    assert!(is_installed_bundle(Path::new("/Users/test/Applications/ShiJu.app"), home));
    assert!(!is_installed_bundle(Path::new("/Users/test/Downloads/ShiJu.app"), home));
    assert!(!is_installed_bundle(Path::new("/Volumes/ShiJu/ShiJu.app"), home));
}

#[test]
fn installer_volumes_are_limited_to_shiju_mount_names() {
    for mount in ["/Volumes/ShiJu", "/Volumes/ShiJu 4"] {
        assert_eq!(installer_volume(&Path::new(mount).join("ShiJu.app")), Some(Path::new(mount)));
    }
    for other in ["/Volumes/ShiJu Backup", "/Volumes/ShiJu 4/archive", "/Users/test/ShiJu"] {
        assert_eq!(installer_volume(&Path::new(other).join("ShiJu.app")), None);
    }
}

#[test]
fn local_build_copies_require_a_packaging_checkout() {
    let fixture = tempfile::tempdir().unwrap();
    let checkout = fixture.path().join("checkout");
    std::fs::create_dir_all(checkout.join("scripts")).unwrap();
    std::fs::write(checkout.join("scripts/bundle_macos.sh"), "").unwrap();

    for artifact in [
        "target/release/bundle/osx/ShiJu.app",
        "target/rust-slot-2/aarch64-apple-darwin/dist/bundle/osx/ShiJu.app",
        "dist/macos/dmg-stage/ShiJu.app",
        "dist/macos-dev/local/ShiJu.app",
    ] {
        assert!(is_packaging_copy(&checkout.join(artifact)));
        assert!(!is_packaging_copy(&fixture.path().join(artifact)));
    }
    assert!(!is_packaging_copy(&checkout.join("ShiJu.app")));
    assert!(!is_packaging_copy(&checkout.join("target/release/bundle/osx/Other.app")));
}
