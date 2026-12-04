use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

const REVISION: &str = "fixture-1.2.3-linux-v1";
const PAYLOAD: [(&str, &[u8], bool); 2] =
    [("node", b"reviewed launcher", true), ("package/launcher.js", b"reviewed script", false)];

fn contract() -> LinuxRuntimeContract {
    LinuxRuntimeContract {
        revision: REVISION.into(),
        version: "1.2.3".into(),
        target: format!("{}-unknown-linux-gnu", std::env::consts::ARCH),
        entry: "node".into(),
        args: vec!["--acp".into()],
        native: None,
        files: PAYLOAD
            .into_iter()
            .map(|(path, content, executable)| {
                (
                    PathBuf::from(path),
                    LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(content)), executable },
                )
            })
            .collect(),
    }
}

fn write_install(root: &Path) {
    let directory = root.join(REVISION);
    fs::create_dir_all(directory.join("package")).unwrap();
    for (path, content, executable) in PAYLOAD {
        let path = directory.join(path);
        fs::write(&path, content).unwrap();
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if executable { 0o700 } else { 0o600 }),
        )
        .unwrap();
    }
}

const REVIEWED: Reviewed = Reviewed {
    supports_target: || true,
    discover: |_| Ok(None),
    discover_host: Some(|root| {
        let command = root.join(REVISION).join("node");
        Ok(Some((command.to_str().unwrap().into(), vec!["--acp".into()])))
    }),
    install: |_| Box::pin(async { unreachable!("test uses local installed fixture") }),
    verify_launch: |_, _, _| Ok(()),
};

fn private(path: &Path) {
    fs::create_dir(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_persistent_source_entry_resolves_recipe_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static RECIPE_READS: AtomicUsize = AtomicUsize::new(0);
    fn recipe() -> Result<Option<linux_source_runtime::LinuxSourceRecipe>, String> {
        RECIPE_READS.fetch_add(1, Ordering::Relaxed);
        let contract = contract();
        Ok(Some(linux_source_runtime::LinuxSourceRecipe {
            revision: contract.revision,
            version: contract.version,
            target: contract.target,
            recipe_sha256: "a5".repeat(32),
            entry: contract.entry,
            args: contract.args,
            native: None,
            files: contract.files.iter().map(|(path, file)| (path.clone(), file.executable)).collect(),
            reviewed_files: Some(contract.files.into_iter().map(|(path, file)| (path, file.sha256)).collect()),
        }))
    }
    let profile = Profile::SourceBuiltDerived {
        reviewed: &REVIEWED,
        recipe,
        build: |_, _| Box::pin(async { unreachable!("persistent check must not build") }),
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    write_install(&root);
    let command = root.join(REVISION).join("node");
    let verify = || verify_persistent_profile(
        profile, &root, &command, &["--acp".into()], PersistentCheck::Installation,
    );
    assert!(verify().is_ok());
    assert_eq!(RECIPE_READS.load(Ordering::Relaxed), 1);
    assert!(verify_persistent_profile(
        profile, &root, &command, &["--acp".into()], PersistentCheck::DirectLaunch,
    ).is_err());
    let script = root.join(REVISION).join("package/launcher.js");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o660)).unwrap();
    assert!(verify().unwrap_err().contains("metadata"));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(script, b"").unwrap();
    assert!(verify().unwrap_err().contains("checksum mismatch"));
    assert_eq!(RECIPE_READS.load(Ordering::Relaxed), 4);
}

#[test]
fn acp_linux_install_contract_unregistered_private_path_cannot_pass_normal_review() {
    let temp = tempfile::tempdir().unwrap();
    let launch = temp.path().join("launch");
    private(&launch);
    private(&launch.join("linux"));
    let forged = launch.join("linux/node");
    fs::write(&forged, b"unregistered").unwrap();
    let forged = forged.to_str().unwrap();

    for agent in ["aionrs", "auggie"] {
        assert!(is_linux_session_runtime_entry(agent, Path::new(forged)));
        assert!(verify_active_linux_session_runtime(agent, Path::new(forged), &[]).is_err());
        assert!(crate::verify_fixed_linux_cli_launch(agent, forged, &[]).is_err());
        assert!(crate::verify_reviewed_agent_executable(agent, forged).is_err());
        assert!(crate::verify_linux_acp_installation(agent, forged, &[]).is_err());
    }
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_spawn_verifier_rechecks_both_trees_and_current_lease() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let contract = contract();
    let current = || -> Result<(LinuxRuntimeContract, Installation), String> {
        let source = installed(&root, &REVIEWED, &contract)?.ok_or("Missing fixture install")?;
        Ok((contract.clone(), source))
    };
    let (_, source) = current().unwrap();
    let lease = stage("auggie", &launch, &contract, source).unwrap();
    let command = lease.command().to_owned();
    let args = lease.args().to_vec();
    let verify = || verify_registered("auggie", &command, Some(&args), |_| current());

    assert!(verify().is_ok());
    let wrong_args = ["--other".into()];
    assert!(verify_registered("auggie", &command, Some(&wrong_args), |_| current()).is_err());
    assert!(verify_active_linux_session_runtime("auggie", &root.join(REVISION).join("node"), &args)
        .is_err());

    let persistent_script = root.join(REVISION).join("package/launcher.js");
    let staged_script = launch.join("linux/package/launcher.js");
    let reviewed_script = fs::read(&persistent_script).unwrap();
    for script in [&persistent_script, &staged_script] {
        fs::write(script, b"tampered script").unwrap();
        assert!(verify().unwrap_err().contains("checksum mismatch"));
        fs::write(script, &reviewed_script).unwrap();
    }
    fs::remove_file(&staged_script).unwrap();
    symlink(&persistent_script, &staged_script).unwrap();
    assert!(verify().unwrap_err().contains("redirected"));
    fs::remove_file(&staged_script).unwrap();
    fs::write(&staged_script, &reviewed_script).unwrap();
    fs::set_permissions(&staged_script, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(verify().is_ok());

    let revoked = verify_registered("auggie", &command, Some(&args), |_| {
        drop(lease);
        current()
    });
    assert_eq!(revoked.unwrap_err(), "Linux session runtime lease changed during verification");
    assert!(verify_active_linux_session_runtime("auggie", &command, &args).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn sigit_unix_mcp_cannot_use_a_read_only_lease_or_candidate_with_no_release_review() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let mut contract = contract();
    for (revision, error) in [
        (
            "sigit-1.7.10-linux-readonly-v7",
            "siGit Linux Unix MCP requires its independently reviewed runtime",
        ),
        (
            sigit::UNIX_MCP_REVISION,
            "No reviewed Linux session runtime for this target",
        ),
    ] {
        let directory = root.join(revision);
        fs::rename(root.join(REVISION), &directory).unwrap();
        contract.revision = revision.into();
        let source = Installation {
            directory: directory.clone(),
            identity: directory_id(&directory, false).unwrap(),
            contract_sha256: validate(&contract).unwrap(),
            recipe_identity: None,
        };
        let lease = stage("sigit", &launch, &contract, source).unwrap();
        assert!(
            crate::verify_sigit_linux_skill_snapshot_launch(lease.command(), lease.args()).is_err()
        );
        assert_eq!(
            crate::verify_sigit_linux_unix_mcp_launch(lease.command(), lease.args()).unwrap_err(),
            error,
        );
        assert!(crate::verify_sigit_linux_unix_mcp_launch(&directory.join("node"), lease.args()).is_err());
        let staged = lease.command().to_owned();
        let args = lease.args().to_vec();
        drop(lease);
        assert_eq!(
            crate::verify_sigit_linux_unix_mcp_launch(&staged, &args).unwrap_err(),
            "Linux session runtime was not derived by this request host",
        );
        fs::remove_dir_all(launch.join("linux")).unwrap();
        fs::rename(directory, root.join(REVISION)).unwrap();
    }
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn sigit_skill_snapshot_rejects_an_unreviewed_release_even_with_a_live_stage() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let directory = root.join(sigit::SKILL_SNAPSHOT_REVISION);
    fs::rename(root.join(REVISION), &directory).unwrap();
    let mut contract = contract();
    contract.revision = sigit::SKILL_SNAPSHOT_REVISION.into();
    let source = Installation {
        identity: directory_id(&directory, false).unwrap(),
        directory: directory.clone(),
        contract_sha256: validate(&contract).unwrap(),
        recipe_identity: None,
    };
    let lease = stage("sigit", &launch, &contract, source).unwrap();
    let command = lease.command().to_owned();
    let args = lease.args().to_vec();
    assert_eq!(
        crate::verify_sigit_linux_skill_snapshot_launch(&command, &args).unwrap_err(),
        "No reviewed Linux session runtime for this target",
    );
    assert!(
        crate::verify_sigit_linux_skill_snapshot_launch(&directory.join(&contract.entry), &args)
            .is_err()
    );
    assert!(crate::verify_sigit_linux_unix_mcp_launch(&command, &args).is_err());
    drop(lease);
    assert_eq!(
        crate::verify_sigit_linux_skill_snapshot_launch(&command, &args).unwrap_err(),
        "Linux session runtime was not derived by this request host",
    );
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_derives_only_the_checked_host_entry() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DISCOVERIES: AtomicUsize = AtomicUsize::new(0);
    const COUNTED_REVIEW: Reviewed = Reviewed {
        discover_host: Some(|root| {
            DISCOVERIES.fetch_add(1, Ordering::Relaxed);
            (REVIEWED.discover_host.unwrap())(root)
        }),
        ..REVIEWED
    };

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let mut contract = contract();
    contract.native = Some(LinuxRuntimeEntry { entry: "wrapper".into(), args: contract.args.clone() });
    let wrapper = root.join(REVISION).join("wrapper");
    fs::write(&wrapper, b"reviewed wrapper").unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    contract.files.insert(
        "wrapper".into(),
        LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(b"reviewed wrapper")), executable: true },
    );
    let selected = Selection { reviewed: &COUNTED_REVIEW, contract, source: None };
    let host = root.join(REVISION).join("node");
    let args = &selected.contract.args;
    let derive = |command: &Path, args: &[String]| {
        stage_selected_installation(
            "auggie", &root, &launch, &selected, Some((command.to_str().unwrap(), args)),
        )
    };

    assert!(derive(&wrapper, args).is_err());
    assert!(derive(&host, &[]).is_err());
    assert!(!launch.join("linux").exists());

    let script = root.join(REVISION).join("package/launcher.js");
    let reviewed = fs::read(&script).unwrap();
    fs::write(&script, b"truncated").unwrap();
    assert!(derive(&host, args).is_err());
    assert!(!launch.join("linux").exists());
    fs::write(script, reviewed).unwrap();

    let before = DISCOVERIES.load(Ordering::Relaxed);
    let lease = derive(&host, args).unwrap();
    assert_eq!(DISCOVERIES.load(Ordering::Relaxed), before + 1);
    assert_eq!(lease.command(), launch.join("linux/node").as_path());
    assert_eq!(lease.args(), args.as_slice());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn auggie_linux_persistent_host_entry_uses_one_complete_installation_check() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DISCOVERIES: AtomicUsize = AtomicUsize::new(0);
    const COUNTED_REVIEW: Reviewed = Reviewed {
        discover_host: Some(|root| {
            DISCOVERIES.fetch_add(1, Ordering::Relaxed);
            (REVIEWED.discover_host.unwrap())(root)
        }),
        ..REVIEWED
    };

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let directory = root.join(REVISION);
    private(&directory);
    private(&directory.join("package"));
    write_install(&root);

    let mut contract = contract();
    contract.native = Some(LinuxRuntimeEntry { entry: "wrapper".into(), args: contract.args.clone() });
    let wrapper = directory.join("wrapper");
    fs::write(&wrapper, b"reviewed wrapper").unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    contract.files.insert(
        "wrapper".into(),
        LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(b"reviewed wrapper")), executable: true },
    );
    let selected = Selection { reviewed: &COUNTED_REVIEW, contract, source: None };
    let command = directory.join("node");
    let args = &selected.contract.args;
    let verify = |command: &Path, args: &[String]| {
        verify_persistent_host_command(&root, &selected, command, args)
    };

    let alias = root.join("node-alias");
    symlink(&command, &alias).unwrap();
    assert!(verify(&alias, args).is_err());
    assert!(verify(&wrapper, args).is_err());
    assert!(verify(&command, &["--other".into()]).is_err());
    assert_eq!(DISCOVERIES.load(Ordering::Relaxed), 0);
    assert!(verify(&command, args).is_ok());
    assert_eq!(DISCOVERIES.load(Ordering::Relaxed), 1);

    let launch = root.join("launch");
    private(&launch);
    let source = selected.installed(&root).unwrap().unwrap();
    let lease = stage("auggie", &launch, &selected.contract, source).unwrap();
    assert!(verify(lease.command(), args).is_err());

    let script = directory.join("package/launcher.js");
    let content = fs::read(&script).unwrap();
    fs::write(&script, b"truncated").unwrap();
    assert!(verify(&command, args).unwrap_err().contains("checksum mismatch"));
    fs::write(&script, &content).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o660)).unwrap();
    assert!(verify(&command, args).unwrap_err().contains("metadata"));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o600)).unwrap();
    let hard_link = root.join("hard-link.js");
    fs::hard_link(&script, &hard_link).unwrap();
    assert!(verify(&command, args).unwrap_err().contains("metadata"));
    fs::remove_file(hard_link).unwrap();

    let extra = script.with_file_name("extra.js");
    fs::write(&extra, &content).unwrap();
    assert!(verify(&command, args).unwrap_err().contains("Unexpected content"));
    let redirected = root.join("extra.js");
    fs::rename(extra, &redirected).unwrap();
    fs::remove_file(&script).unwrap();
    symlink(redirected, &script).unwrap();
    assert!(verify(&command, args).unwrap_err().contains("missing or redirected"));
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_valid_stage_is_leased_and_rechecks_argv_and_content() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let contract = contract();
    let source = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    let lease = stage("auggie", &launch, &contract, source.clone()).unwrap();
    let command = lease.command().to_owned();
    let binding = ACTIVE.lock().unwrap().get(&command).unwrap().clone();

    assert!(
        verify_binding("auggie", &command, Some(lease.args()), &binding, &contract, &source)
            .is_ok()
    );
    assert!(verify_binding("aionrs", &command, None, &binding, &contract, &source).is_err());
    assert!(verify_binding("auggie", &command, Some(&[]), &binding, &contract, &source).is_err());
    assert!(stage("auggie", &launch, &contract, source.clone()).is_err());

    private(&launch.join("linux/config"));
    fs::write(launch.join("linux/config/model.json"), b"session-owned data").unwrap();
    assert!(verify_binding("auggie", &command, None, &binding, &contract, &source).is_ok());

    let extra = launch.join("linux/package/unreviewed.js");
    fs::write(&extra, b"unexpected module").unwrap();
    assert!(verify_binding("auggie", &command, None, &binding, &contract, &source).is_err());
    fs::remove_file(extra).unwrap();
    let script = launch.join("linux/package/launcher.js");
    fs::remove_file(&script).unwrap();
    symlink(root.join(REVISION).join("package/launcher.js"), script).unwrap();
    assert!(verify_binding("auggie", &command, None, &binding, &contract, &source).is_err());

    drop(lease);
    assert!(!ACTIVE.lock().unwrap().contains_key(&command));
    assert!(verify_active("auggie", &command, None).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_stage_rejects_replaced_source_and_changed_release_identity() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let mut contract = contract();
    let initial = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    let lease = stage("auggie", &launch, &contract, initial.clone()).unwrap();
    let binding = ACTIVE.lock().unwrap().get(lease.command()).unwrap().clone();

    contract.version = "1.2.4".into();
    let other_version = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    assert!(
        verify_binding("auggie", lease.command(), None, &binding, &contract, &other_version)
            .is_err()
    );
    contract.version = "1.2.3".into();
    fs::rename(root.join(REVISION), root.join("old")).unwrap();
    write_install(&root);
    let replaced = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    assert!(
        verify_binding("auggie", lease.command(), None, &binding, &contract, &replaced).is_err()
    );
    fs::write(root.join(REVISION).join("node"), b"wrong bytes").unwrap();
    assert!(installed(&root, &REVIEWED, &contract).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_rejects_wrong_target_escape_and_unsafe_launch_modes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);
    let mut contract = contract();
    let source = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    fs::set_permissions(&launch, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(stage("auggie", &launch, &contract, source).is_err());

    contract.target = "unknown-unknown-linux-gnu".into();
    assert!(validate(&contract).is_err());
    contract.target = format!("{}-unknown-linux-gnu", std::env::consts::ARCH);
    let file = contract.files.remove(Path::new("node")).unwrap();
    contract.entry = "../node".into();
    contract.files.insert(contract.entry.clone(), file);
    assert!(validate(&contract).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_native_wrapper_and_derived_node_have_distinct_routes() {
    const BOTH_ENTRIES: Reviewed = Reviewed {
        discover: |root| {
            let command = root.join(REVISION).join("auggie");
            Ok(Some((command.to_str().unwrap().into(), vec!["--acp".into(), "--native".into()])))
        },
        ..REVIEWED
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);

    let mut contract = contract();
    assert!(
        installed_native(
            &root,
            &Selection { reviewed: &BOTH_ENTRIES, contract: contract.clone(), source: None }
        )
        .unwrap()
        .is_none()
    );
    contract.native = Some(LinuxRuntimeEntry {
        entry: "auggie".into(),
        args: vec!["--acp".into(), "--native".into()],
    });
    let source = installed(&root, &BOTH_ENTRIES, &contract).unwrap().unwrap();
    let (wrapper, args) = installed_builtin_command(
        &root,
        &Selection { reviewed: &BOTH_ENTRIES, contract: contract.clone(), source: None },
    )
    .unwrap()
    .unwrap();
    assert_eq!(Path::new(&wrapper), root.join(REVISION).join("auggie"));
    let selected = Selection { reviewed: &BOTH_ENTRIES, contract: contract.clone(), source: None };
    for check in [PersistentCheck::Installation, PersistentCheck::DirectLaunch] {
        assert!(
            verify_selected_persistent(&root, &selected, Path::new(&wrapper), &args, check).is_ok()
        );
    }
    assert!(
        verify_selected_persistent(
            &root,
            &selected,
            &root.join(REVISION).join("node"),
            &contract.args,
            PersistentCheck::Installation,
        )
        .is_err()
    );
    assert!(
        verify_native_entry(&source, contract.native.as_ref(), Path::new(&wrapper), &args).is_ok()
    );
    assert!(
        verify_native_entry(&source, contract.native.as_ref(), Path::new(&wrapper), &contract.args)
            .is_err()
    );
    assert!(
        verify_native_entry(
            &source,
            contract.native.as_ref(),
            &root.join(REVISION).join("node"),
            &args
        )
        .is_err()
    );

    let lease = stage("auggie", &launch, &contract, source.clone()).unwrap();
    let binding = ACTIVE.lock().unwrap().get(lease.command()).unwrap().clone();
    assert_eq!(lease.command(), launch.join("linux/node"));
    assert_eq!(lease.args(), ["--acp"]);
    assert!(is_linux_session_runtime_entry("auggie", lease.command()));
    assert!(
        verify_binding("auggie", lease.command(), Some(&args), &binding, &contract, &source)
            .is_err()
    );

    contract.native.as_mut().unwrap().args.pop();
    assert!(
        installed_builtin_command(
            &root,
            &Selection { reviewed: &BOTH_ENTRIES, contract: contract.clone(), source: None }
        )
        .is_err()
    );
    let changed = installed(&root, &BOTH_ENTRIES, &contract).unwrap().unwrap();
    assert!(
        verify_binding("auggie", lease.command(), None, &binding, &contract, &changed).is_err()
    );

    contract.native.as_mut().unwrap().entry = contract.entry.clone();
    assert!(validate(&contract).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_derived_library_parents_are_private_at_creation_and_review() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let launch = root.join("launch");
    private(&launch);
    write_install(&root);

    let library = Path::new("libraries/nested/libfixture.so");
    let persistent = root.join(REVISION).join(library);
    let persistent_parent = persistent.parent().unwrap();
    fs::create_dir_all(persistent_parent).unwrap();
    fs::set_permissions(persistent_parent, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(&persistent, b"reviewed library").unwrap();
    let mut contract = contract();
    contract.files.insert(
        library.into(),
        LinuxRuntimeFile {
            sha256: hex::encode(Sha256::digest(b"reviewed library")),
            executable: false,
        },
    );

    // The installed tree keeps its original permissions.
    let source = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    let lease = stage("auggie", &launch, &contract, source.clone()).unwrap();
    for path in ["linux/libraries", "linux/libraries/nested", "linux/package"] {
        let permissions = launch.join(path).symlink_metadata().unwrap().permissions();
        assert_eq!(permissions.mode() & 0o7777, 0o700, "{path}");
    }
    assert_eq!(persistent_parent.metadata().unwrap().mode() & 0o7777, 0o755);

    let command = lease.command();
    let binding = ACTIVE.lock().unwrap().get(command).unwrap().clone();
    let nested = launch.join("linux/libraries/nested");
    fs::set_permissions(&nested, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        verify_binding("auggie", command, Some(lease.args()), &binding, &contract, &source)
            .is_err()
    );
    assert_eq!(nested.metadata().unwrap().mode() & 0o7777, 0o755);
}

#[test]
fn acp_linux_install_contract_stage_creation_rejects_existing_open_parents_and_links() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let stage = root.join("stage");
    private(&stage);
    let open = stage.join("open");
    fs::create_dir(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(create_stage_parents(&stage, Path::new("open/nested/file")).is_err());
    assert_eq!(open.metadata().unwrap().mode() & 0o7777, 0o755);
    assert!(!open.join("nested").exists());

    let external = root.join("external");
    private(&external);
    symlink(&external, stage.join("redirected")).unwrap();
    assert!(create_stage_parents(&stage, Path::new("redirected/nested/file")).is_err());
    assert_eq!(external.metadata().unwrap().mode() & 0o7777, 0o700);
    assert!(!external.join("nested").exists());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_default_host_identity_requires_a_complete_installed_tree() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut contract = contract();
    let receipt = b"reviewed build receipt";
    contract.files.insert(
        "build-receipt.json".into(),
        LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(receipt)), executable: false },
    );
    let source_built = Selection { reviewed: &REVIEWED, contract, source: Some([1; 32]) };
    assert!(installed_builtin_command(&root, &source_built).unwrap().is_none());
    write_install(&root);
    assert!(installed_builtin_command(&root, &source_built).is_err());

    let path = root.join(REVISION).join("build-receipt.json");
    fs::write(&path, receipt).unwrap();
    let (command, args) = installed_builtin_command(&root, &source_built).unwrap().unwrap();
    assert_eq!(Path::new(&command), root.join(REVISION).join("node"));
    assert_eq!(args, ["--acp"]);
    let source = source_built.installed(&root).unwrap().unwrap();
    assert!(
        verify_native_entry(
            &source,
            source_built.contract.native.as_ref(),
            Path::new(&command),
            &args
        )
        .is_err()
    );

    fs::write(&path, b"").unwrap();
    assert!(installed_builtin_command(&root, &source_built).is_err());
    fs::write(&path, b"altered receipt").unwrap();
    assert!(installed_builtin_command(&root, &source_built).is_err());

    const NO_HOST_ENTRY: Reviewed = Reviewed { discover_host: Some(|_| Ok(None)), ..REVIEWED };
    fs::write(path, receipt).unwrap();
    let missing = Selection { reviewed: &NO_HOST_ENTRY, ..source_built };
    let error = installed_builtin_command(&root, &missing).unwrap_err();
    assert!(error.contains("no verified host entry"));
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_host_installation_identity_does_not_allow_direct_launch() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    write_install(&root);
    let mut contract = contract();
    let receipt = b"reviewed receipt";
    contract.files.insert(
        "build-receipt.json".into(),
        LinuxRuntimeFile { sha256: hex::encode(Sha256::digest(receipt)), executable: false },
    );
    let selected = Selection { reviewed: &REVIEWED, contract, source: Some([1; 32]) };
    let installed = root.join(REVISION);
    let command = installed.join("node");
    let args = &selected.contract.args;
    let receipt_path = installed.join("build-receipt.json");
    let check = |command: &Path, args: &[String], check| {
        verify_selected_persistent(&root, &selected, command, args, check)
    };
    assert!(check(&command, args, PersistentCheck::Installation).is_err());
    fs::write(&receipt_path, receipt).unwrap();
    assert!(check(&command, args, PersistentCheck::Installation).is_ok());
    assert!(check(&command, args, PersistentCheck::DirectLaunch).is_err());
    assert!(check(&command, &[], PersistentCheck::Installation).is_err());
    let alias = root.join("alias");
    symlink(&command, &alias).unwrap();
    assert!(check(&alias, args, PersistentCheck::Installation).is_err());

    fs::write(receipt_path, b"invalid receipt").unwrap();
    assert!(check(&command, args, PersistentCheck::Installation).is_err());
}
