use super::*;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::os::unix::net::UnixListener;

fn private_directory(path: &Path) -> PathBuf {
    fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    path.to_owned()
}

#[test]
fn acp_linux_restricted_stdio_limits_workspace_write_and_keeps_optional_roots_read_only() {
    let root = tempfile::tempdir().unwrap();
    let workspace = private_directory(&root.path().join("work"));
    let editable = private_directory(&workspace.join("可写 子目录"));
    let state = private_directory(&root.path().join("state"));
    let skills = private_directory(&root.path().join("skills"));
    let config = private_directory(&root.path().join("config"));
    let package = private_directory(&root.path().join("package"));
    let libraries = private_directory(&root.path().join("libraries"));
    fs::write(config.join("model.json"), "{}").unwrap();
    let mounts = RestrictedMounts::open(RestrictedStdioPaths {
        workspace_write: RestrictedWorkspaceWrite::Subdirectory(Path::new("可写 子目录")),
        state: Some(&state),
        skills: Some(&skills),
        config: Some(&config),
        package: Some(&package),
        libraries: Some(&libraries),
        ..RestrictedStdioPaths::new(&workspace)
    })
    .unwrap();
    assert!(!mounts.has_relay);
    let views: Vec<_> =
        mounts.mounts.iter().map(|mount| (mount.destination.as_path(), mount.writable)).collect();
    assert_eq!(
        views,
        [
            (Path::new(RESTRICTED_STDIO_WORKSPACE), false),
            (Path::new("/tmp/work/可写 子目录"), true),
            (Path::new(RESTRICTED_STDIO_HOME), true),
            (Path::new(RESTRICTED_STDIO_SKILLS), false),
            (Path::new(RESTRICTED_STDIO_CONFIG), false),
            (Path::new(RESTRICTED_STDIO_PACKAGE), false),
            (Path::new(RESTRICTED_STDIO_LIBRARIES), false),
        ]
    );

    let whole = RestrictedMounts::open(RestrictedStdioPaths {
        workspace_write: RestrictedWorkspaceWrite::Root,
        ..RestrictedStdioPaths::new(&workspace)
    })
    .unwrap();
    assert!(whole.mounts[0].writable);
    for invalid in [Path::new("../state"), editable.as_path(), Path::new("missing")] {
        assert!(
            RestrictedMounts::open(RestrictedStdioPaths {
                workspace_write: RestrictedWorkspaceWrite::Subdirectory(invalid),
                ..RestrictedStdioPaths::new(&workspace)
            })
            .is_err()
        );
    }
    assert!(
        RestrictedMounts::open(RestrictedStdioPaths {
            state: Some(&editable),
            ..RestrictedStdioPaths::new(&workspace)
        })
        .is_err()
    );
}

#[test]
fn acp_linux_restricted_stdio_rejects_socket_and_file_aliases_in_staging() {
    let root = tempfile::tempdir().unwrap();
    let workspace = private_directory(&root.path().join("work"));
    let ancestor_alias = root.path().join("alias");
    symlink(&workspace, &ancestor_alias).unwrap();
    assert!(RestrictedMounts::open(RestrictedStdioPaths::new(&ancestor_alias)).is_err());

    let source = root.path().join("outside");
    fs::write(&source, "outside").unwrap();
    let special = workspace.join("unexpected");
    let paths = RestrictedStdioPaths::new(&workspace);
    symlink(&source, &special).unwrap();
    assert!(RestrictedMounts::open(paths).is_err());
    fs::remove_file(&special).unwrap();
    fs::hard_link(&source, &special).unwrap();
    assert!(RestrictedMounts::open(paths).is_err());
    fs::remove_file(&special).unwrap();
    let _listener = UnixListener::bind(&special).unwrap();
    assert!(RestrictedMounts::open(paths).is_err());
}

#[test]
fn acp_linux_restricted_stdio_pins_only_selected_private_relays() {
    let root = tempfile::tempdir().unwrap();
    let workspace = private_directory(&root.path().join("work"));
    let socket_dir = private_directory(&root.path().join("relay"));
    let model = socket_dir.join("model.sock");
    let mcp = socket_dir.join("mcp.sock");
    let _model = UnixListener::bind(&model).unwrap();
    let _mcp = UnixListener::bind(&mcp).unwrap();
    fs::set_permissions(&model, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&mcp, fs::Permissions::from_mode(0o644)).unwrap();
    let mut paths = RestrictedStdioPaths::new(&workspace);
    paths.model_socket = Some(&model);
    paths.mcp_socket = Some(&mcp);
    assert!(RestrictedMounts::open(paths).is_err());
    fs::set_permissions(&mcp, fs::Permissions::from_mode(0o600)).unwrap();
    let mounts = RestrictedMounts::open(paths).unwrap();
    assert!(mounts.has_relay);
    assert_eq!(mounts.mounts.len(), 3);
    assert_eq!(mounts.mounts[1].destination, Path::new(RESTRICTED_STDIO_MODEL_SOCKET));
    assert_eq!(mounts.mounts[2].destination, Path::new(RESTRICTED_STDIO_MCP_SOCKET));
    assert!(mounts.mounts.iter().all(|mount| !mount.writable));
    paths.mcp_socket = Some(&model);
    assert!(RestrictedMounts::open(paths).is_err());
}
