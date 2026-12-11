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

fn bundle_fixture(
    root: &Path,
    version: &'static str,
    member: &'static str,
    app: AppId,
) -> (Archive, [u8; 32], PathBuf) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let source = root.join(version);
    let distribution = source.join("dist-package");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&distribution).unwrap();
    let launcher = source.join(member);
    fs::write(
        &launcher,
        "#!/bin/sh\n[ \"$1\" = --version ] || exit 1\nexec cat \"$(dirname \"$(realpath \"$0\")\")/version\"\n",
    )
    .unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o700)).unwrap();
    let companion = distribution.join("version");
    fs::write(&companion, format!("{version}\n")).unwrap();
    fs::set_permissions(&companion, fs::Permissions::from_mode(0o600)).unwrap();

    let path = root.join(format!("{version}.tar.gz"));
    let zipped = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::fast(),
    );
    let mut tar = tar::Builder::new(zipped);
    tar.append_dir_all("dist-package", distribution).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let archive = Archive {
        version,
        url: "https://unused.test/distribution.tar.gz",
        sha256: digest(&path).unwrap(),
        executable_sha256: digest(&launcher).unwrap(),
        member,
    };
    (archive, tar_bundle::tree_digest(app, &source).unwrap(), path)
}

#[test]
fn native_cli_copilot_cursor_bundle_remains_owned_and_activates_atomically() {
    check_bundle_activation(
        AppId::Cursor,
        "dist-package/cursor-agent",
        "2026.12.10-f012345",
        "2026.12.10-a012345",
    );
}

#[test]
fn native_cli_agents_vendor_amp_activates_reviewed_generations() {
    check_bundle_activation(
        AppId::Amp,
        "dist-package/amp",
        "0.0.1796904055-gcbf9ab",
        "0.0.1796918443-g16645f",
    );
}

#[test]
fn native_cli_agents_vendor_cortex_activates_reviewed_generations() {
    check_bundle_activation(AppId::CortexCode, "dist-package/cortex", "1.2.46", "1.2.64");
}

fn check_bundle_activation(
    app: AppId,
    member: &'static str,
    older: &'static str,
    newer: &'static str,
) {
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let prefix = root.path().join("managed");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    let write = WriteEnvironment { prefix: prefix.clone(), npm: "/usr/bin/npm".into() };
    let env = LocalReadEnvironment {
        host_id: "cursor-bundle-fixture".into(),
        home: prefix.clone(),
        search_paths: vec![prefix.join("bin")],
        applications: prefix.join("Applications"),
    };
    let (old, old_tree, old_path) = bundle_fixture(root.path(), older, member, app);
    let (new, new_tree, new_path) = bundle_fixture(root.path(), newer, member, app);
    let hashes = Box::leak(Box::new([(new.version, new_tree), (old.version, old_tree)]));
    let releases = Box::leak(Box::new([new, old]));
    let [new, old] = &*releases;
    let recipe = Recipe {
        app,
        executable: member.split_once('/').unwrap().1,
        platforms: &[],
        channel: Channel::TarBundle(TarBundle { releases, tree_sha256: hashes }),
    };
    let mut catalog_entry = entry(recipe.app).unwrap();
    catalog_entry.cli_command = Some(recipe.executable.into());
    let probe_paths = [prefix.join("bin"), "/usr/bin".into(), "/bin".into()];
    let observe =
        || read::read_native_cli(&catalog_entry, &env, &probe_paths, false).unwrap().installations;
    let request =
        |version: &str, installation_id: Option<vw_api_app_identity::AppInstallationId>| {
            AppActionPreviewRequest {
                app_id: recipe.app,
                action: if installation_id.is_some() {
                    AppLifecycleAction::Update
                } else {
                    AppLifecycleAction::Install
                },
                target: AppActionTarget::NativeCliVersion {
                    version: version.into(),
                    installation_id,
                },
            }
        };
    let entry = bin_path(&recipe, &prefix);
    let install = request(old.version, None);
    apply_archive_fixture(&recipe, old, &old_path, &install, &write, observe()).unwrap();
    let first = observe().pop().unwrap();
    assert_eq!(first.version.as_deref(), Some(old.version));
    assert!(owns_path(&recipe, &prefix));
    assert!(!archive_is_newer(&recipe.channel, old.version, new.version));

    let other_product = AppCatalogEntry { id: AppId::Droid, ..catalog_entry.clone() };
    let other = read::read_native_cli(&other_product, &env, &probe_paths, false)
        .unwrap()
        .installations
        .pop()
        .unwrap();
    assert_ne!(other.id, first.id);
    let wrong_product = request(new.version, Some(other.id));
    assert_eq!(
        preview(&recipe, &wrong_product, &prefix, observe()).unwrap_err(),
        "managed native CLI installation not found"
    );

    let upgrade = request(new.version, Some(first.id.clone()));
    let first_target = fs::read_link(&entry).unwrap();
    assert!(apply_archive_fixture(&recipe, new, &old_path, &upgrade, &write, observe()).is_err());
    assert_eq!(fs::read_link(&entry).unwrap(), first_target);
    apply_archive_fixture(&recipe, new, &new_path, &upgrade, &write, observe()).unwrap();
    let latest = observe().pop().unwrap();
    assert_eq!(latest.version.as_deref(), Some(new.version));
    assert_eq!(latest.id, first.id);
    assert_ne!(fs::read_link(&entry).unwrap(), first_target);
    assert!(first_target.is_file());
    assert!(apply_archive_fixture(&recipe, new, &new_path, &upgrade, &write, observe()).is_err());

    let payload = entry.canonicalize().unwrap();
    fs::write(payload.with_file_name("version"), "2026.12.10-tampered\n").unwrap();
    assert!(!owns_path(&recipe, &prefix));
    assert_eq!(status(&recipe, &prefix, observe()), (None, false, false));
}

#[test]
fn native_cli_copilot_cursor_bundle_rejects_unsafe_members() {
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for (index, (name, kind)) in [
        ("dist-package/../escape", tar::EntryType::Regular),
        ("/escape", tar::EntryType::Regular),
        ("dist-package/link", tar::EntryType::Symlink),
        ("dist-package/link", tar::EntryType::Link),
        ("dist-package/device", tar::EntryType::Fifo),
    ]
    .into_iter()
    .enumerate()
    {
        let path = root.path().join(format!("unsafe-{index}.tar.gz"));
        let zipped = flate2::write::GzEncoder::new(
            fs::File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(zipped);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(0o600);
        header.set_size(0);
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        if kind.is_symlink() || kind.is_hard_link() {
            header.set_link_name("outside").unwrap();
        }
        header.set_cksum();
        tar.append(&header, std::io::empty()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let archive = Archive {
            version: "2026.12.10-a012345",
            url: "https://unused.test/cursor.tar.gz",
            sha256: digest(&path).unwrap(),
            executable_sha256: [0; 32],
            member: "dist-package/cursor-agent",
        };
        let bundle = TarBundle { releases: &[], tree_sha256: &[] };
        let payload = root.path().join(format!("payload-{index}"));
        let error =
            tar_bundle::extract(AppId::Cursor, &archive, &bundle, &path, &payload).unwrap_err();
        assert!(matches!(
            error.as_str(),
            "invalid reviewed tar path" | "invalid member in reviewed tar bundle"
        ));
        assert!(!root.path().join("escape").exists());
        assert!(!payload.join("dist-package/link").exists());
    }
}

#[test]
fn native_cli_agents_vendor_tar_order_requires_the_exact_reviewed_build() {
    for app in [AppId::Amp, AppId::CortexCode] {
        for platform in [
            HostPlatform::MacosArm64,
            HostPlatform::MacosX64,
            HostPlatform::LinuxArm64,
            HostPlatform::LinuxX64,
        ] {
            let recipe = native_cli::registered(app, platform).unwrap();
            let channel = &recipe.channel;
            let [new, old] = channel.archives().unwrap() else { panic!("two reviewed releases") };
            assert!(archive_is_newer(channel, new.version, old.version));
            assert!(!archive_is_newer(channel, old.version, new.version));
            assert!(!archive_is_newer(channel, new.version, new.version));
            assert!(!archive_is_newer(channel, "0.0.1796918443-g000000", old.version));
            assert!(!archive_is_newer(channel, new.version, "0.0.1796904055"));
        }
    }
}

#[test]
fn native_cli_agents_vendor_cortex_only_accepts_reviewed_playwright_links() {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let source = root.path().join("source");
    let dist = source.join("coco");
    let modules = dist.join("node_modules/playwright/node_modules");
    let bin = modules.join(".bin");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&bin).unwrap();
    let script_dir = modules.join("playwright-core");
    fs::DirBuilder::new().mode(0o700).create(&script_dir).unwrap();
    let launcher = dist.join("cortex");
    let script = script_dir.join("cli.js");
    for path in [&launcher, &script] {
        fs::write(path, "#!/bin/sh\necho 1.2.64\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let link = bin.join("playwright-core");
    symlink("../playwright-core/cli.js", &link).unwrap();
    let hash = tar_bundle::tree_digest(AppId::CortexCode, &source).unwrap();
    assert!(tar_bundle::tree_digest(AppId::Amp, &source).is_err());

    let archive_path = root.path().join("archive.tar.gz");
    let gzip = flate2::write::GzEncoder::new(
        fs::File::create(&archive_path).unwrap(),
        flate2::Compression::fast(),
    );
    let mut tar = tar::Builder::new(gzip);
    tar.follow_symlinks(false);
    tar.append_dir_all("coco", &dist).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let release = Archive {
        version: "1.2.64",
        url: "https://unused.test/cortex.tar.gz",
        member: "coco/cortex",
        sha256: digest(&archive_path).unwrap(),
        executable_sha256: digest(&launcher).unwrap(),
    };
    let hashes = Box::leak(Box::new([(release.version, hash)]));
    let bundle = TarBundle { releases: &[], tree_sha256: hashes };
    let payload = root.path().join("payload");
    tar_bundle::extract(AppId::CortexCode, &release, &bundle, &archive_path, &payload).unwrap();
    let installed = payload.join(link.strip_prefix(&source).unwrap());
    assert_eq!(fs::read_link(&installed).unwrap(), Path::new("../playwright-core/cli.js"));
    fs::remove_file(&installed).unwrap();
    symlink(&script, &installed).unwrap();
    assert!(tar_bundle::tree_digest(AppId::CortexCode, &payload).is_err());
    fs::remove_file(&link).unwrap();
    symlink("../../../../../../outside", &link).unwrap();
    assert!(tar_bundle::tree_digest(AppId::CortexCode, &source).is_err());
}

#[test]
fn native_cli_agents_vendor_mimo_installs_and_replaces_verified_binary() {
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let prefix = root.path().join("managed");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    let write = WriteEnvironment { prefix: prefix.clone(), npm: "/usr/bin/npm".into() };
    let env = LocalReadEnvironment {
        host_id: "mimo-archive-fixture".into(),
        home: prefix.clone(),
        search_paths: vec![prefix.join("bin")],
        applications: prefix.join("Applications"),
    };
    let fixture = |version: &'static str| {
        let path = root.path().join(format!("{version}.tar.gz"));
        let output = flate2::write::GzEncoder::new(
            fs::File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(output);
        let script = format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 1\necho {version}\n");
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o700);
        header.set_size(script.len() as u64);
        tar.append_data(&mut header, "mimo", script.as_bytes()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let archive = Archive {
            version,
            url: "https://unused.test/mimo.tar.gz",
            member: "mimo",
            sha256: digest(&path).unwrap(),
            executable_sha256: Sha256::digest(script.as_bytes()).into(),
        };
        (archive, path)
    };
    let (old, old_path) = fixture("0.1.17");
    let (new, new_path) = fixture("0.1.18");
    let releases = Box::leak(Box::new([new, old]));
    let recipe = Recipe {
        app: AppId::MiMoCode,
        executable: "mimo",
        platforms: &[],
        channel: Channel::Archive(releases),
    };
    let entry = entry(recipe.app).unwrap();
    let observe =
        || read::read_native_cli(&entry, &env, &env.search_paths, false).unwrap().installations;
    let mut id = None;
    for (release, path) in [(&releases[1], old_path), (&releases[0], new_path)] {
        let request = AppActionPreviewRequest {
            app_id: recipe.app,
            action: if id.is_some() {
                AppLifecycleAction::Update
            } else {
                AppLifecycleAction::Install
            },
            target: AppActionTarget::NativeCliVersion {
                version: release.version.into(),
                installation_id: id.clone(),
            },
        };
        apply_archive_fixture(&recipe, release, &path, &request, &write, observe()).unwrap();
        let installed = observe().pop().unwrap();
        assert_eq!(installed.version.as_deref(), Some(release.version));
        assert!(owns(&recipe, &prefix, &installed));
        assert_eq!(id.get_or_insert(installed.id.clone()), &installed.id);
    }
}
