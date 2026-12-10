use super::*;

#[test]
fn native_cli_reviewed_archive_verifies_both_digests_before_activation() {
    let root = tempfile::tempdir().unwrap();
    let script = b"#!/bin/sh\necho 1.0.0\n";
    let member = root.path().join("cli");
    fs::write(member, script).unwrap();
    let tar = root.path().join("artifact.tar.gz");
    assert!(
        std::process::Command::new("/usr/bin/tar")
            .current_dir(root.path())
            .arg("-czf")
            .arg(&tar)
            .arg("cli")
            .status()
            .unwrap()
            .success()
    );
    let mut review = Archive {
        version: "1.0.0",
        url: "https://unused.test/release.tar.gz",
        sha256: [0; 32],
        executable_sha256: Sha256::digest(script).into(),
        member: "cli",
    };
    let staged = root.path().join("next-cli");
    assert!(extract_executable(&review, &tar, &staged).is_err());
    assert!(absent(&staged));

    review.sha256 = digest(&tar).unwrap();
    extract_executable(&review, &tar, &staged).unwrap();
    assert_eq!(fs::read(&staged).unwrap(), script);
    fs::remove_file(&staged).unwrap();

    review.executable_sha256 = [0; 32];
    assert!(extract_executable(&review, &tar, &staged).is_err());
}
