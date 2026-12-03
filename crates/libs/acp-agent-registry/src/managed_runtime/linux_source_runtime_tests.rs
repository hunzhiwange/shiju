#![cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]

use super::*;
use super::super::linux_session_runtime::installed;
use std::{fs, os::unix::fs::PermissionsExt};

const REVISION: &str = "fixture-1.0-linux-source-v1";

const REVIEWED: Reviewed = Reviewed {
    supports_target: || true,
    discover: |_| Ok(None),
    discover_host: Some(|root| {
        let command = root.join(REVISION).join("bridge");
        Ok(command.is_file().then(|| (command.to_str().unwrap().into(), vec!["--acp".into()])))
    }),
    install: |_| Box::pin(async { unreachable!("source install uses the private build hook") }),
    verify_launch: |_, _, _| Ok(()),
};

fn recipe() -> Result<Option<LinuxSourceRecipe>, String> {
    Ok(Some(LinuxSourceRecipe {
        revision: REVISION.into(),
        version: "1.0".into(),
        target: format!("{}-unknown-linux-gnu", std::env::consts::ARCH),
        recipe_sha256: "a5".repeat(32),
        entry: "bridge".into(),
        args: vec!["--acp".into()],
        native: None,
        reviewed_files: None,
        files: BTreeMap::from([
            ("bridge".into(), true),
            ("engine".into(), true),
            ("build-receipt.json".into(), false),
        ]),
    }))
}

fn write_payload(root: &Path, engine: &[u8]) {
    let runtime = root.join(REVISION);
    fs::create_dir(&runtime).unwrap();
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
    for (name, bytes) in [("bridge", b"compiled bridge".as_slice()), ("engine", engine)] {
        let path = runtime.join(name);
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::write(runtime.join("build-receipt.json"), br#"{"verified":true}"#).unwrap();
}

fn build<'a>(root: &'a Path, _: &'a mut InstallLog) -> InstallFuture<'a> {
    Box::pin(async move {
        write_payload(root, b"trusted build output");
        Ok(())
    })
}

fn approved_recipe() -> LinuxSourceRecipe {
    let mut recipe = recipe().unwrap().unwrap();
    recipe.reviewed_files = Some(BTreeMap::from([
        ("bridge".into(), hex::encode(Sha256::digest(b"compiled bridge"))),
        ("engine".into(), hex::encode(Sha256::digest(b"trusted build output"))),
        ("build-receipt.json".into(), hex::encode(Sha256::digest(br#"{"verified":true}"#))),
    ]));
    recipe
}

#[tokio::test]
async fn acp_linux_install_contract_source_recipe_allows_candidate_without_publish() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let recipe = checked_recipe(&REVIEWED, recipe).unwrap().unwrap();
    assert!(recipe.approved_contract().unwrap().is_none());

    let mut log = InstallLog::default();
    let error = install("aionrs", &root, &REVIEWED, &recipe, build, &mut log).await.unwrap_err();
    assert!(error.contains("reviewed output digests"));
    assert!(!root.join(REVISION).exists());
    let hash = hex::encode(Sha256::digest(b"trusted build output"));
    assert!(log.steps.iter().any(|line| line.contains(&hash)));
}

#[tokio::test]
async fn acp_linux_install_contract_source_install_creates_a_private_runtime_root() {
    let temp = tempfile::tempdir().unwrap();
    let parent = temp.path().canonicalize().unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o750)).unwrap();
    let root = parent.join("acp-runtime");
    let mut log = InstallLog::default();

    install("aionrs", &root, &REVIEWED, &approved_recipe(), build, &mut log).await.unwrap();
    assert!(directory_id(&root, true).is_ok());
    assert_eq!(fs::metadata(&parent).unwrap().permissions().mode() & 0o7777, 0o750);
    assert!(root.join(REVISION).join("build-receipt.json").is_file());
}

#[tokio::test]
async fn acp_linux_install_contract_source_install_rejects_shared_root_or_parent() {
    fn must_not_build<'a>(_: &'a Path, _: &'a mut InstallLog) -> InstallFuture<'a> {
        Box::pin(async { panic!("insecure installation paths must not start the build") })
    }

    let temp = tempfile::tempdir().unwrap();
    let safe_parent = temp.path().canonicalize().unwrap();
    let shared = safe_parent.join("shared");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o775)).unwrap();
    let recipe = approved_recipe();
    let mut log = InstallLog::default();
    for root in [shared.clone(), shared.join("acp-runtime")] {
        let error = install("aionrs", &root, &REVIEWED, &recipe, must_not_build, &mut log)
            .await
            .unwrap_err();
        assert_eq!(error, "Insecure Linux runtime directory ancestry");
        assert!(!root.join(REVISION).exists());
    }
    assert_eq!(fs::metadata(&shared).unwrap().permissions().mode() & 0o7777, 0o775);
}

#[tokio::test]
async fn acp_linux_install_contract_source_install_checks_the_concurrent_publish_winner() {
    fn build_with_winner<'a>(stage: &'a Path, _: &'a mut InstallLog) -> InstallFuture<'a> {
        write_payload(stage, b"trusted build output");
        write_payload(stage.parent().unwrap(), b"untrusted concurrent winner");
        Box::pin(async { Ok(()) })
    }

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut log = InstallLog::default();
    let error = install("aionrs", &root, &REVIEWED, &approved_recipe(), build_with_winner, &mut log)
        .await
        .unwrap_err();
    assert!(error.contains("checksum mismatch"));
    assert_eq!(fs::read(root.join(REVISION).join("engine")).unwrap(), b"untrusted concurrent winner");
}

#[tokio::test]
async fn acp_linux_install_contract_source_install_rediscovers_without_running_build_again() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static DISCOVERIES: AtomicUsize = AtomicUsize::new(0);
    const COUNTED_REVIEW: Reviewed = Reviewed {
        discover_host: Some(|root| {
            DISCOVERIES.fetch_add(1, Ordering::Relaxed);
            (REVIEWED.discover_host.unwrap())(root)
        }),
        ..REVIEWED
    };
    fn must_not_build<'a>(_: &'a Path, _: &'a mut InstallLog) -> InstallFuture<'a> {
        Box::pin(async { panic!("verified installation must not rebuild") })
    }

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut log = InstallLog::default();
    let published =
        install("aionrs", &root, &COUNTED_REVIEW, &approved_recipe(), build, &mut log).await.unwrap();
    assert_eq!(DISCOVERIES.load(Ordering::Relaxed), 2);

    // A fresh recipe instance needs only the compiled digests and the installed tree.
    let fresh = approved_recipe();
    let existing = install("aionrs", &root, &COUNTED_REVIEW, &fresh, must_not_build, &mut log)
        .await
        .unwrap();
    assert_eq!(published, existing);
    assert_eq!(DISCOVERIES.load(Ordering::Relaxed), 3);
    let contract = fresh.approved_contract().unwrap().unwrap();
    let runtime = installed(&root, &REVIEWED, &contract).unwrap().unwrap();
    assert_eq!(runtime.directory, root.join(REVISION));

    let extra = root.join(REVISION).join("unreviewed");
    fs::write(&extra, b"unexpected").unwrap();
    assert!(verify_layout(&runtime.directory, &contract).is_err());
    fs::remove_file(extra).unwrap();
    fs::write(root.join(REVISION).join("engine"), b"replaced engine").unwrap();
    assert!(installed(&root, &REVIEWED, &contract).is_err());
}

#[tokio::test]
async fn acp_linux_install_contract_disk_receipt_cannot_attest_a_source_build() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    write_payload(&root, b"untrusted");
    let recipe = approved_recipe();
    let contract = recipe.approved_contract().unwrap().unwrap();
    assert!(installed(&root, &REVIEWED, &contract).is_err());
    let mut log = InstallLog::default();
    assert!(install("aionrs", &root, &REVIEWED, &recipe, build, &mut log).await.is_err());
    assert_eq!(fs::read(root.join(REVISION).join("engine")).unwrap(), b"untrusted");
}

#[tokio::test]
async fn acp_linux_install_contract_source_build_failure_never_publishes() {
    fn fail<'a>(root: &'a Path, _: &'a mut InstallLog) -> InstallFuture<'a> {
        write_payload(root, b"partial build");
        Box::pin(async { Err("fixture build failed".into()) })
    }

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut log = InstallLog::default();
    let recipe = approved_recipe();
    assert!(install("aionrs", &root, &REVIEWED, &recipe, fail, &mut log).await.is_err());
    assert!(!root.join(REVISION).exists());

    let mut mismatched = recipe;
    mismatched.reviewed_files.as_mut().unwrap().insert("engine".into(), "12".repeat(32));
    assert!(install("aionrs", &root, &REVIEWED, &mismatched, build, &mut log).await.is_err());
    assert!(!root.join(REVISION).exists());
}

#[test]
fn acp_linux_install_contract_source_recipe_identity_covers_inputs_and_complete_outputs() {
    let mut recipe = approved_recipe();
    let original = recipe.identity().unwrap();
    recipe.recipe_sha256 = "5a".repeat(32);
    assert_ne!(recipe.identity().unwrap(), original);
    let mut wrong_target = approved_recipe();
    wrong_target.target = "different-unknown-linux-gnu".into();
    assert!(wrong_target.identity().is_err());
    recipe.reviewed_files.as_mut().unwrap().remove(Path::new("engine"));
    assert!(recipe.approved_contract().is_err());
}
