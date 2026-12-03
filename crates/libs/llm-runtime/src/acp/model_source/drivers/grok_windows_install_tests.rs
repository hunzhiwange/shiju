use super::{PythonArtifact, install_python, install_python_with_publish, private_directory};
use config_runtime_paths::windows_private_dir::PrivateTempDir;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Barrier, mpsc},
    thread,
    time::Duration,
};

const FILES: [(&str, &[u8]); 2] = [
    ("python.exe", b"fixed interpreter fixture"),
    ("python312.dll", b"fixed loader fixture"),
];

fn fixture() -> (PrivateTempDir, PythonArtifact, PathBuf) {
    let parent = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let root = PrivateTempDir::new_in(&parent, "shiju-grok-install-test-").unwrap();
    let destination = root.path().join("3.12.10-fixture");
    let artifact = PythonArtifact {
        version: "3.12.10".into(),
        url: "https://example.invalid/not-used.zip".into(),
        size: 0,
        sha256: String::new(),
        files: FILES.iter().map(|(name, bytes)| {
            ((*name).into(), hex::encode(Sha256::digest(bytes)))
        }).collect(),
    };
    (root, artifact, destination)
}

fn populate(payload: &Path) -> anyhow::Result<()> {
    for (name, bytes) in FILES {
        fs::write(payload.join(name), bytes)?;
    }
    Ok(())
}

fn assert_complete(destination: &Path) {
    assert_eq!(fs::read_dir(destination).unwrap().count(), FILES.len());
    for (name, bytes) in FILES {
        assert_eq!(fs::read(destination.join(name)).unwrap(), bytes);
    }
}

#[test]
fn windows_grok_install_publishes_complete_tree_and_reuses_it_without_population() {
    let (root, artifact, destination) = fixture();
    let mut stage = None;
    let lease = install_python(root.path(), &destination, &artifact, |payload| {
        stage = Some(payload.parent().unwrap().to_path_buf());
        fs::write(payload.join(FILES[0].0), FILES[0].1)?;
        assert!(!destination.exists(), "partial interpreter must never be published");
        fs::write(payload.join(FILES[1].0), FILES[1].1)?;
        assert!(!destination.exists());
        Ok(())
    }).unwrap();
    assert_complete(&destination);
    assert!(!stage.unwrap().exists());
    let reused = install_python(root.path(), &destination, &artifact, |_| {
        panic!("an installed interpreter must not be repopulated")
    }).unwrap();
    drop(reused);
    drop(lease);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn windows_grok_install_preparation_failure_cleans_only_stage_and_can_retry() {
    let (root, artifact, destination) = fixture();
    let sentinel = root.path().join("unrelated");
    fs::write(&sentinel, b"preserve").unwrap();
    let mut stage = None;
    let result = install_python(root.path(), &destination, &artifact, |payload| {
        stage = Some(payload.parent().unwrap().to_path_buf());
        fs::write(payload.join(FILES[0].0), FILES[0].1)?;
        anyhow::bail!("interrupted download")
    });
    assert!(result.is_err());
    assert!(!destination.exists());
    assert!(!stage.unwrap().exists());
    assert_eq!(fs::read(sentinel).unwrap(), b"preserve");
    drop(install_python(root.path(), &destination, &artifact, populate).unwrap());
    assert_complete(&destination);
}

#[test]
fn windows_grok_install_publish_failure_leaves_no_final_directory_and_can_retry() {
    let (root, artifact, destination) = fixture();
    let mut stage = None;
    let result = install_python_with_publish(
        root.path(), &destination, &artifact, populate,
        |payload, target| {
            stage = Some(payload.parent().unwrap().to_path_buf());
            assert_complete(payload);
            assert_eq!(target, destination.as_path());
            assert!(!destination.exists());
            Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "publication denied"))
        },
    );
    assert!(result.is_err());
    assert!(!destination.exists());
    assert!(!stage.unwrap().exists());
    drop(install_python(root.path(), &destination, &artifact, populate).unwrap());
    assert_complete(&destination);
}

#[test]
fn windows_grok_install_invalid_payload_never_reaches_publication() {
    let (root, artifact, destination) = fixture();
    let mut stage = None;
    let result = install_python_with_publish(
        root.path(), &destination, &artifact,
        |payload| {
            stage = Some(payload.parent().unwrap().to_path_buf());
            populate(payload)?;
            fs::write(payload.join(FILES[1].0), b"modified")?;
            Ok(())
        },
        |_, _| panic!("invalid payload must not be published"),
    );
    assert!(result.is_err());
    assert!(!destination.exists());
    assert!(!stage.unwrap().exists());
    drop(install_python(root.path(), &destination, &artifact, populate).unwrap());
    assert_complete(&destination);
}

#[test]
fn windows_grok_install_never_overwrites_a_destination_created_before_publication() {
    for occupied in [false, true] {
        let (root, artifact, destination) = fixture();
        let mut stage = None;
        let result = install_python(root.path(), &destination, &artifact, |payload| {
            stage = Some(payload.parent().unwrap().to_path_buf());
            populate(payload)?;
            drop(private_directory(&destination)?);
            if occupied {
                fs::write(destination.join("owner"), b"concurrent owner")?;
            }
            Ok(())
        });
        assert!(result.is_err(), "even an empty existing directory must not be replaced");
        assert!(!stage.unwrap().exists());
        assert_eq!(fs::read_dir(&destination).unwrap().count(), if occupied { 1 } else { 0 });
        if occupied {
            assert_eq!(fs::read(destination.join("owner")).unwrap(), b"concurrent owner");
        }
    }
}

#[test]
fn windows_grok_install_rejects_existing_inherited_or_tampered_final_without_repair() {
    for inherited in [false, true] {
        let (root, artifact, destination) = fixture();
        if inherited {
            fs::create_dir(&destination).unwrap();
        } else {
            drop(private_directory(&destination).unwrap());
        }
        populate(&destination).unwrap();
        fs::write(destination.join(FILES[1].0), b"modified existing runtime").unwrap();
        assert!(install_python(root.path(), &destination, &artifact, |_| {
            panic!("existing invalid runtime must not be repaired")
        }).is_err());
        assert_eq!(fs::read(destination.join(FILES[1].0)).unwrap(), b"modified existing runtime");
        assert_eq!(fs::read_dir(&destination).unwrap().count(), FILES.len());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
        if inherited {
            assert!(super::DirectoryGuard::open_private(&destination, false).is_err());
        }
    }
}

#[test]
fn windows_grok_install_concurrent_contenders_cannot_publish_partial_state_and_can_retry() {
    let (root, artifact, destination) = fixture();
    let runtime = root.path();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let barrier = Barrier::new(17);
    thread::scope(|scope| {
        let artifact = &artifact;
        let destination = &destination;
        let barrier = &barrier;
        let winner = scope.spawn(move || {
            install_python(runtime, destination, artifact, |payload| {
                fs::write(payload.join(FILES[0].0), FILES[0].1)?;
                ready_tx.send(payload.parent().unwrap().to_path_buf())?;
                release_rx.recv_timeout(Duration::from_secs(20))?;
                fs::write(payload.join(FILES[1].0), FILES[1].1)?;
                Ok(())
            })
        });
        let stage = ready_rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let contenders: Vec<_> = (0..16).map(|_| scope.spawn(move || {
            barrier.wait();
            install_python(runtime, destination, artifact, |_| {
                panic!("a concurrent installer must not enter preparation")
            }).err().unwrap().to_string()
        })).collect();
        barrier.wait();
        for contender in contenders {
            assert_eq!(contender.join().unwrap(), "Grok Python installation is already in use");
        }
        assert!(!destination.exists());
        release_tx.send(()).unwrap();
        let lease = winner.join().unwrap().unwrap();
        assert_complete(destination);
        assert!(!stage.exists());
        for _ in 0..16 {
            drop(install_python(runtime, destination, artifact, |_| {
                panic!("retry must discover the completed interpreter")
            }).unwrap());
        }
        drop(lease);
    });
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}
