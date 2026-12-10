#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use super::*;
use app_lifecycle::native_cli::{Archive, Channel, HostPlatform, MacosBundle, Recipe, registered};
use sha2::{Digest, Sha256};
use std::process::Command;
use vw_api_app_operations::NativeCliVersionMode;

const GOOSE: (&str, &str) = ("1.61.1", "1.62.0");
const VTCODE: (&str, &str) = ("0.188.5", "0.189.0");
const STAKPAK: (&str, &str) = ("0.3.87", "0.3.88");
const POOLSIDE: (&str, &str) = ("1.0.15", "1.0.16");
const JUNIE: (&str, &str) = ("26.11.4", "26.12.1");

fn check_discovery(app: AppId, command: &str) {
    let mut fixture = Fixture::new();
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert!(status.installations.is_empty());

    let external = fixture.root.path().join("external");
    fs::create_dir(&external).unwrap();
    let entry = external.join(command);
    let script = "#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho 'CLI 1.2.3'\n";
    executable(&entry, script);
    fixture.env.search_paths.insert(0, external);

    let status = fixture.status(app);
    let installation = &status.installations[0];
    assert_eq!(installation.app_id, app);
    assert_eq!(installation.path, entry.to_str().unwrap());
    assert_eq!(installation.version.as_deref(), Some("1.2.3"));
    assert!(installation.is_path_default);
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(status.managed_installation.is_none());
    assert!(fixture.apply(Fixture::request(app, "9.8.7", Some(installation.id.clone()))).is_err());
    assert_eq!(fs::read_to_string(entry).unwrap(), script);
}

fn check_release(app: AppId, command: &str, (old, new): (&str, &str), repo: &str) {
    check_discovery(app, command);
    let fixture = Fixture::new();
    let status = fixture.status(app);
    assert!(status.can_install);
    assert_eq!(status.version_mode, NativeCliVersionMode::FixedRelease);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);

    let recipe = registered(app, HostPlatform::current().unwrap()).unwrap();
    let archives = recipe.channel.archives().expect("reviewed official releases");
    assert_eq!(archives.iter().map(|asset| asset.version).collect::<Vec<_>>(), [new, old]);
    assert!(archives.iter().all(|asset| asset.url.starts_with(repo)));
    for candidate in [old, new] {
        assert!(
            preview(Fixture::request(app, candidate, None), &fixture.env, &fixture.write).is_ok()
        );
    }
    assert!(preview(Fixture::request(app, "0.0.0", None), &fixture.env, &fixture.write).is_err());

    let entry = fixture.write.prefix.join("bin").join(command);
    let lookalike = format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho {old}\n");
    executable(&entry, &lookalike);
    let status = fixture.status(app);
    assert_eq!(status.installations[0].version.as_deref(), Some(old));
    assert!(status.managed_installation.is_none());
    assert!(!status.can_install);
    assert!(!status.can_update);
    let id = status.installations[0].id.clone();
    assert!(fixture.apply(Fixture::request(app, new, Some(id))).is_err());
    assert_eq!(fs::read_to_string(entry).unwrap(), lookalike);

    check_archive_fixture(recipe, archives);
}

#[cfg(target_os = "linux")]
fn check_read_only(app: AppId, command: &str, release: &str) {
    check_discovery(app, command);
    let fixture = Fixture::new();
    let status = fixture.status(app);
    assert_eq!(status.version_mode, NativeCliVersionMode::Unavailable);
    assert!(!status.can_install);
    assert!(!status.can_update);
    let recipe = registered(app, HostPlatform::current().unwrap()).unwrap();
    assert!(recipe.channel.archives().unwrap().is_empty());
    assert!(fixture.apply(Fixture::request(app, release, None)).is_err());
}

const FIXTURE_REQUIREMENT: &str = r#"identifier "com.shiju.native-cli-fixture""#;
const FIXTURE_LAUNCHER: &[u8] = br#"#!/bin/sh
[ "$1" = --version ] || exit 2
entry=$(/usr/bin/readlink -f "$0")
/bin/cat "${entry%/*}/payload/release-version"
"#;

fn fixture_archive(
    release: &Archive,
    root: &Path,
    bundle: Option<&MacosBundle>,
) -> (Archive, PathBuf) {
    let source = root.join(release.version);
    let path = root.join(format!("{}.archive", release.version));
    let member = source.join(release.member);
    fs::create_dir_all(member.parent().unwrap()).unwrap();
    if let Some(bundle) = bundle {
        fs::copy("/usr/bin/true", &member).unwrap();
        fs::write(source.join("release-version"), release.version).unwrap();
        fs::write(source.join("junie"), "vendor convenience launcher").unwrap();
        let app = source.join(bundle.path);
        fs::write(
            app.join("Contents/Info.plist"),
            r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.shiju.native-cli-fixture</string><key>CFBundleExecutable</key><string>junie</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>"#,
        )
        .unwrap();
        assert!(
            Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(app)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(
            Command::new("/usr/bin/ditto")
                .args(["-c", "-k"])
                .arg(&source)
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
    } else {
        executable(
            &member,
            &format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho {}\n", release.version),
        );
        assert!(
            Command::new("/usr/bin/tar")
                .current_dir(source)
                .arg("-czf")
                .arg(&path)
                .arg(release.member)
                .status()
                .unwrap()
                .success()
        );
    }
    let archive = Archive {
        version: release.version,
        url: release.url,
        sha256: Sha256::digest(fs::read(&path).unwrap()).into(),
        executable_sha256: Sha256::digest(fs::read(member).unwrap()).into(),
        member: release.member,
    };
    (archive, path)
}

fn check_archive_fixture(official: &Recipe, archives: &[Archive]) {
    let fixture = Fixture::new();
    let status = fixture.status(official.app);
    let bundle =
        if let Channel::MacosBundle(bundle) = &official.channel { Some(bundle) } else { None };
    let (new, new_path) = fixture_archive(&archives[0], fixture.root.path(), bundle);
    let (old, old_path) = fixture_archive(&archives[1], fixture.root.path(), bundle);
    let releases = Box::leak(Box::new([new, old]));
    let channel = if let Some(bundle) = bundle {
        Channel::MacosBundle(MacosBundle {
            releases,
            path: bundle.path,
            signing_requirement: FIXTURE_REQUIREMENT,
            launcher: FIXTURE_LAUNCHER,
        })
    } else {
        Channel::Archive(releases)
    };
    let recipe = Recipe {
        app: official.app,
        executable: official.executable,
        platforms: official.platforms,
        channel,
    };
    let [new, old] = &*releases;
    let observe = || {
        read::read_native_cli(&status.entry, &fixture.env, &fixture.env.search_paths, false)
            .unwrap()
            .installations
    };
    let install = Fixture::request(recipe.app, old.version, None);
    let entry = fixture.write.prefix.join("bin").join(recipe.executable);
    assert!(
        native_cli::apply_archive_fixture(
            &recipe,
            old,
            &new_path,
            &install,
            &fixture.write,
            observe()
        )
        .is_err()
    );
    assert!(!entry.exists());
    native_cli::apply_archive_fixture(&recipe, old, &old_path, &install, &fixture.write, observe())
        .unwrap();
    let before = observe().pop().unwrap();
    assert_eq!(before.version.as_deref(), Some(old.version));
    let update = Fixture::request(recipe.app, new.version, Some(before.id.clone()));
    native_cli::apply_archive_fixture(&recipe, new, &new_path, &update, &fixture.write, observe())
        .unwrap();
    let after = observe().pop().unwrap();
    assert_eq!(after.version.as_deref(), Some(new.version));
    assert_eq!(after.id, before.id);
    assert!(
        native_cli::apply_archive_fixture(
            &recipe,
            new,
            &new_path,
            &update,
            &fixture.write,
            observe()
        )
        .is_err()
    );
}

#[test]
fn native_cli_agents_binary_goose() {
    #[cfg(target_os = "macos")]
    check_release(AppId::Goose, "goose", GOOSE, "https://github.com/aaif-goose/goose/");
    #[cfg(target_os = "linux")]
    check_read_only(AppId::Goose, "goose", GOOSE.1);
}

#[test]
fn native_cli_agents_binary_vtcode() {
    #[cfg(target_os = "macos")]
    check_release(AppId::VtCode, "vtcode", VTCODE, "https://github.com/vinhnx/VTCode/");
    #[cfg(target_os = "linux")]
    check_read_only(AppId::VtCode, "vtcode", VTCODE.1);

    let fixture = Fixture::new();
    executable(&fixture.write.prefix.join("bin/vtcode-acp"), "#!/bin/sh\necho 0.183.0\n");
    let status = fixture.status(AppId::VtCode);
    assert!(status.installations.is_empty());
    assert_eq!(status.can_install, cfg!(target_os = "macos"));
}

#[test]
fn native_cli_agents_binary_stakpak() {
    check_release(AppId::Stakpak, "stakpak", STAKPAK, "https://github.com/stakpak/agent/");
}

#[test]
fn native_cli_agents_binary_poolside() {
    check_release(AppId::Poolside, "pool", POOLSIDE, "https://github.com/poolsideai/pool/");
}

#[test]
fn native_cli_agents_binary_junie() {
    #[cfg(target_os = "macos")]
    check_release(AppId::Junie, "junie", JUNIE, "https://github.com/JetBrains/junie/");
    #[cfg(target_os = "linux")]
    check_read_only(AppId::Junie, "junie", JUNIE.1);

    let mut fixture = Fixture::new();
    let bin = fixture.env.home.join(".local/bin");
    let data = fixture.env.home.join(".local/share/junie");
    let version = data.join("versions/4231.3");
    let native = version.join(if cfg!(target_os = "macos") {
        "Applications/junie.app/Contents/MacOS/junie"
    } else {
        "junie"
    });
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(native.parent().unwrap()).unwrap();
    symlink(version, data.join("current")).unwrap();
    executable(&bin.join("junie"), "#!/bin/sh\n# JUNIE_MANAGED_SHIM\ntouch \"$HOME/updated\"\n");
    executable(
        &native,
        "#!/bin/sh\n[ \"$1\" = --version ] && [ \"$JUNIE_SKIP_UPDATE_CHECK\" = true ] && [ \"$JUNIE_HOME\" != \"$HOME/.junie\" ] || exit 2\necho 'Junie version: 26.11.4 (4231.3)'\n",
    );
    fixture.env.search_paths.insert(0, bin.clone());
    let status = fixture.status(AppId::Junie);
    assert_eq!(status.installations[0].path, bin.join("junie").to_str().unwrap());
    assert_eq!(status.installations[0].version.as_deref(), Some(JUNIE.0));
    assert!(status.managed_installation.is_none());
    assert!(!fixture.env.home.join("updated").exists());
}

fn assert_managed(fixture: &Fixture, app: AppId, expected: &str) -> AppInstallationId {
    let status = fixture.status(app);
    let id = status.managed_installation.unwrap();
    let inst = status.installations.iter().find(|inst| inst.id == id).unwrap();
    assert_eq!(inst.version.as_deref(), Some(expected));
    assert_eq!(inst.source, AppInstallationSource::Native);
    assert_eq!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable);
    let path = fixture.write.prefix.join("bin").join(status.entry.cli_command.unwrap());
    assert_eq!(Path::new(&inst.path), path);
    let real = path.canonicalize().unwrap();
    assert_eq!(inst.real_path.as_deref().map(Path::new), Some(real.as_path()));
    assert_eq!(real != path, app == AppId::Junie);
    id
}

fn official_archive(app: AppId, (old, new): (&str, &str), (old_probe, new_probe): (&str, &str)) {
    let fixture = Fixture::new();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&reqwest::Client::new(), app)).unwrap();
    assert_eq!(releases, [new, old]);
    assert!(fixture.status(app).can_install);
    fixture.apply(Fixture::request(app, old, None)).expect("install reviewed official archive");
    let id = assert_managed(&fixture, app, old_probe);
    assert!(fixture.status(app).can_update);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    assert!(
        preview(Fixture::request(app, old, Some(id.clone())), &fixture.env, &fixture.write)
            .is_err()
    );

    let different_host = LocalReadEnvironment {
        host_id: format!("{}-other", fixture.env.host_id),
        home: fixture.env.home.clone(),
        search_paths: fixture.env.search_paths.clone(),
        applications: fixture.env.applications.clone(),
    };
    assert!(
        preview(Fixture::request(app, new, Some(id.clone())), &different_host, &fixture.write)
            .is_err()
    );

    let command = fixture.status(app).entry.cli_command.unwrap();
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let external = outside.join(&command);
    let managed = fixture.write.prefix.join("bin").join(command);
    if app == AppId::Junie {
        symlink(managed.canonicalize().unwrap(), &external).unwrap();
    } else {
        fs::copy(managed, &external).unwrap();
    }
    let mut external_env =
        LocalReadEnvironment { host_id: fixture.env.host_id.clone(), ..different_host };
    external_env.search_paths.insert(0, outside);
    let external_status = native_cli_status(app, &external_env, Some(&fixture.write)).unwrap();
    let external_id = external_status.installations[0].id.clone();
    assert_ne!(external_id, id);
    assert!(external_status.installations[0].is_path_default);
    assert!(
        preview(Fixture::request(app, new, Some(external_id)), &external_env, &fixture.write)
            .is_err()
    );

    let (other_app, other_command) =
        if app == AppId::Goose { (AppId::Stakpak, "stakpak") } else { (AppId::Goose, "goose") };
    executable(&external.with_file_name(other_command), "#!/bin/sh\necho 1.0.0\n");
    let other = native_cli_status(other_app, &external_env, None).unwrap();
    let other_id = other.installations[0].id.clone();
    assert!(
        preview(Fixture::request(app, new, Some(other_id)), &external_env, &fixture.write).is_err()
    );

    fixture
        .apply(Fixture::request(app, new, Some(id.clone())))
        .expect("update reviewed official archive");
    assert_eq!(assert_managed(&fixture, app, new_probe), id);
    assert!(!fixture.status(app).can_update);
    let external_status = native_cli_status(app, &external_env, Some(&fixture.write)).unwrap();
    assert_eq!(external_status.installations[0].version.as_deref(), Some(old_probe));
    assert_eq!(external_status.managed_installation, Some(id));
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "downloads and runs official Goose binaries in a temporary prefix"]
fn official_native_cli_agents_binary_goose() {
    official_archive(AppId::Goose, GOOSE, GOOSE);
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "downloads and runs official VT Code binaries in a temporary prefix"]
fn official_native_cli_agents_binary_vtcode() {
    official_archive(AppId::VtCode, VTCODE, ("0.188.5+7bb706338171", "0.189.0+88e91d0d4712"));
}

#[test]
#[ignore = "downloads and runs official Stakpak binaries in a temporary prefix"]
fn official_native_cli_agents_binary_stakpak() {
    official_archive(AppId::Stakpak, STAKPAK, STAKPAK);
}

#[test]
#[ignore = "downloads and runs official Poolside binaries in a temporary prefix"]
fn official_native_cli_agents_binary_poolside() {
    official_archive(AppId::Poolside, POOLSIDE, POOLSIDE);
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "downloads and runs signed official Junie app bundles in a temporary prefix"]
fn official_native_cli_agents_binary_junie() {
    official_archive(AppId::Junie, JUNIE, JUNIE);
}
