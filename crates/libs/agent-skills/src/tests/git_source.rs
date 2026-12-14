use crate::installer::is_git_source;

#[test]
fn git_source_detection_accepts_remote_protocols_and_scp_style() {
    let sources = [
        "https://github.com/some-org/some-skill.git",
        "http://github.com/some-org/some-skill.git",
        "ssh://git@github.com/some-org/some-skill.git",
        "git://github.com/some-org/some-skill.git",
        "git@github.com:some-org/some-skill.git",
        "git@localhost:skills/some-skill.git",
    ];

    for source in sources {
        assert!(is_git_source(source), "expected git source detection for '{source}'");
    }
}

#[test]
fn git_source_detection_rejects_local_paths_and_invalid_inputs() {
    let sources = [
        "./skills/local-skill",
        "/tmp/skills/local-skill",
        "C:\\skills\\local-skill",
        "git@github.com",
        "ssh://",
        "not-a-url",
        "dir/git@github.com:org/repo.git",
    ];

    for source in sources {
        assert!(!is_git_source(source), "expected local/invalid source detection for '{source}'");
    }
}
