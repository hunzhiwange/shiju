#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use super::*;
use vw_api_app_operations::NativeCliVersionMode;

fn npm_fixture(package: &str, cli: &str) -> Fixture {
    let fixture = Fixture::new();
    let suffix = if cli == "copilot" { "." } else { "" };
    executable(
        &fixture.write.npm,
        &format!(
            r#"#!/bin/sh
set -eu
[ "$1 $2" = "install --global" ]
[ "${{3%@*}}" = "{package}" ]
[ "$4" = "--registry=https://registry.npmjs.org" ]
[ "$5 $6 $7" = "--engine-strict --include=optional --ignore-scripts=true" ]
version=${{3##*@}}
dir="$npm_config_prefix/lib/node_modules/{package}"
mkdir -p "$dir/bin" "$npm_config_prefix/bin"
printf '{{"name":"{package}","version":"%s","bin":{{"{cli}":"bin/{cli}"}}}}\n' "$version" > "$dir/package.json"
printf '#!/bin/sh\nprintf "CLI %s{suffix}\\n"\n' "$version" > "$dir/bin/{cli}"
chmod 700 "$dir/bin/{cli}"
ln -s "../lib/node_modules/{package}/bin/{cli}" "$npm_config_prefix/bin/{cli}"
"#,
        ),
    );
    fixture
}

fn assert_install_slot(fixture: &Fixture, app: AppId, cli: &str, first: &str) {
    assert_eq!(fixture.status(app).entry.cli_command.as_deref(), Some(cli));
    assert!(fixture.status(app).can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
    let request = Fixture::request(app, first, None);
    assert!(preview(request.clone(), &fixture.env, &fixture.write).is_ok());
    let external = fixture.root.path().join("outside");
    let entry = fixture.write.prefix.join("bin").join(cli);
    executable(&external, &format!("#!/bin/sh\necho {first}\n"));
    symlink(&external, &entry).unwrap();
    let status = fixture.status(app);
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(status.managed_installation.is_none());
    let installation_id = status.installations[0].id.clone();
    assert!(fixture.apply(request).is_err());
    assert!(fixture.apply(Fixture::request(app, first, Some(installation_id))).is_err());
    assert!(entry.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(external).unwrap(), format!("#!/bin/sh\necho {first}\n"));
    fs::remove_file(entry).unwrap();
}

fn assert_npm_lifecycle(app: AppId, package: &str, cli: &str) {
    let fixture = npm_fixture(package, cli);
    assert_install_slot(&fixture, app, cli, "1.0.0");
    assert_eq!(fixture.status(app).version_mode, NativeCliVersionMode::Selectable);
    fixture.apply(Fixture::request(app, "1.0.0", None)).unwrap();
    let id = fixture.assert_version(app, "1.0.0");
    assert!(fixture.apply(Fixture::request(app, "1.0.0", Some(id.clone()))).is_err());
    let other = if app == AppId::Copilot { AppId::Droid } else { AppId::Copilot };
    assert!(fixture.apply(Fixture::request(other, "1.1.0", Some(id.clone()))).is_err());
    fixture.apply(Fixture::request(app, "1.1.0", Some(id.clone()))).unwrap();
    assert_eq!(fixture.assert_version(app, "1.1.0"), id);
}

fn assert_read_only(app: AppId, cli: &str, first: &str, second: &str) {
    let fixture = Fixture::new();
    assert!(!fixture.status(app).can_install);
    let entry = fixture.write.prefix.join("bin").join(cli);
    let contents = format!("#!/bin/sh\necho {first}\n");
    executable(&entry, &contents);
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(cli));
    assert_eq!(status.version_mode, NativeCliVersionMode::Unavailable);
    assert_eq!(status.installations[0].version.as_deref(), Some(first));
    assert!(!status.can_update);
    assert!(status.managed_installation.is_none());
    assert!(fixture.apply(Fixture::request(app, first, None)).is_err());
    assert!(
        fixture
            .apply(Fixture::request(app, second, Some(status.installations[0].id.clone())))
            .is_err()
    );
    assert_eq!(fs::read_to_string(entry).unwrap(), contents);
}

#[test]
fn native_cli_copilot_cursor_copilot() {
    if cfg!(target_arch = "x86_64") {
        assert_read_only(AppId::Copilot, "copilot", "1.0.123", "1.0.124");
    } else {
        assert_npm_lifecycle(AppId::Copilot, "@github/copilot", "copilot");
    }
}

#[test]
fn native_cli_copilot_cursor_droid() {
    assert_npm_lifecycle(AppId::Droid, "@factory/cli", "droid");
}

#[test]
fn native_cli_copilot_cursor_cursor() {
    let fixture = Fixture::new();
    for name in ["cursor", "agent"] {
        executable(&fixture.write.prefix.join("bin").join(name), "#!/bin/sh\necho 1.2.3\n");
    }
    let status = fixture.status(AppId::Cursor);
    assert!(status.installations.is_empty());
    assert!(status.managed_installation.is_none());
    assert_install_slot(&fixture, AppId::Cursor, "cursor-agent", "2026.12.10-878bda3");
}

#[test]
fn native_cli_copilot_cursor_kiro() {
    if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        assert_read_only(AppId::Kiro, "kiro-cli", "3.10.0", "3.10.1");
    } else {
        let fixture = Fixture::new();
        assert_install_slot(&fixture, AppId::Kiro, "kiro-cli", "3.10.0");
        assert_eq!(fixture.status(AppId::Kiro).version_mode, NativeCliVersionMode::FixedRelease);
    }
}

#[cfg(target_arch = "aarch64")]
#[test]
#[ignore = "downloads official packages and executes them in a temporary prefix"]
fn official_native_cli_copilot_cursor_copilot() {
    official_npm(AppId::Copilot, "1.0.123", "1.0.124");
}

#[test]
#[ignore = "downloads official packages and executes them in a temporary prefix"]
fn official_native_cli_copilot_cursor_droid() {
    official_npm(AppId::Droid, "1.30.0", "1.31.0");
}

fn official_archive(app: AppId, cli: &str, first: &str, second: &str) {
    let fixture = official_npm_fixture();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let client =
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&client, app)).unwrap();
    assert!(releases.iter().any(|version| version == first));
    assert!(releases.iter().any(|version| version == second));

    assert_install_slot(&fixture, app, cli, first);
    fixture.apply(Fixture::request(app, first, None)).unwrap();
    let id = fixture.assert_version(app, first);
    assert!(fixture.apply(Fixture::request(app, first, Some(id.clone()))).is_err());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    let other_host = LocalReadEnvironment {
        host_id: "other-host".into(),
        home: fixture.env.home.clone(),
        search_paths: fixture.env.search_paths.clone(),
        applications: fixture.env.applications.clone(),
    };
    let update = Fixture::request(app, second, Some(id.clone()));
    assert!(preview(update.clone(), &other_host, &fixture.write).is_err());
    assert!(fixture.apply(Fixture::request(AppId::Copilot, second, Some(id.clone()))).is_err());
    fixture.apply(update).unwrap();

    let status = fixture.status(app);
    let inst = &status.installations[0];
    assert_eq!(inst.id, id);
    assert_eq!(inst.version.as_deref(), Some(second));
    assert_eq!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert_eq!(inst.source, AppInstallationSource::Native);
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert!(!status.can_install);
    assert!(!status.can_update);
}

#[test]
#[ignore = "downloads both official Cursor bundles and executes them in a temporary prefix"]
fn official_native_cli_copilot_cursor_cursor() {
    official_archive(AppId::Cursor, "cursor-agent", "2026.12.10-878bda3", "2026.12.10-bbb5732");
}

#[test]
#[ignore = "downloads official archives and executes them in a temporary prefix"]
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
fn official_native_cli_copilot_cursor_kiro() {
    official_archive(AppId::Kiro, "kiro-cli", "3.10.0", "3.10.1");
}
