use super::*;

#[test]
fn acp_linux_restricted_stdio_rejects_jammy_stock_bwrap_version() {
    let error = verify_version("bubblewrap 0.6.1\n", false).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    assert!(error.to_string().contains("0.6.1"));
    assert!(verify_version("bubblewrap 0.13.1\n", true).is_ok());
    assert!(verify_version("bubblewrap 0.14.0\n", false).is_ok());
    assert!(verify_version("bubblewrap 0.14.0\n", true).is_err());
    assert!(verify_version("bubblewrap 0.13.1-rc1\n", false).is_err());
    assert!(verify_version("other 0.13.1\n", false).is_err());
}

#[test]
fn acp_linux_restricted_stdio_requires_real_namespace_and_fd_flags() {
    let current =
        "    --disable-userns\n    --bind-fd FD DEST\n    --ro-bind-fd FD DEST\n    --seccomp FD\n";
    assert!(has_required_options(current));
    assert!(!has_required_options(&current.replace("--disable-userns", "--enable-userns")));
    assert!(!has_required_options(&current.replace("--ro-bind-fd", "--ro-bind-data")));
    assert!(!has_required_options(&current.replace("--bind-fd", "mention --bind-fd")));
}
