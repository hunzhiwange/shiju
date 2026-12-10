#![cfg(all(
    any(target_os = "macos", all(target_os = "linux", target_env = "gnu")),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use super::*;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use app_lifecycle::native_cli::{Archive, Channel, HostPlatform, Recipe, registered};
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
use sha2::{Digest, Sha256};
use vw_api_app_operations::NativeCliVersionMode;

const DIMCODE: (&str, &str) = ("0.5.36", "0.5.38");
const AUTOHAND: (&str, &str) = ("0.9.13", "0.9.14");
const AUGGIE: (&str, &str) = ("1.2.2", "1.2.3");
const SNOW: (&str, &str) = ("0.9.19", "0.9.20");
const SIGIT: (&str, &str) = ("1.7.10", "1.7.11");

fn assert_install_slot(fixture: &Fixture, app: AppId, command: &str, version: &str) {
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert!(status.installations.is_empty());
    assert!(status.can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
    assert!(preview(Fixture::request(app, version, None), &fixture.env, &fixture.write).is_ok());
}

fn assert_external(fixture: &mut Fixture, app: AppId, command: &str, old: &str, new: &str) {
    let external = fixture.root.path().join("external");
    fs::create_dir(&external).unwrap();
    let entry = external.join(command);
    let script = format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho '{command} {old}'\n");
    executable(&entry, &script);
    fixture.env.search_paths.insert(0, external);

    let status = fixture.status(app);
    let installed = &status.installations[0];
    assert!(installed.is_path_default);
    assert_eq!(installed.app_id, app);
    assert_eq!(Path::new(&installed.path), entry);
    assert_eq!(installed.version.as_deref(), Some(old));
    assert!(!status.can_install);
    fixture.env.search_paths.remove(0);
    assert!(fixture.apply(Fixture::request(app, new, Some(installed.id.clone()))).is_err());
    assert_eq!(fs::read_to_string(&entry).unwrap(), script);
}

fn npm_fixture(app: AppId, package: &str, command: &str, (old, new): (&str, &str)) {
    let mut fixture = Fixture::new();
    assert_install_slot(&fixture, app, command, old);
    assert_eq!(fixture.status(app).version_mode, NativeCliVersionMode::Selectable);
    assert_external(&mut fixture, app, command, old, new);

    executable(
        &fixture.write.npm,
        &format!(
            r#"#!/bin/sh
set -eu
[ "$1 $2" = 'install --global' ]
[ "${{3%@*}}" = '{package}' ]
[ "$4" = '--registry=https://registry.npmjs.org' ]
[ "$5 $6 $7" = '--engine-strict --include=optional --ignore-scripts=true' ]
version=${{3##*@}}
dir="$npm_config_prefix/lib/node_modules/{package}"
mkdir -p "$dir" "$npm_config_prefix/bin"
printf '{{"name":"{package}","version":"%s","bin":{{"{command}":"cli"}}}}\n' "$version" > "$dir/package.json"
printf '#!/bin/sh\n[ "$1" = --version ] || exit 2\necho "{command} %s"\n' "$version" > "$dir/cli"
chmod 700 "$dir/cli"
ln -s '../lib/node_modules/{package}/cli' "$npm_config_prefix/bin/{command}"
"#
        ),
    );
    fixture.apply(Fixture::request(app, old, None)).unwrap();
    let id = fixture.assert_version(app, old);
    assert!(fixture.apply(Fixture::request(app, old, Some(id.clone()))).is_err());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);

    let saved_host = std::mem::replace(&mut fixture.env.host_id, "another-command-host".into());
    assert!(fixture.apply(Fixture::request(app, new, Some(id.clone()))).is_err());
    fixture.env.host_id = saved_host;
    let other_app = if app == AppId::Snow { AppId::DimCode } else { AppId::Snow };
    assert!(fixture.apply(Fixture::request(other_app, new, Some(id.clone()))).is_err());

    fixture.apply(Fixture::request(app, new, Some(id.clone()))).unwrap();
    assert_eq!(fixture.assert_version(app, new), id);
    let external = fixture.root.path().join("external").join(command);
    assert!(fs::read_to_string(external).unwrap().contains(old));

    let manifest = fixture.write.prefix.join("lib/node_modules").join(package).join("package.json");
    let data = fs::read_to_string(&manifest).unwrap().replace(package, "unrelated-package");
    fs::write(manifest, data).unwrap();
    assert!(fixture.status(app).managed_installation.is_none());
    assert!(fixture.apply(Fixture::request(app, "9.9.9", Some(id))).is_err());
}

#[cfg(target_arch = "x86_64")]
fn discovery_only_fixture(app: AppId, command: &str, (old, new): (&str, &str)) {
    let mut fixture = Fixture::new();
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert_eq!(status.version_mode, NativeCliVersionMode::Unavailable);
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(preview(Fixture::request(app, old, None), &fixture.env, &fixture.write).is_err());
    assert_external(&mut fixture, app, command, old, new);
}

#[test]
fn native_cli_agents_commands_dimcode() {
    #[cfg(target_arch = "x86_64")]
    discovery_only_fixture(AppId::DimCode, "dim", DIMCODE);
    #[cfg(target_arch = "aarch64")]
    npm_fixture(AppId::DimCode, "dimcode", "dim", DIMCODE);
}

#[test]
fn native_cli_agents_commands_autohand() {
    npm_fixture(AppId::Autohand, "autohand-cli", "autohand", AUTOHAND);
}

#[test]
fn native_cli_agents_commands_auggie() {
    npm_fixture(AppId::Auggie, "@augmentcode/auggie", "auggie", AUGGIE);
}

#[test]
fn native_cli_agents_commands_snow() {
    npm_fixture(AppId::Snow, "snow-ai", "snow", SNOW);
}

#[cfg(target_os = "linux")]
#[test]
fn native_cli_agents_commands_sigit() {
    npm_fixture(AppId::Sigit, "@getsigit/sigit", "sigit", SIGIT);
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[test]
fn native_cli_agents_commands_sigit() {
    discovery_only_fixture(AppId::Sigit, "sigit", SIGIT);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_agents_commands_sigit() {
    let mut fixture = Fixture::new();
    let app = AppId::Sigit;
    let (old, new) = SIGIT;
    assert_install_slot(&fixture, app, "sigit", old);
    assert_eq!(fixture.status(app).version_mode, NativeCliVersionMode::FixedRelease);
    assert_external(&mut fixture, app, "sigit", old, new);
    assert!(fixture.apply(Fixture::request(app, "9.9.9", None)).is_err());

    let official = registered(app, HostPlatform::MacosArm64).unwrap();
    let [current, previous] = official.channel.archives().unwrap() else {
        panic!("expected two reviewed siGit releases");
    };
    assert_eq!((previous.version, current.version), SIGIT);
    let (old_archive, old_path) = sigit_fixture_archive(&fixture, previous);
    let (new_archive, new_path) = sigit_fixture_archive(&fixture, current);
    let archives = Box::leak(Box::new([new_archive, old_archive]));
    let recipe = Recipe { channel: Channel::Archive(archives), ..*official };
    let observe = || fixture.status(app).installations;
    let install = Fixture::request(app, old, None);
    let apply = |archive, path: &Path, request: &AppActionPreviewRequest| {
        native_cli::apply_archive_fixture(
            &recipe,
            archive,
            path,
            request,
            &fixture.write,
            observe(),
        )
    };
    assert!(apply(&archives[1], &new_path, &install).is_err());
    assert!(observe().is_empty());
    apply(&archives[1], &old_path, &install).unwrap();
    let before = observe().pop().unwrap();
    assert_eq!(before.version.as_deref(), Some(old));
    // The test build reports the official version but lacks the stock executable digest.
    assert!(fixture.status(app).managed_installation.is_none());
    assert!(fixture.apply(Fixture::request(app, new, Some(before.id.clone()))).is_err());
    let update = Fixture::request(app, new, Some(before.id.clone()));
    apply(&archives[0], &new_path, &update).unwrap();
    let after = observe().pop().unwrap();
    assert_eq!(after.version.as_deref(), Some(new));
    assert_eq!(after.id, before.id);
    assert!(apply(&archives[0], &new_path, &update).is_err());
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn sigit_fixture_archive(fixture: &Fixture, release: &Archive) -> (Archive, PathBuf) {
    let directory = fixture.root.path().join(release.version);
    fs::create_dir(&directory).unwrap();
    let script =
        format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho 'sigit {}'\n", release.version);
    executable(&directory.join(release.member), &script);
    let path = directory.join("fixture.tar.gz");
    assert!(
        std::process::Command::new("/usr/bin/tar")
            .current_dir(directory)
            .arg("-czf")
            .arg(&path)
            .arg(release.member)
            .status()
            .unwrap()
            .success()
    );
    let archive = Archive {
        version: release.version,
        url: release.url,
        member: release.member,
        sha256: Sha256::digest(fs::read(&path).unwrap()).into(),
        executable_sha256: Sha256::digest(script.as_bytes()).into(),
    };
    (archive, path)
}

#[cfg(target_arch = "aarch64")]
#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_commands_dimcode() {
    official_npm(AppId::DimCode, DIMCODE.0, DIMCODE.1);
}

#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_commands_autohand() {
    official_npm(AppId::Autohand, AUTOHAND.0, AUTOHAND.1);
}

#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_commands_auggie() {
    official_npm(AppId::Auggie, AUGGIE.0, AUGGIE.1);
}

#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_commands_snow() {
    official_npm(AppId::Snow, SNOW.0, SNOW.1);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "downloads official siGit npm releases in a temporary prefix"]
fn official_native_cli_agents_commands_sigit() {
    official_npm(AppId::Sigit, SIGIT.0, SIGIT.1);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "downloads reviewed official siGit archives in a temporary prefix"]
fn official_native_cli_agents_commands_sigit() {
    let mut fixture = Fixture::new();
    let app = AppId::Sigit;
    let (old, new) = SIGIT;
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&reqwest::Client::new(), app)).unwrap();
    assert_eq!(releases, [new, old]);
    assert_external(&mut fixture, app, "sigit", old, new);
    assert_install_slot(&fixture, app, "sigit", old);
    fixture.apply(Fixture::request(app, old, None)).expect("official siGit install");
    let id = fixture.assert_version(app, old);
    assert!(fixture.apply(Fixture::request(app, old, Some(id.clone()))).is_err());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    let foreign_host = std::mem::replace(&mut fixture.env.host_id, "another-sigit-host".into());
    assert!(fixture.apply(Fixture::request(app, new, Some(id.clone()))).is_err());
    fixture.env.host_id = foreign_host;
    fixture.apply(Fixture::request(app, new, Some(id.clone()))).expect("official siGit update");
    let status = fixture.status(app);
    let installed = &status.installations[0];
    let path = fixture.write.prefix.join("bin/sigit");
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert_eq!(installed.version.as_deref(), Some(new));
    assert_eq!(installed.runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert_eq!(installed.source, AppInstallationSource::Native);
    assert_eq!(installed.real_path.as_deref().map(Path::new), Some(path.as_path()));
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(fixture.apply(Fixture::request(app, new, Some(id))).is_err());
}
