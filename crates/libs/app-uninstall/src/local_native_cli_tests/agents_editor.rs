#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64"),
))]

use super::*;
use std::process::{Command, Stdio};

fn observed_external(app: AppId, fixture: &Fixture, outside: PathBuf) -> NativeCliStatus {
    let env = LocalReadEnvironment {
        host_id: fixture.env.host_id.clone(),
        home: fixture.env.home.clone(),
        search_paths: vec![outside, fixture.write.prefix.join("bin")],
        applications: fixture.env.applications.clone(),
    };
    native_cli_status(app, &env, Some(&fixture.write)).unwrap()
}

fn npm_fixture(app: AppId, package: &str, command: &str) {
    let mut fixture = Fixture::new();
    executable(
        &fixture.write.npm,
        &format!(
            r#"#!/bin/sh
set -eu
[ "$1 $2" = 'install --global' ]
[ "${{3%@*}}" = '{package}' ]
[ "$4" = '--registry=https://registry.npmjs.org' ]
version=${{3##*@}}
dir="$npm_config_prefix/lib/node_modules/{package}"
mkdir -p "$dir" "$npm_config_prefix/bin"
printf '{{"name":"{package}","version":"%s","bin":{{"{command}":"cli"}}}}\n' "$version" > "$dir/package.json"
printf '#!/bin/sh\n[ "$1" = "--version" ] || exit 1\nprintf "%%s\\n" "%s"\n' "$version" > "$dir/cli"
chmod 700 "$dir/cli"
ln -s '../lib/node_modules/{package}/cli' "$npm_config_prefix/bin/{command}"
"#
        ),
    );
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert!(status.installations.is_empty());
    assert!(status.can_install);
    let first = "2.1.0";
    let next = "2.2.0";
    fixture.apply(Fixture::request(app, first, None)).unwrap();
    let id = fixture.assert_version(app, first);
    assert!(fixture.apply(Fixture::request(app, first, Some(id.clone()))).is_err());
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);

    let host = std::mem::replace(&mut fixture.env.host_id, "different-editor-host".into());
    assert!(fixture.apply(Fixture::request(app, next, Some(id.clone()))).is_err());
    fixture.env.host_id = host;
    assert!(fixture.apply(Fixture::request(AppId::Gemini, next, Some(id.clone()))).is_err());

    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let external = outside.join(command);
    let script = format!("#!/bin/sh\nprintf '%s\\n' '2.0.0'\n");
    executable(&external, &script);
    let status = observed_external(app, &fixture, outside);
    let installed = &status.installations[0];
    assert!(installed.is_path_default);
    assert_eq!(installed.version.as_deref(), Some("2.0.0"));
    assert_ne!(installed.id, id);
    assert!(fixture.apply(Fixture::request(app, next, Some(installed.id.clone()))).is_err());
    fixture.apply(Fixture::request(app, next, Some(id.clone()))).unwrap();
    assert_eq!(fs::read_to_string(external).unwrap(), script);
    assert_eq!(fixture.assert_version(app, next), id);

    let manifest = fixture.write.prefix.join("lib/node_modules").join(package).join("package.json");
    fs::write(&manifest, r#"{"name":"foreign-package","version":"2.2.0"}"#).unwrap();
    assert!(!fixture.status(app).can_update);
    assert!(fixture.apply(Fixture::request(app, "2.3.0", Some(id))).is_err());
}

fn assert_unavailable(app: AppId, version: &str) {
    let fixture = Fixture::new();
    let status = fixture.status(app);
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(fixture.apply(Fixture::request(app, version, None)).is_err());
}

#[test]
fn native_cli_agents_editor_qoder() {
    if cfg!(target_arch = "x86_64") {
        assert_unavailable(AppId::Qoder, "1.1.88");
    } else {
        npm_fixture(AppId::Qoder, "@qoder-ai/qodercli", "qoder");
    }
}

#[test]
fn native_cli_agents_editor_qwen() {
    npm_fixture(AppId::Qwen, "@qwen-code/qwen-code", "qwen");
}

#[test]
fn native_cli_agents_editor_codebuddy() {
    npm_fixture(AppId::CodeBuddy, "@tencent-ai/codebuddy-code", "codebuddy");
}

#[test]
fn native_cli_agents_editor_iflow() {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_unavailable(AppId::Iflow, "0.5.18");
    } else {
        npm_fixture(AppId::Iflow, "@iflow-ai/iflow-cli", "iflow");
    }
}

fn trae_request(id: Option<AppInstallationId>) -> AppActionPreviewRequest {
    let (action, target) = match id {
        Some(installation_id) => {
            (AppLifecycleAction::Update, AppActionTarget::Installation { installation_id })
        }
        None => (
            AppLifecycleAction::Install,
            AppActionTarget::Environment {
                environment: if cfg!(target_os = "macos") {
                    AppInstallationEnvironment::Macos
                } else {
                    AppInstallationEnvironment::Linux
                },
            },
        ),
    };
    AppActionPreviewRequest { app_id: AppId::Trae, action, target }
}

fn publish_trae_fixture(fixture: &Fixture, generation: &Path) {
    fs::write(generation.join(".shiju-owned"), b"traecli\n1").unwrap();
    let relative = generation.strip_prefix(&fixture.write.prefix).unwrap();
    symlink(
        Path::new("..").join(relative).join("bin/traecli"),
        fixture.write.prefix.join("bin/traecli"),
    )
    .unwrap();
}

#[test]
fn native_cli_agents_editor_trae() {
    let fixture = Fixture::new();
    let status = fixture.status(AppId::Trae);
    assert_eq!(status.entry.cli_command.as_deref(), Some("traecli"));
    assert!(status.can_install);
    assert!(super::super::preview(trae_request(None), &fixture.env, &fixture.write).is_ok());
    let mut wrong_host = trae_request(None);
    let other = if cfg!(target_os = "macos") {
        AppInstallationEnvironment::Linux
    } else {
        AppInstallationEnvironment::Macos
    };
    wrong_host.target = AppActionTarget::Environment { environment: other };
    assert!(super::super::preview(wrong_host, &fixture.env, &fixture.write).is_err());

    let generation = fixture.write.prefix.join(".shiju-trae/release.Fixture1");
    let binary = generation.join("state/releases/0.220.0/traex");
    fs::create_dir_all(binary.parent().unwrap()).unwrap();
    fs::create_dir(generation.join("bin")).unwrap();
    executable(&binary, "#!/bin/sh\nprintf 'traecli 0.220.0\ninstallation: public\n'\n");
    symlink(&binary, generation.join("bin/traecli")).unwrap();
    publish_trae_fixture(&fixture, &generation);
    let id = fixture.assert_version(AppId::Trae, "0.220.0");
    assert!(
        super::super::preview(trae_request(Some(id.clone())), &fixture.env, &fixture.write).is_ok()
    );
    assert!(!native_cli_status(AppId::Trae, &fixture.env, None).unwrap().can_update);

    let foreign = fixture.root.path().join("external");
    fs::create_dir(&foreign).unwrap();
    symlink(&binary, foreign.join("traecli")).unwrap();
    let status = observed_external(AppId::Trae, &fixture, foreign);
    assert_eq!(status.managed_installation, Some(id.clone()));
    assert_ne!(status.installations[0].id, id);
    assert!(fixture.apply(trae_request(Some(status.installations[0].id.clone()))).is_err());
    assert_eq!(fs::read_link(&status.installations[0].path).unwrap(), binary);
    fs::remove_file(generation.join(".shiju-owned")).unwrap();
    assert!(!fixture.status(AppId::Trae).can_update);
    assert!(fixture.apply(trae_request(Some(id))).is_err());
}

#[cfg(target_arch = "aarch64")]
#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_editor_qoder() {
    official_npm(AppId::Qoder, "1.1.88", "1.1.110");
}
#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_editor_qwen() {
    official_npm(AppId::Qwen, "0.26.7", "0.29.8");
}
#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
fn official_native_cli_agents_editor_codebuddy() {
    official_npm(AppId::CodeBuddy, "2.179.3", "2.191.0");
}
#[test]
#[ignore = "downloads official npm releases in a temporary prefix"]
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn official_native_cli_agents_editor_iflow() {
    official_npm(AppId::Iflow, "0.5.18", "0.5.19");
}

#[test]
#[ignore = "downloads the verified public TRAE installer and releases in a temporary prefix"]
fn official_native_cli_agents_editor_trae() {
    let fixture = official_npm_fixture();
    assert!(fixture.status(AppId::Trae).can_install);
    fixture.apply(trae_request(None)).expect("official public TRAE install");
    let status = fixture.status(AppId::Trae);
    let release = status.installations[0].version.as_deref().unwrap();
    let id = fixture.assert_version(AppId::Trae, release);
    let entry = fixture.write.prefix.join("bin/traecli");
    let link = fs::read_link(&entry).unwrap();
    assert!(fixture.apply(trae_request(Some(id))).is_err());
    assert_eq!(fs::read_link(entry).unwrap(), link);

    let previous = official_npm_fixture();
    let generation = previous.write.prefix.join(".shiju-trae/release.OldBuild");
    fs::create_dir_all(generation.join("home")).unwrap();
    fs::create_dir(generation.join("tmp")).unwrap();
    let installer = generation.join("installer.sh");
    assert!(
        Command::new("/usr/bin/curl")
            .args([
                "-fsSL",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "30",
                "https://trae.cn/trae-cli/install_v2.sh",
                "-o"
            ])
            .arg(&installer)
            .status()
            .unwrap()
            .success()
    );
    let mut digest = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/shasum");
        command.args(["-a", "256"]);
        command
    } else {
        Command::new("/usr/bin/sha256sum")
    };
    let digest = digest.arg(&installer).output().unwrap();
    assert!(digest.status.success());
    assert_eq!(
        String::from_utf8(digest.stdout).unwrap().split_whitespace().next(),
        Some("8cfaa9f0ef2a04d0304d57d168f5a00c08e6066432e02a354e5db93f55c9edaf")
    );
    let translated = cfg!(all(target_os = "macos", target_arch = "x86_64"))
        && Command::new("/usr/sbin/sysctl")
            .args(["-n", "sysctl.proc_translated"])
            .output()
            .is_ok_and(|output| output.status.success() && output.stdout == b"1\n");
    let mut install = if translated {
        let mut command = Command::new("/usr/bin/arch");
        command.args(["-arm64", "/bin/sh"]);
        command
    } else {
        Command::new("/bin/sh")
    };
    assert!(
        install
            .arg(&installer)
            .args(["--release", "0.220.0", "--no-auto-update"])
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", generation.join("home"))
            .env("TMPDIR", generation.join("tmp"))
            .env("TRAECLI_CHANNEL", "public")
            .env("TRAECLI_INSTALL_DIR", generation.join("bin"))
            .env("TRAECLI_STATE_DIR", generation.join("state"))
            .env("TRAECLI_INSTALL_ASSUME_YES", "1")
            .env("TRAECLI_INSTALL_MIGRATE_BREW", "0")
            .env("TRAECLI_INSTALL_KEEP_EXISTING_COMMANDS", "1")
            .env("TRAECLI_INSTALL_RG", "never")
            .stdout(Stdio::null())
            .stdin(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    publish_trae_fixture(&previous, &generation);
    let id = previous.assert_version(AppId::Trae, "0.220.0");
    previous.apply(trae_request(Some(id.clone()))).expect("official public TRAE update");
    assert_eq!(previous.assert_version(AppId::Trae, release), id);
    eprintln!("TRAE public fresh {release}; update 0.220.0 -> {release}; same-version skipped");
}
