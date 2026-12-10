#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use super::*;
use std::process::Command;
use vw_api_app_operations::NativeCliVersionMode;

const OMP_OLD: &str = "19.4.10";
const OMP_NEW: &str = "19.4.11";

fn hermes_fixture() -> Fixture {
    let fixture = Fixture::new();
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    if app_lifecycle::native_cli::existing_native::running_under_rosetta() {
        executable(
            &fixture.write.npm.with_file_name("git"),
            "#!/bin/sh\nexec /usr/bin/arch -arm64 /usr/bin/git \"$@\"\n",
        );
    }
    fixture
}

fn request(app_id: AppId, installation_id: Option<AppInstallationId>) -> AppActionPreviewRequest {
    if let Some(installation_id) = installation_id {
        return AppActionPreviewRequest {
            app_id,
            action: AppLifecycleAction::Update,
            target: AppActionTarget::Installation { installation_id },
        };
    }
    AppActionPreviewRequest {
        app_id,
        action: AppLifecycleAction::Install,
        target: AppActionTarget::Environment {
            environment: if cfg!(target_os = "macos") {
                AppInstallationEnvironment::Macos
            } else {
                AppInstallationEnvironment::Linux
            },
        },
    }
}

fn assert_installable(fixture: &Fixture, app: AppId, command: &str) {
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    let mode = if app == AppId::Omp {
        NativeCliVersionMode::FixedRelease
    } else {
        NativeCliVersionMode::InPlace
    };
    assert_eq!(status.version_mode, mode);
    assert!(status.can_install);
    assert!(status.installations.is_empty());
    assert!(preview(request(app, None), &fixture.env, &fixture.write).is_ok());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
}

fn assert_managed(
    fixture: &Fixture,
    app: AppId,
    command: &str,
    version: &str,
) -> AppInstallationId {
    let status = fixture.status(app);
    let inst = &status.installations[0];
    assert_eq!(inst.version.as_deref(), Some(version));
    assert_eq!(inst.target_host_id, fixture.env.host_id);
    assert_eq!(inst.app_id, app);
    assert_eq!(Path::new(&inst.path), fixture.write.prefix.join("bin").join(command));
    assert_eq!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable);
    let source = if app == AppId::Hermes {
        let target = Path::new(inst.real_path.as_deref().unwrap());
        assert!(target.starts_with(fixture.write.prefix.join(".shiju-hermes")));
        AppInstallationSource::Native
    } else {
        assert_eq!(inst.real_path.as_deref(), Some(inst.path.as_str()));
        AppInstallationSource::System
    };
    assert_eq!(inst.source, source);
    let via_host = scoped_discover(app, &fixture.env, &fixture.write).unwrap();
    let host_inst = via_host.installations.iter().find(|known| known.id == inst.id).unwrap();
    assert_eq!(host_inst.version.as_deref(), Some(version));
    assert_eq!(host_inst.source, source);
    assert_eq!(status.managed_installation.as_ref(), Some(&inst.id));
    assert!(!status.can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    inst.id.clone()
}

fn native_version(root: &Path, version: &str) -> PathBuf {
    let source = root.join("version.c");
    fs::write(
        &source,
        r#"
#include <stdio.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 2 || strcmp(argv[1], "--version")) return 2;
    puts(VERSION);
    return 0;
}
"#,
    )
    .unwrap();
    let binary = root.join(format!("version-{version}"));
    let mut compiler = Command::new("/usr/bin/cc");
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    if app_lifecycle::native_cli::existing_native::running_under_rosetta() {
        compiler = Command::new("/usr/bin/arch");
        compiler.args(["-arm64", "/usr/bin/cc", "-arch", "x86_64"]);
    }
    assert!(
        compiler
            .arg(format!("-DVERSION=\"{version}\""))
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    binary
}

fn downloader(fixture: &Fixture) -> PathBuf {
    fixture.write.npm.with_file_name("curl")
}

fn copy_env(env: &LocalReadEnvironment) -> LocalReadEnvironment {
    LocalReadEnvironment {
        host_id: env.host_id.clone(),
        home: env.home.clone(),
        search_paths: env.search_paths.clone(),
        applications: env.applications.clone(),
    }
}

fn upstream(fixture: &Fixture, app: AppId, artifact: &Path, version: &str) {
    let (url, install) = match app {
        AppId::Agy => (
            "https://antigravity.google/cli/install.sh",
            r#"[ "$1" = --dir ] && [ "$2" = "$HOME/bin" ]
mkdir -p "$2"
cp "$artifact" "$2/agy""#.to_owned(),
        ),
        AppId::Omp => (
            "https://omp.sh/install",
            format!(r#"[ "$1" = --binary ]
{pin}
[ "$PI_INSTALL_DIR" = "$HOME/bin" ]
mkdir -p "$PI_INSTALL_DIR"
cp "$artifact" "$PI_INSTALL_DIR/omp""#, pin = if version == OMP_OLD {
                r#"[ "$#" = 1 ]"#.to_owned()
            } else {
                format!(r#"[ "$2" = --ref ] && [ "$3" = v{version} ]"#)
            }),
        ),
        AppId::Hermes => (
            "https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.sh",
            r#"[ "$1 $2 $3 $4 $5" = '--non-interactive --skip-browser --skip-computer-use --no-gateway-service --dir' ]
[ "$6" = "$HOME/checkout" ] && [ "$HERMES_HOME" = "$HOME/data" ]
mkdir -p "$HERMES_HOME"
mkdir -p "$6/.hermes/bin"
git -C "$6" init -q
git -C "$6" remote add origin https://github.com/NousResearch/hermes-agent.git
cp "$artifact" "$6/.hermes/bin/hermes""#.to_owned(),
        ),
        _ => unreachable!(),
    };
    executable(
        &downloader(fixture),
        &format!(
            r#"#!/bin/sh
set -eu
[ "$1" = -fsSL ] && [ "$2" = '{url}' ] && [ "$3" = -o ]
cat > "$4" <<'INSTALL'
set -eu
artifact='{}'
{install}
INSTALL
"#,
            artifact.display()
        ),
    );
}

fn check_lifecycle(app: AppId, command: &str, old: &str, new: &str) {
    let fixture = if app == AppId::Hermes { hermes_fixture() } else { Fixture::new() };
    assert_installable(&fixture, app, command);
    let artifact = native_version(fixture.root.path(), old);
    let select = |version: &str, id| {
        if app == AppId::Omp { Fixture::request(app, version, id) } else { request(app, id) }
    };
    let external = fixture.env.home.join(".local/bin");
    fs::create_dir_all(&external).unwrap();
    let external = external.join(command);
    fs::copy(&artifact, &external).unwrap();
    let mut external_env = copy_env(&fixture.env);
    external_env.search_paths.push(external.parent().unwrap().into());
    let status = native_cli_status(app, &external_env, Some(&fixture.write)).unwrap();
    assert!(!status.can_install);
    let external_id = status.installations[0].id.clone();
    assert!(status.managed_installation.is_none());
    assert!(fixture.apply(select(new, Some(external_id.clone()))).is_err());
    fs::remove_file(&external).unwrap();

    upstream(&fixture, app, &artifact, old);
    fixture.apply(request(app, None)).unwrap();
    let id = assert_managed(&fixture, app, command, old);
    assert!(fixture.status(app).can_update);
    if app == AppId::Hermes {
        let mut uninstall = request(app, Some(id.clone()));
        uninstall.action = AppLifecycleAction::Uninstall;
        assert!(preview(uninstall, &fixture.env, &fixture.write).is_err());
    }

    let update = select(new, Some(id.clone()));
    let foreign = LocalReadEnvironment {
        host_id: "foreign-host".into(),
        home: fixture.env.home.clone(),
        search_paths: fixture.env.search_paths.clone(),
        applications: fixture.env.applications.clone(),
    };
    assert!(preview(update.clone(), &foreign, &fixture.write).is_err());

    let sibling = match app {
        AppId::Hermes => AppId::Omp,
        _ => AppId::Hermes,
    };
    let mut invalid = update.clone();
    invalid.app_id = sibling;
    assert!(preview(invalid, &fixture.env, &fixture.write).is_err());
    if app == AppId::Omp {
        assert!(fixture.apply(Fixture::request(app, "19.4.9", Some(id.clone()))).is_err());
    }

    executable(&downloader(&fixture), "#!/bin/sh\nexit 22\n");
    assert!(fixture.apply(update.clone()).is_err());
    assert_eq!(assert_managed(&fixture, app, command, old), id);

    let replacement = native_version(fixture.root.path(), new);
    upstream(&fixture, app, &replacement, new);
    fs::copy(&artifact, &external).unwrap();
    assert!(fixture.apply(select(new, Some(external_id))).is_err());
    fixture.apply(update).unwrap();
    assert_eq!(assert_managed(&fixture, app, command, new), id);
    assert_eq!(fs::read(&external).unwrap(), fs::read(artifact).unwrap());
    if app == AppId::Omp {
        assert!(!fixture.status(app).can_update);
    }
}

#[test]
fn native_cli_existing_native_antigravity() {
    check_lifecycle(AppId::Agy, "agy", "1.5.2", "1.5.28");
}

#[test]
fn native_cli_existing_native_omp() {
    check_lifecycle(AppId::Omp, "omp", OMP_OLD, OMP_NEW);
}

#[test]
fn native_cli_existing_native_hermes() {
    check_lifecycle(AppId::Hermes, "hermes", "0.23.6", "1.0.0");
}

fn official_download(url: &str, path: &Path) {
    assert!(
        Command::new("/usr/bin/curl")
            .args(["-fsSL", "--max-time", "240"])
            .arg(url)
            .arg("-o")
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

fn official_asset_sha256(path: &Path, expected: &str) {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(fs::read(path).unwrap());
    assert_eq!(hash.iter().map(|byte| format!("{byte:02x}")).collect::<String>(), expected);
}

#[test]
#[ignore = "downloads verified Oh My Pi binaries into an isolated prefix"]
fn official_native_cli_existing_native_omp() {
    let fixture = Fixture::new();
    let app = AppId::Omp;
    assert_installable(&fixture, app, "omp");
    fixture.apply(Fixture::request(app, OMP_NEW, None)).expect("official Oh My Pi install");
    let id = assert_managed(&fixture, app, "omp", OMP_NEW);

    // The latest installer is the first to require the new signed build manifest.
    // Verify the earlier vendor release against its published SHA256SUMS.txt.
    let entry = fixture.write.prefix.join("bin/omp");
    let old = fixture.root.path().join("older-omp");
    let (asset, expected) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => {
            ("omp-darwin-arm64", "d958bb3fa8719de2a32f58a62eb5403ac5a05fd77f90eb9dc14cb6d17bfd3539")
        }
        ("macos", "x86_64") => {
            ("omp-darwin-x64", "1f290e3e1e8193a0ff2abd4f66722a8a6ed5ff11c9e8526a9b3b59680caae17e")
        }
        ("linux", "aarch64") => {
            ("omp-linux-arm64", "87facb00affa126b7e357272223ad080c835178f7ecdcd5bdd992b379d115bf2")
        }
        ("linux", "x86_64") => {
            ("omp-linux-x64", "1c96e9e542a88e4aa71af4b4c2c74066956b96b348a951199bbb437f94c41c18")
        }
        _ => unreachable!(),
    };
    official_download(
        &format!("https://github.com/can1357/oh-my-pi/releases/download/v{OMP_OLD}/{asset}"),
        &old,
    );
    official_asset_sha256(&old, expected);
    fs::set_permissions(&old, fs::Permissions::from_mode(0o700)).unwrap();
    fs::rename(old, entry).unwrap();
    crate::local_omp::record(&fixture.write.prefix).unwrap();
    assert_eq!(assert_managed(&fixture, app, "omp", OMP_OLD), id);

    fixture
        .apply(Fixture::request(app, OMP_NEW, Some(id.clone())))
        .expect("official Oh My Pi upgrade");
    assert_eq!(assert_managed(&fixture, app, "omp", OMP_NEW), id);
    eprintln!("Oh My Pi: {OMP_OLD} -> {OMP_NEW}");
}

#[test]
#[ignore = "downloads official Antigravity and upgrades a verified older release"]
fn official_native_cli_existing_native_antigravity() {
    use std::io::Write;

    let fixture = Fixture::new();
    let app = AppId::Agy;
    assert_installable(&fixture, app, "agy");
    fixture.apply(request(app, None)).expect("official Antigravity install");
    let installed = &fixture.status(app).installations[0];
    let current = installed
        .version
        .clone()
        .unwrap_or_else(|| panic!("Antigravity readback failed: {:?}", installed.runtime_status));
    let id = assert_managed(&fixture, app, "agy", &current);

    // The current installer serves latest. Verify the old asset against the
    // SHA-256 digest from the official GitHub release before probing it.
    let old = "1.5.2";
    assert_ne!(current, old);
    let (asset, expected) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => (
            "agy_cli_mac_arm64.tar.gz",
            "c3f56b381c4755cdd02e5de67373c24788b2a2aeade156756b4419b67253bd0c",
        ),
        ("macos", "x86_64") => (
            "agy_cli_mac_x64.tar.gz",
            "fe99ebacc6bd46b4bf2d85c718420b28b699210cf7c2e3055242e2dad7a1beb3",
        ),
        ("linux", "aarch64") => (
            "agy_cli_linux_arm64.tar.gz",
            "cd155ecd9bc962037423e6826ed0b61d3b16d84d350cdc9a8c14478f24f5f235",
        ),
        ("linux", "x86_64") => (
            "agy_cli_linux_x64.tar.gz",
            "da696a8dc6122a63d5ffbdd21b02c8a62d5361fba0ed7d3bc2d2619889e62711",
        ),
        _ => unreachable!(),
    };
    let archive = fixture.root.path().join("official-old.tar.gz");
    official_download(
        &format!(
            "https://github.com/google-antigravity/antigravity-cli/releases/download/{old}/{asset}"
        ),
        &archive,
    );
    official_asset_sha256(&archive, expected);
    let members = Command::new("/usr/bin/tar").arg("-tzf").arg(&archive).output().unwrap();
    assert!(members.status.success());
    let member = std::str::from_utf8(&members.stdout)
        .unwrap()
        .lines()
        .find(|name| matches!(*name, "agy" | "antigravity" | "./agy" | "./antigravity"))
        .expect("official Antigravity archive executable");
    let entry = fixture.write.prefix.join("bin/agy");
    let mut seed = tempfile::NamedTempFile::new_in(fixture.root.path()).unwrap();
    assert!(
        Command::new("/usr/bin/tar")
            .arg("-xOf")
            .arg(archive)
            .arg(member)
            .stdout(seed.reopen().unwrap())
            .status()
            .unwrap()
            .success()
    );
    seed.flush().unwrap();
    seed.as_file().set_permissions(fs::Permissions::from_mode(0o700)).unwrap();
    seed.persist(entry).unwrap();
    crate::local_agy::record(&fixture.write.prefix).unwrap();
    assert_eq!(assert_managed(&fixture, app, "agy", old), id);

    fixture.apply(request(app, Some(id.clone()))).expect("official Antigravity upgrade");
    assert_eq!(assert_managed(&fixture, app, "agy", &current), id);
    eprintln!("Antigravity: {old} -> {current}");
}

#[test]
#[ignore = "installs pinned and current official Hermes into isolated checkouts"]
fn official_native_cli_existing_native_hermes() {
    const OLD: &str = "0.23.6";
    const COMMIT: &str = "a6d60eda2aa6d0bf59189a79647ca8e35600a141";
    let fixture = hermes_fixture();
    let app = AppId::Hermes;
    assert_installable(&fixture, app, "hermes");
    // Add the release commit only to the first installer's argv. The bootstrap,
    // checkout, dependency resolution and command publication are all upstream.
    executable(
        &downloader(&fixture),
        &format!(
            r#"#!/bin/sh
set -eu
if [ "$#" = 4 ] && [ "$2" = 'https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.sh' ]; then
    /usr/bin/curl "$1" "$2" "$3" "$4.official"
    cat > "$4" <<'INSTALL'
#!/bin/bash
exec /bin/bash "$0.official" "$@" --commit {COMMIT}
INSTALL
else
    exec /usr/bin/curl "$@"
fi
"#
        ),
    );
    fixture.apply(request(app, None)).expect("official pinned Hermes install");
    let id = assert_managed(&fixture, app, "hermes", OLD);
    fs::remove_file(downloader(&fixture)).unwrap();
    fixture.apply(request(app, Some(id.clone()))).expect("official Hermes upgrade");
    let current = fixture.status(app).installations[0].version.clone().unwrap();
    assert_ne!(current, OLD);
    assert_eq!(assert_managed(&fixture, app, "hermes", &current), id);
    eprintln!("Hermes: {OLD} -> {current}");
}
