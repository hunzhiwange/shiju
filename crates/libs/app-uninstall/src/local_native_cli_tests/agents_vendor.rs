#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64"),
))]

use super::*;
use vw_api_app_identity::AppInstallationEnvironment;
use vw_api_app_operations::NativeCliVersionMode;

fn assert_empty(fixture: &Fixture, app: AppId, command: &str, mode: NativeCliVersionMode) {
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert_eq!(status.version_mode, mode);
    assert!(status.installations.is_empty());
    assert!(status.can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
}

fn assert_external(fixture: &mut Fixture, app: AppId, command: &str) -> AppInstallationId {
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let entry = outside.join(command);
    executable(&entry, "#!/bin/sh\necho 0.1.0\n");
    fixture.env.search_paths.insert(0, outside);
    let status = fixture.status(app);
    let external = &status.installations[0];
    assert_eq!(external.version.as_deref(), Some("0.1.0"));
    assert!(!status.can_install);
    assert!(status.managed_installation.as_ref() != Some(&external.id));
    external.id.clone()
}

#[test]
fn native_cli_agents_vendor_mimo() {
    let mut fixture = Fixture::new();
    let app = AppId::MiMoCode;
    assert_empty(&fixture, app, "mimo", NativeCliVersionMode::FixedRelease);
    assert!(preview(Fixture::request(app, "0.1.17", None), &fixture.env, &fixture.write).is_ok());
    assert!(preview(Fixture::request(app, "0.1.16", None), &fixture.env, &fixture.write).is_err());

    // The native name and a plausible version do not establish archive ownership.
    executable(&fixture.write.prefix.join("bin/mimo"), "#!/bin/sh\necho 0.1.17\n");
    assert!(fixture.status(app).managed_installation.is_none());
    assert!(!fixture.status(app).can_install);
    let id = assert_external(&mut fixture, app, "mimo");
    assert!(fixture.apply(Fixture::request(app, "0.1.18", Some(id))).is_err());
    assert!(fixture.status(app).installations[0].is_path_default);
}

#[test]
fn native_cli_agents_vendor_kilo() {
    let mut fixture = Fixture::new();
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("linux", "x86_64") => "linux-x64",
        _ => unreachable!("test is gated to supported Unix hosts"),
    };
    executable(
        &fixture.write.npm,
        &r#"#!/bin/sh
set -eu
[ "$1 $2" = "install --global" ]
[ "${3%@*}" = "@kilocode/cli" ]
[ "$4 $5 $6 $7" = "--registry=https://registry.npmjs.org --engine-strict --include=optional --ignore-scripts=true" ]
version=${3##*@}
prefix=$npm_config_prefix
package=$prefix/lib/node_modules/@kilocode/cli
optional=$package/node_modules/@kilocode/cli-darwin-arm64
mkdir -p "$prefix/bin" "$package/bin" "$optional/bin"
printf '{"name":"@kilocode/cli","version":"%s","bin":{"kilo":"bin/kilo","kilocode":"bin/kilo"}}\n' "$version" > "$package/package.json"
printf '#!/bin/sh\necho %s\n' "$version" > "$optional/bin/kilo"
# npm uses a regular launcher and two links to it.
printf '#!/bin/sh\nexec "$(dirname "$0")/../lib/node_modules/@kilocode/cli/node_modules/@kilocode/cli-darwin-arm64/bin/kilo"\n' > "$package/bin/kilo"
chmod 700 "$package/bin/kilo" "$optional/bin/kilo"
ln -s ../lib/node_modules/@kilocode/cli/bin/kilo "$prefix/bin/kilo"
ln -s ../lib/node_modules/@kilocode/cli/bin/kilo "$prefix/bin/kilocode"
"#
        .replace("darwin-arm64", platform),
    );
    let app = AppId::KiloCode;
    assert_empty(&fixture, app, "kilo", NativeCliVersionMode::Selectable);
    fixture.apply(Fixture::request(app, "7.8.38", None)).unwrap();
    let id = fixture.assert_version(app, "7.8.38");
    assert!(fixture.apply(Fixture::request(app, "7.8.38", Some(id.clone()))).is_err());

    let foreign = assert_external(&mut fixture, app, "kilo");
    assert!(fixture.apply(Fixture::request(app, "7.8.40", Some(foreign))).is_err());
    fixture.env.search_paths.remove(0);
    let other_host = LocalReadEnvironment {
        host_id: "different-executor".into(),
        home: fixture.env.home.clone(),
        search_paths: fixture.env.search_paths.clone(),
        applications: fixture.env.applications.clone(),
    };
    assert!(
        preview(Fixture::request(app, "7.8.40", Some(id.clone())), &other_host, &fixture.write)
            .is_err()
    );
    assert!(fixture.apply(Fixture::request(AppId::MiMoCode, "0.1.18", Some(id.clone()))).is_err());
    fixture.apply(Fixture::request(app, "7.8.40", Some(id.clone()))).unwrap();
    assert_eq!(fixture.assert_version(app, "7.8.40"), id);
    assert_eq!(
        fs::read_to_string(fixture.root.path().join("external/kilo")).unwrap(),
        "#!/bin/sh\necho 0.1.0\n"
    );

    let manifest = fixture.write.prefix.join("lib/node_modules/@kilocode/cli/package.json");
    fs::write(manifest, r#"{"name":"@other/cli","version":"7.8.40","bin":{"kilo":"bin/kilo"}}"#)
        .unwrap();
    assert!(fixture.status(app).managed_installation.is_none());
    assert!(fixture.apply(Fixture::request(app, "7.8.41", Some(id))).is_err());
}

fn vibe_install() -> AppActionPreviewRequest {
    AppActionPreviewRequest {
        app_id: AppId::Vibe,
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

fn vibe_update(installation_id: AppInstallationId) -> AppActionPreviewRequest {
    AppActionPreviewRequest {
        app_id: AppId::Vibe,
        action: AppLifecycleAction::Update,
        target: AppActionTarget::Installation { installation_id },
    }
}

#[test]
fn native_cli_agents_vendor_vibe() {
    // Scope the fake uv to this test in a child. Other tests retain the host PATH.
    let marker = "SHIJU_VENDOR_VIBE_FIXTURE";
    if std::env::var_os(marker).is_none() {
        let tools = tempfile::tempdir().unwrap();
        executable(
            &tools.path().join("uv"),
            r#"#!/bin/sh
set -eu
[ "$1 $2 $3 $4 $6" = "tool install --no-config --python --managed-python" ]
[ "$7 $8" = "--default-index https://pypi.org/simple" ]
tool="$UV_TOOL_DIR/mistral-vibe"
case "$5 $9" in
    "3.14 mistral-vibe") version=3.2.1 ;;
    "3.14 mistral-vibe@latest") version=3.2.2 ;;
    "3.13 --no-build")
        [ "${10} ${11}" = "--upgrade mistral-vibe>=2.24.0" ]
        if [ -e "$tool/uv-receipt.toml" ]; then version=3.2.2; else version=3.2.1; fi ;;
    *) exit 2 ;;
esac
mkdir -p "$tool/bin" "$UV_CACHE_DIR" "$UV_PYTHON_INSTALL_DIR"
for command in vibe vibe-acp vibe-app-server; do
  printf '#!/bin/sh\nprintf "vibe %s\\n"\n' "$version" > "$tool/bin/$command"
  chmod 700 "$tool/bin/$command"
  if [ ! -L "$UV_TOOL_BIN_DIR/$command" ]; then
    ln -s "$tool/bin/$command" "$UV_TOOL_BIN_DIR/$command"
  fi
done
touch "$tool/uv-receipt.toml"
"#,
        );
        let test_name = format!(
            "{}::native_cli_agents_vendor_vibe",
            module_path!().split_once("::").unwrap().1
        );
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test_name, "--nocapture"])
            .env(marker, "1")
            .env(
                "PATH",
                std::env::join_paths([tools.path(), Path::new("/usr/bin"), Path::new("/bin")])
                    .unwrap(),
            )
            .output()
            .unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        return;
    }

    let mut fixture = Fixture::new();
    let app = AppId::Vibe;
    assert_empty(&fixture, app, "vibe", NativeCliVersionMode::InPlace);
    let mut wrong_host = vibe_install();
    wrong_host.target = AppActionTarget::Environment {
        environment: if cfg!(target_os = "macos") {
            AppInstallationEnvironment::Linux
        } else {
            AppInstallationEnvironment::Macos
        },
    };
    assert!(fixture.apply(wrong_host).is_err());
    let companion = fixture.write.prefix.join("bin/vibe-acp");
    executable(&companion, "#!/bin/sh\necho external\n");
    assert!(!fixture.status(app).can_install);
    assert!(fixture.apply(vibe_install()).is_err());
    fs::remove_file(companion).unwrap();

    fixture.apply(vibe_install()).unwrap();
    let id = fixture.assert_version(app, "3.2.1");
    let outside = assert_external(&mut fixture, app, "vibe");
    assert!(fixture.apply(vibe_update(outside)).is_err());
    fixture.env.search_paths.remove(0);
    fixture.apply(vibe_update(id.clone())).unwrap();
    assert_eq!(fixture.assert_version(app, "3.2.2"), id);
    assert!(fixture.apply(vibe_update(id)).is_err());
}

const CORTEX: [&str; 2] = ["1.2.46", "1.2.64"];
const AMP: [&str; 2] = ["0.0.1796904055-gcbf9ab", "0.0.1796918443-g16645f"];

fn check_bundle(app: AppId, command: &str, [older, newer]: [&str; 2]) {
    let mut fixture = Fixture::new();
    assert_empty(&fixture, app, command, NativeCliVersionMode::FixedRelease);
    for version in [older, newer] {
        assert!(
            preview(Fixture::request(app, version, None), &fixture.env, &fixture.write).is_ok()
        );
    }
    assert!(preview(Fixture::request(app, "1.2.99", None), &fixture.env, &fixture.write).is_err());
    let entry = fixture.write.prefix.join("bin").join(command);
    executable(&entry, &format!("#!/bin/sh\necho {older}\n"));
    let status = fixture.status(app);
    assert!(!status.can_install && !status.can_update);
    assert!(status.managed_installation.is_none());
    fs::remove_file(&entry).unwrap();
    let id = assert_external(&mut fixture, app, command);
    fixture.env.search_paths.remove(0);
    assert!(fixture.apply(Fixture::request(app, newer, Some(id))).is_err());
    symlink(fixture.root.path().join("external").join(command), &entry).unwrap();
    assert!(fixture.apply(Fixture::request(app, older, None)).is_err());
    assert_eq!(fs::read_to_string(entry).unwrap(), "#!/bin/sh\necho 0.1.0\n");
}

#[test]
fn native_cli_agents_vendor_cortex() {
    check_bundle(AppId::CortexCode, "cortex", CORTEX);
}

#[test]
fn native_cli_agents_vendor_amp() {
    check_bundle(AppId::Amp, "amp", AMP);
    let fixture = Fixture::new();
    for invalid in ["0.0.1796918443", "0.0.1796918443-g000000", "0.0.1796918443-g16645f+other"] {
        assert!(
            preview(Fixture::request(AppId::Amp, invalid, None), &fixture.env, &fixture.write)
                .is_err()
        );
    }
}

fn official_archive(app: AppId, command: &str, [first, second]: [&str; 2]) {
    let mut fixture = official_npm_fixture();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&reqwest::Client::new(), app)).unwrap();
    assert_eq!(releases, [second, first]);
    assert_empty(&fixture, app, command, NativeCliVersionMode::FixedRelease);
    let external = assert_external(&mut fixture, app, command);
    fixture.env.search_paths.remove(0);
    fixture.apply(Fixture::request(app, first, None)).expect("official archive installation");
    let id = fixture.assert_version(app, first);
    assert!(fixture.apply(Fixture::request(app, first, Some(id.clone()))).is_err());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    assert!(fixture.apply(Fixture::request(app, second, Some(external))).is_err());
    let update = Fixture::request(app, second, Some(id.clone()));
    let original_host = fixture.env.host_id.clone();
    fixture.env.host_id.push_str("-foreign");
    assert!(preview(update.clone(), &fixture.env, &fixture.write).is_err());
    fixture.env.host_id = original_host;
    let mut foreign = update.clone();
    foreign.app_id = AppId::KiloCode;
    assert!(preview(foreign, &fixture.env, &fixture.write).is_err());
    fixture.apply(update).expect("official archive upgrade");
    let result = fixture.status(app);
    assert_eq!(result.managed_installation, Some(id.clone()));
    assert_eq!(result.installations[0].version.as_deref(), Some(second));
    assert_eq!(result.installations[0].runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert!(!result.can_update);
    assert!(fixture.apply(Fixture::request(app, first, Some(id))).is_err());
    assert_eq!(
        fs::read_to_string(fixture.root.path().join("external").join(command)).unwrap(),
        "#!/bin/sh\necho 0.1.0\n"
    );
    eprintln!("{command}: {first} -> {second}");
}

#[test]
#[ignore = "downloads two Xiaomi release archives and executes them in a temporary prefix"]
fn official_native_cli_agents_vendor_mimo() {
    official_archive(AppId::MiMoCode, "mimo", ["0.1.17", "0.1.18"]);
}

#[test]
#[ignore = "downloads two Kilo npm releases and executes them in a temporary prefix"]
fn official_native_cli_agents_vendor_kilo() {
    official_npm(AppId::KiloCode, "7.8.38", "7.8.40");
}

#[test]
#[ignore = "downloads Mistral Vibe wheels and executes them in temporary uv environments"]
fn official_native_cli_agents_vendor_vibe() {
    use app_lifecycle::native_cli::{self, Channel, HostPlatform};
    let first =
        if cfg!(all(target_os = "macos", target_arch = "x86_64")) { "2.23.0" } else { "3.2.1" };
    let latest = official_npm_fixture();
    latest.apply(vibe_install()).unwrap();
    let current = latest.status(AppId::Vibe).installations[0].version.clone().unwrap();
    let latest_id = latest.assert_version(AppId::Vibe, &current);
    assert!(latest.apply(vibe_update(latest_id)).is_err());

    // Prepare an older official PyPI wheel with uv, then run the normal update
    // action. The independent cold install above uses the regular recipe.
    let older = official_npm_fixture();
    let recipe = native_cli::registered(AppId::Vibe, HostPlatform::current().unwrap()).unwrap();
    let Channel::Official(official) = &recipe.channel else {
        panic!("expected Vibe uv recipe");
    };
    let mut spec = (official.install)(&older.write.prefix).unwrap();
    *spec.args.last_mut().unwrap() = format!("mistral-vibe=={first}");
    let home = (official.prepare_home)(&older.write.prefix).unwrap();
    let mut command = std::process::Command::new(spec.program);
    command.args(spec.args);
    let _config = app_lifecycle::process::WriteProcessEnvironment::new(
        home,
        older.write.prefix.clone(),
        older.write.npm.parent().unwrap().into(),
    )
    .apply(&mut command)
    .unwrap();
    command.envs(spec.env);
    app_lifecycle::process::run_command(command).unwrap();
    let id = older.assert_version(AppId::Vibe, first);
    assert_ne!(first, current);
    assert!(!native_cli_status(AppId::Vibe, &older.env, None).unwrap().can_update);
    older.apply(vibe_update(id.clone())).unwrap();
    assert_eq!(older.assert_version(AppId::Vibe, &current), id);
    eprintln!("vibe: {first} -> {current}");
}

#[test]
#[ignore = "downloads and verifies two complete Snowflake Cortex Code releases"]
fn official_native_cli_agents_vendor_cortex() {
    official_archive(AppId::CortexCode, "cortex", CORTEX);
}

#[test]
#[ignore = "downloads and verifies two official Amp platform releases"]
fn official_native_cli_agents_vendor_amp() {
    official_archive(AppId::Amp, "amp", AMP);
}
