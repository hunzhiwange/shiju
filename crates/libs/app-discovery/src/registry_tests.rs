use crate::registry::{
    NativeCliRegistry, RegistryError, get, matches_windows_command_name, remove,
    resolve_candidate_executable, set,
};
use std::{fs, path::Path};
use vw_api_app_identity::AppId;

fn write_executable(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"#!/bin/sh\nprintf '1.0.0\\n'\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn registry_persists_valid_cli_and_rejects_mismatched_or_acp_runtime_paths() {
    let temp = tempfile::tempdir().unwrap();
    let registry_path = temp.path().join("config/native-cli-registry.json");
    let registry = NativeCliRegistry::new(&registry_path);

    assert_eq!(registry.get("local", AppId::Agy).unwrap(), None);
    assert!(!registry.remove("local", AppId::Agy).unwrap());

    let versioned_agy = temp.path().join("releases/agy-1.2.3/agy");
    write_executable(&versioned_agy);
    let local_bin_agy = temp.path().join(".local/bin/agy");
    fs::create_dir_all(local_bin_agy.parent().unwrap()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&versioned_agy, &local_bin_agy).unwrap();
    #[cfg(not(unix))]
    write_executable(&local_bin_agy);

    let resolved = resolve_candidate_executable(&local_bin_agy, "agy").unwrap();
    assert_eq!(resolved, local_bin_agy);

    registry.set("local", AppId::Agy, &local_bin_agy).unwrap();
    assert_eq!(registry.get("local", AppId::Agy).unwrap(), Some(local_bin_agy.clone()));
    assert_eq!(get(&registry_path, "local", AppId::Agy).unwrap(), Some(local_bin_agy));
    assert_eq!(registry.get("other-host", AppId::Agy).unwrap(), None);
    assert_eq!(registry.get("local", AppId::Hermes).unwrap(), None);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = fs::symlink_metadata(&registry_path).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let entries: Vec<_> =
            fs::read_dir(registry_path.parent().unwrap()).unwrap().map(|e| e.unwrap()).collect();
        assert_eq!(entries.len(), 1);
    }

    let hermes_dir = temp.path().join(".hermes/bin");
    let hermes_bin = hermes_dir.join(if cfg!(windows) { "hermes.exe" } else { "hermes" });
    write_executable(&hermes_bin);
    set(&registry_path, "local", AppId::Hermes, &hermes_dir).unwrap();
    assert_eq!(registry.get("local", AppId::Hermes).unwrap(), Some(hermes_bin));

    assert_eq!(
        resolve_candidate_executable(Path::new("relative/agy"), "agy"),
        Err(RegistryError::InvalidPath)
    );
    assert_eq!(
        resolve_candidate_executable(&temp.path().join(".local/../.local/bin/agy"), "agy"),
        Err(RegistryError::InvalidPath)
    );

    let wrong_tool = temp.path().join("other/ls");
    write_executable(&wrong_tool);
    assert_eq!(
        resolve_candidate_executable(&wrong_tool, "agy"),
        Err(RegistryError::CommandMismatch)
    );
    assert_eq!(registry.set("local", AppId::Agy, &wrong_tool), Err(RegistryError::CommandMismatch));
    #[cfg(unix)]
    if Path::new("/bin/ls").is_file() {
        assert_eq!(
            registry.set("local", AppId::Agy, Path::new("/bin/ls")),
            Err(RegistryError::CommandMismatch)
        );
    }

    assert_eq!(
        resolve_candidate_executable(&temp.path().join("missing/agy"), "agy"),
        Err(RegistryError::NotExecutable)
    );
    let empty_dir = temp.path().join("empty-dir");
    fs::create_dir_all(&empty_dir).unwrap();
    assert_eq!(resolve_candidate_executable(&empty_dir, "agy"), Err(RegistryError::NotExecutable));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let non_exec = temp.path().join("non-exec/agy");
        fs::create_dir_all(non_exec.parent().unwrap()).unwrap();
        fs::write(&non_exec, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            resolve_candidate_executable(&non_exec, "agy"),
            Err(RegistryError::NotExecutable)
        );
    }

    let managed_acp = temp.path().join("shiju/acp-runtime/agy-1.0.0/agy");
    write_executable(&managed_acp);
    assert_eq!(
        resolve_candidate_executable(&managed_acp, "agy"),
        Err(RegistryError::ManagedAcpRuntime)
    );
    let managed_upper = temp.path().join("shiju/ACP-RUNTIME/agy-1.0.0/agy");
    write_executable(&managed_upper);
    assert_eq!(
        registry.set("local", AppId::Agy, &managed_upper),
        Err(RegistryError::ManagedAcpRuntime)
    );

    #[cfg(unix)]
    {
        let sneak_link = temp.path().join("escape/agy");
        fs::create_dir_all(sneak_link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&managed_acp, &sneak_link).unwrap();
        assert_eq!(
            resolve_candidate_executable(&sneak_link, "agy"),
            Err(RegistryError::ManagedAcpRuntime)
        );
    }

    assert!(remove(&registry_path, "local", AppId::Agy).unwrap());
    assert_eq!(registry.get("local", AppId::Agy).unwrap(), None);
    assert!(!registry.remove("local", AppId::Agy).unwrap());
    assert!(registry.get("local", AppId::Hermes).unwrap().is_some());
}

#[test]
fn registry_windows_command_matching_accepts_known_extensions_only() {
    assert!(matches_windows_command_name("agy", "agy"));
    assert!(matches_windows_command_name("AGY.EXE", "agy"));
    assert!(matches_windows_command_name("agy.cmd", "agy"));
    assert!(matches_windows_command_name("Agy.Bat", "agy"));
    assert!(matches_windows_command_name("cursor-agent.cmd", "cursor-agent"));
    assert!(!matches_windows_command_name("agy.ps1", "agy"));
    assert!(!matches_windows_command_name("agy.com", "agy"));
    assert!(!matches_windows_command_name("agy-helper.exe", "agy"));
    assert!(!matches_windows_command_name("cmd.exe", "agy"));
}
