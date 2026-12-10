use super::*;

#[test]
fn acp_platform_registry_contract_selects_fixed_target_artifacts() {
    for agent in ["omp", "stakpak", "vtcode", "mimo-code", "poolside", "trae"] {
        let x64 = contract(agent, "x86_64").unwrap().unwrap();
        let arm64 = contract(agent, "aarch64").unwrap().unwrap();
        assert_ne!(x64.url, arm64.url, "{agent}");
        assert_ne!(x64.executable_sha256, arm64.executable_sha256, "{agent}");
        if agent == "trae" {
            assert_eq!(x64.args, ["acp", "serve"]);
            assert_eq!(x64.archive_entry.as_deref(), Some("trae-cli"));
            assert_eq!(x64.directory, "trae-0.121.3-linux-native-v1");
        } else {
            assert_eq!(x64.args, ["acp"], "{agent}");
        }
        if agent == "poolside" {
            assert_eq!(x64.archive_entry.as_deref(), Some("pool-linux-amd64"));
            assert_eq!(arm64.archive_entry.as_deref(), Some("pool-linux-arm64"));
            assert_ne!(x64.directory, "poolside-1.0.16-model-source-v4");
        }
        if agent == "mimo-code" {
            assert_eq!(x64.archive_entry.as_deref(), Some("mimo"));
            assert_ne!(x64.directory, "mimo-code-0.1.17-model-source-linux-v1");
        }
        assert_eq!(arm64.args, x64.args, "{agent}");
        assert!(contract(agent, "riscv64").unwrap().is_none(), "{agent}");
        assert!(config_acp_install::acp_install_supported(agent), "{agent}");
    }
    let corust = contract("corust-agent", "x86_64").unwrap().unwrap();
    assert_eq!(corust.bin, "corust-agent-acp");
    assert!(corust.args.is_empty());
    assert!(contract("corust-agent", "aarch64").unwrap().is_none());
    assert_eq!(
        config_acp_install::acp_install_supported("corust-agent"),
        cfg!(target_arch = "x86_64"),
    );
    assert!(contract("unknown-agent", "x86_64").unwrap().is_none());
}

#[test]
fn acp_platform_registry_contract_rejects_unreviewed_installed_entries() {
    for agent in ["omp", "stakpak", "vtcode", "corust-agent", "mimo-code", "poolside", "trae"] {
        let Some(artifact) = contract(agent, std::env::consts::ARCH).unwrap() else {
            continue;
        };
        let root = tempfile::tempdir().unwrap();
        assert!(discover(agent, root.path()).unwrap().is_none());
        let directory = root.path().join(artifact.directory);
        fs::create_dir(&directory).unwrap();
        let entry = directory.join(artifact.bin);
        fs::write(&entry, b"wrong artifact").unwrap();
        fs::set_permissions(&entry, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(discover(agent, root.path()).is_err(), "{agent}");
        assert!(verify_launch(agent, root.path(), &entry, &artifact.args).is_err(), "{agent}");
        assert!(
            crate::verify_reviewed_agent_executable(agent, entry.to_str().unwrap()).is_err(),
            "{agent}",
        );
    }
}

const FIXTURE_AGENT: &str = "fixture";
const FIXTURE_ENTRY: &[u8] = b"#!/bin/sh\nexit 0\n";
// Local gzip tar archives with one executable, a symlink or a traversal member.
const FIXTURE_ARCHIVE: &str = "1f8b08000000000002ffedcd310ac2400004c0abf38a041f90331ee63d0a11afb1482e90e77ba411ec15c49966976df696b7b2ce53f8a4589d53dab37acf1887e3abeffb784a636863f882752997b95e86ff74e8fa6b7ef4cbbd99b65cdad8040000000000000000007ec113a0b9850000280000";
const SYMLINK_ARCHIVE: &str = "1f8b08000000000002ffedce410a83301404d01cc513d8a60ded79042db82a98043cbec1a5ae5d08ef31307ff7e737afa52e53b8d2b3f9a4b47773ecf31de3fb1b43f7eafb47cbbf963c8f574dacb90c4b7b1f000000000000000000e03e36be4cbd7600280000";
const TRAVERSAL_ARCHIVE: &str = "1f8b08000000000002ffedcdb10ac2300004d0ccfd8a8a7b13a5d5efb158308b8249c1cfb77411dc15c4f7963b6eb9ae8bb7b9967c9ec2c7a4c5a1efd75cbc674afbddabaffb7118526853f882b9d4d37db90cff69bb8963bec67269a647ae6d6a02000000000000000000bfe009559babe500280000";

fn fixture_artifact(archive: &[u8]) -> Artifact {
    Artifact {
        version: "1.0.0".into(),
        directory: "fixture-linux".into(),
        bin: "fixture".into(),
        args: vec!["acp".into()],
        archive_entry: Some("fixture".into()),
        url: String::new(),
        archive_sha256: Some(hex::encode(Sha256::digest(archive))),
        executable_sha256: hex::encode(Sha256::digest(FIXTURE_ENTRY)),
        installer_assets: &[],
    }
}

#[tokio::test]
async fn acp_linux_install_contract_cold_install_rediscovers_and_is_idempotent() {
    let _env_lock = crate::TEST_HOME_ENV_LOCK.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("acp-runtime");
    let archive = hex::decode(FIXTURE_ARCHIVE).unwrap();
    let artifact = fixture_artifact(&archive);
    let mut log = crate::install::InstallLog::default();
    assert!(discover_artifact(FIXTURE_AGENT, &root, &artifact).unwrap().is_none());
    install_artifact(FIXTURE_AGENT, &root, &artifact, &mut log, async |_, _, path, _| {
        assert!(discover_artifact(FIXTURE_AGENT, &root, &artifact).unwrap().is_none());
        fs::write(path, &archive).unwrap();
        Ok(())
    })
    .await
    .unwrap();

    let (entry, args) = discover_artifact(FIXTURE_AGENT, &root, &artifact).unwrap().unwrap();
    assert_eq!(Path::new(&entry), root.join(&artifact.directory).join(&artifact.bin));
    assert_eq!(args, ["acp"]);
    assert_eq!(fs::read(&entry).unwrap(), FIXTURE_ENTRY);
    assert!(
        verify_artifact_launch(FIXTURE_AGENT, &root, Path::new(&entry), &args, &artifact).is_ok()
    );
    assert!(
        verify_artifact_launch(FIXTURE_AGENT, &root, Path::new(&entry), &[], &artifact).is_err()
    );
    let alias = temp.path().join("alias");
    std::os::unix::fs::symlink(&entry, &alias).unwrap();
    assert!(verify_artifact_launch(FIXTURE_AGENT, &root, &alias, &args, &artifact).is_err());
    install_artifact(FIXTURE_AGENT, &root, &artifact, &mut log, async |_, _, _, _| {
        panic!("a verified runtime must not be reinstalled");
    })
    .await
    .unwrap();

    fs::write(&entry, b"corrupt").unwrap();
    let error = install_artifact(FIXTURE_AGENT, &root, &artifact, &mut log, async |_, _, _, _| {
        panic!("a damaged published entry must be reported before downloading");
    })
    .await
    .unwrap_err();
    assert!(error.contains("checksum mismatch"), "{error}");
}

#[tokio::test]
async fn acp_linux_install_contract_failed_download_unpack_and_cancel_allow_retry() {
    let _env_lock = crate::TEST_HOME_ENV_LOCK.lock().await;
    let root = tempfile::tempdir().unwrap();
    let archive = hex::decode(FIXTURE_ARCHIVE).unwrap();
    let artifact = fixture_artifact(&archive);
    let mut log = crate::install::InstallLog::default();
    let error =
        install_artifact(FIXTURE_AGENT, root.path(), &artifact, &mut log, async |_, _, path, _| {
            fs::write(path, b"partial").unwrap();
            Err("fixture download interrupted".into())
        })
        .await
        .unwrap_err();
    assert_eq!(error, "fixture download interrupted");
    assert!(
        install_artifact(FIXTURE_AGENT, root.path(), &artifact, &mut log, async |_, _, path, _| {
            fs::write(path, b"wrong archive digest").unwrap();
            Ok(())
        })
        .await
        .is_err()
    );
    for bytes in [
        b"malformed tar".to_vec(),
        hex::decode(SYMLINK_ARCHIVE).unwrap(),
        hex::decode(TRAVERSAL_ARCHIVE).unwrap(),
    ] {
        let bad_artifact = fixture_artifact(&bytes);
        assert!(
            install_artifact(
                FIXTURE_AGENT,
                root.path(),
                &bad_artifact,
                &mut log,
                async |_, _, path, _| {
                    fs::write(path, &bytes).unwrap();
                    Ok(())
                }
            )
            .await
            .is_err()
        );
        assert!(discover_artifact(FIXTURE_AGENT, root.path(), &artifact).unwrap().is_none());
    }
    let (started, ready) = tokio::sync::oneshot::channel();
    {
        let install = install_artifact(
            FIXTURE_AGENT,
            root.path(),
            &artifact,
            &mut log,
            async move |_, _, path, _| {
                fs::write(path, b"partial").unwrap();
                started.send(()).unwrap();
                std::future::pending().await
            },
        );
        tokio::pin!(install);
        tokio::select! {
            result = &mut install => panic!("unexpected installation result: {result:?}"),
            result = ready => result.unwrap(),
        }
    }
    assert!(discover_artifact(FIXTURE_AGENT, root.path(), &artifact).unwrap().is_none());
    assert!(!root.path().join("outside").exists());
    install_artifact(FIXTURE_AGENT, root.path(), &artifact, &mut log, async |_, _, path, _| {
        fs::write(path, &archive).unwrap();
        Ok(())
    })
    .await
    .unwrap();
    assert!(discover_artifact(FIXTURE_AGENT, root.path(), &artifact).unwrap().is_some());
}

#[tokio::test]
async fn acp_linux_install_contract_parallel_install_verifies_the_published_winner() {
    let _env_lock = crate::TEST_HOME_ENV_LOCK.lock().await;
    let root = tempfile::tempdir().unwrap();
    let archive = hex::decode(FIXTURE_ARCHIVE).unwrap();
    let artifact = fixture_artifact(&archive);
    let barrier = tokio::sync::Barrier::new(2);
    let mut first_log = crate::install::InstallLog::default();
    let mut second_log = crate::install::InstallLog::default();
    let download =
        async |_: &mut crate::install::InstallLog, _: &Artifact, path: &Path, _: &str| {
            fs::write(path, &archive).unwrap();
            barrier.wait().await;
            Ok(())
        };
    let (first, second) = tokio::join!(
        install_artifact(FIXTURE_AGENT, root.path(), &artifact, &mut first_log, &download),
        install_artifact(FIXTURE_AGENT, root.path(), &artifact, &mut second_log, &download),
    );
    first.unwrap();
    second.unwrap();
    assert!(discover_artifact(FIXTURE_AGENT, root.path(), &artifact).unwrap().is_some());
}

#[test]
fn acp_linux_install_contract_publish_does_not_replace_existing_empty_directory() {
    let root = tempfile::tempdir().unwrap();
    let artifact = fixture_artifact(&[]);
    let destination = root.path().join(&artifact.directory);
    fs::create_dir(&destination).unwrap();
    let stage = Stage::new(FIXTURE_AGENT, root.path()).unwrap();
    let staged = stage.0.join(&artifact.directory);
    fs::create_dir(&staged).unwrap();
    fs::write(staged.join(&artifact.bin), FIXTURE_ENTRY).unwrap();
    publish_linux_runtime(&staged, &destination).unwrap();
    assert!(staged.is_dir());
    assert!(discover_artifact(FIXTURE_AGENT, root.path(), &artifact).is_err());
}

#[test]
fn acp_linux_install_contract_rejects_persisted_other_architecture_path() {
    let root = tempfile::tempdir().unwrap();
    let other = if std::env::consts::ARCH == "x86_64" { "aarch64" } else { "x86_64" };
    let other = contract("omp", other).unwrap().unwrap();
    let entry = root.path().join(&other.directory).join(&other.bin);
    let error = verify_launch("omp", root.path(), &entry, &other.args).unwrap_err();
    assert!(error.contains("different architecture"), "{error}");
}
