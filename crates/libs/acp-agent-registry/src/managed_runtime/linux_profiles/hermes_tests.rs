use super::*;

#[test]
fn acp_linux_hermes_pins_python_entry_and_overlay_for_both_targets() {
    let manifest = manifest().unwrap();
    assert_eq!(
        manifest.targets,
        BTreeMap::from([
            ("aarch64".into(), "aarch64-unknown-linux-gnu".into()),
            ("x86_64".into(), "x86_64-unknown-linux-gnu".into()),
        ])
    );
    let files = reviewed_files(&manifest).unwrap();
    let base = contract(AGENT).unwrap();
    assert_eq!(files.len(), base.files.len());
    for name in ["acp_adapter/server.py", "tools/mcp_tool.py"] {
        assert_ne!(files[name], base.files[name]);
    }
    assert_eq!(files["tools/skills_tool.py"], base.files["tools/skills_tool.py"]);
    assert!(
        matches!(PROFILE, Profile::ReviewedLocal(reviewed) if reviewed.discover_host.is_none())
    );
}

#[test]
fn acp_linux_hermes_keeps_native_commands_and_rejects_incomplete_managed_entries() {
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().canonicalize().unwrap();
    let manifest = manifest().unwrap();
    let current = runtime.join(&manifest.revision);
    let legacy = runtime.join("hermes-0.19.0-model-source-v3/bin/hermes");
    assert_eq!(discover(&runtime).unwrap(), None);
    assert!(verify_launch(&runtime, Path::new("/opt/hermes/bin/hermes"), &["acp".into()]).is_ok());
    assert!(verify_launch(&runtime, &legacy, &manifest.args).is_err());
    assert!(verify_launch(&runtime, &current.join(&manifest.entry), &["extra".into()]).is_err());

    fs::create_dir(&current).unwrap();
    assert!(discover(&runtime).is_err());
    assert!(verify_launch(&runtime, &current.join(&manifest.entry), &manifest.args).is_err());

    let redirected = runtime.join("private-copy");
    fs::rename(&current, &redirected).unwrap();
    std::os::unix::fs::symlink(&redirected, &current).unwrap();
    assert!(discover(&runtime).is_err());
}

#[test]
fn acp_linux_hermes_reads_only_native_elf_interpreter_headers() {
    let root = tempfile::tempdir().unwrap();
    let python = root.path().join("python");
    fs::write(&python, "#!/bin/sh\n").unwrap();
    assert!(python_machine(&python).is_err());

    let mut header = [0; 64];
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    header[16] = 3;
    for machine in [62_u16, 183] {
        header[18..20].copy_from_slice(&machine.to_le_bytes());
        fs::write(&python, header).unwrap();
        assert_eq!(python_machine(&python).unwrap(), machine);
    }
}
