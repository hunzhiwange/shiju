#![cfg(all(
    any(target_os = "macos", target_os = "linux"),
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use super::*;
use app_lifecycle::native_cli::{Archive, Channel, HostPlatform, Recipe, npm_source, registered};
use sha2::{Digest, Sha256};
use std::process::Command;
use vw_api_app_operations::NativeCliVersionMode;

fn observed_external(
    fixture: &mut Fixture,
    app: AppId,
    command: &str,
    emits_version: bool,
) -> (PathBuf, AppInstallationId) {
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let entry = outside.join(command);
    let script = if emits_version {
        "#!/bin/sh\n[ \"$1\" = --version ] && echo 0.1.0\n"
    } else {
        "#!/bin/sh\n[ \"$1\" = --version ]\n"
    };
    executable(&entry, script);
    fixture.env.search_paths.insert(0, outside);
    let status = fixture.status(app);
    let installation = &status.installations[0];
    assert_eq!(installation.app_id, app);
    assert_eq!(Path::new(&installation.path), entry);
    assert_eq!(installation.real_path.as_deref().map(Path::new), Some(entry.as_path()));
    assert_eq!(installation.version.as_deref(), emits_version.then_some("0.1.0"));
    assert!(installation.is_path_default);
    assert!(!status.can_install);
    assert_ne!(status.managed_installation.as_ref(), Some(&installation.id));
    (entry, installation.id.clone())
}

fn check_npm(app: AppId, unrelated: AppId, command: &str, package: &str, old: &str, new: &str) {
    let mut fixture = Fixture::new();
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert_eq!(status.version_mode, NativeCliVersionMode::Selectable);
    assert!(status.can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
    assert_eq!(npm_source(app, HostPlatform::current().unwrap()).unwrap().package, package);
    assert!(preview(Fixture::request(app, old, None), &fixture.env, &fixture.write).is_ok());

    let entry_script = if app == AppId::GlmAgent {
        r#"printf '#!/bin/sh\n[ "$#" = 0 ] && read -r request && echo %s\n' "'{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":1,\"agentInfo\":{\"name\":\"glm-acp-agent\",\"version\":\"$version\"}}}'""#
    } else {
        r#"printf '#!/bin/sh\n[ "$1" = --version ] && echo "%s"\n' "$version""#
    };
    executable(
        &fixture.write.npm,
        &format!(
            r#"#!/bin/sh
set -eu
[ "$1 $2" = "install --global" ]
[ "${{3%@*}}" = "{package}" ]
[ "$4 $5 $6 $7" = "--registry=https://registry.npmjs.org --engine-strict --include=optional --ignore-scripts=true" ]
version=${{3##*@}}
prefix=$npm_config_prefix
dir="$prefix/lib/node_modules/{package}"
mkdir -p "$dir/dist" "$prefix/bin"
printf '{{"name":"{package}","version":"%s","bin":{{"{command}":"./dist/cli"}}}}\n' "$version" > "$dir/package.json"
{entry_script} > "$dir/dist/cli"
chmod 700 "$dir/dist/cli"
ln -s "../lib/node_modules/{package}/dist/cli" "$prefix/bin/{command}"
"#
        ),
    );
    fixture.apply(Fixture::request(app, old, None)).unwrap();
    let id = fixture.assert_version(app, old);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    assert!(fixture.apply(Fixture::request(app, old, Some(id.clone()))).is_err());
    assert!(fixture.apply(Fixture::request(unrelated, new, Some(id.clone()))).is_err());

    let (outside, outside_id) =
        observed_external(&mut fixture, app, command, app != AppId::GlmAgent);
    fixture.env.search_paths.remove(0);
    let original = fs::read(&outside).unwrap();
    assert!(fixture.apply(Fixture::request(app, new, Some(outside_id))).is_err());
    let other_host = LocalReadEnvironment {
        host_id: "other-host".into(),
        home: fixture.env.home.clone(),
        search_paths: fixture.env.search_paths.clone(),
        applications: fixture.env.applications.clone(),
    };
    assert!(
        preview(Fixture::request(app, new, Some(id.clone())), &other_host, &fixture.write).is_err()
    );
    fixture.apply(Fixture::request(app, new, Some(id.clone()))).unwrap();
    assert_eq!(fs::read(outside).unwrap(), original);
    assert_eq!(fixture.assert_version(app, new), id);

    let manifest = fixture.write.prefix.join("lib/node_modules").join(package).join("package.json");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, original.replace(package, "foreign-package")).unwrap();
    assert!(fixture.status(app).managed_installation.is_none());
    assert!(!fixture.status(app).can_update);
    assert!(fixture.apply(Fixture::request(app, "9.9.9", Some(id))).is_err());
}

fn check_read_only(app: AppId, command: &str, version: &str, emits_version: bool) {
    let mut fixture = Fixture::new();
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert_eq!(status.version_mode, NativeCliVersionMode::Unavailable);
    assert!(!status.can_install);
    assert!(preview(Fixture::request(app, version, None), &fixture.env, &fixture.write).is_err());

    let (outside, id) = observed_external(&mut fixture, app, command, emits_version);
    let original = fs::read(&outside).unwrap();
    assert!(!fixture.status(app).can_update);
    fixture.env.search_paths.remove(0);
    assert!(fixture.apply(Fixture::request(app, version, Some(id))).is_err());
    assert_eq!(fs::read(outside).unwrap(), original);
}

fn fixture_archive(root: &Path, official: &Archive) -> (Archive, PathBuf) {
    let staging = root.join(official.version);
    fs::create_dir(&staging).unwrap();
    let member = staging.join(official.member);
    let script = if official.member == "corust-agent-acp" {
        format!(
            r#"#!/bin/sh
# {}
[ "$#" = 0 ] && read -r request || exit 1
# A server may stop its writer when stdin closes. Require a reply before EOF.
(
    sleep 0.05
    touch replied
    echo '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":1,"agentInfo":{{"name":"corust-acp","version":"0.1.0"}}}}}}'
) &
if read -r extra || [ ! -f replied ]; then exit 1; fi
wait
"#,
            official.version
        )
    } else {
        format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'aionrs {}'\n", official.version)
    };
    executable(&member, &script);
    let asset = root.join(format!("{}.tar.gz", official.version));
    assert!(
        Command::new("/usr/bin/tar")
            .current_dir(&staging)
            .arg("-czf")
            .arg(&asset)
            .arg(official.member)
            .status()
            .unwrap()
            .success()
    );
    let archive = Archive {
        version: official.version,
        url: official.url,
        sha256: Sha256::digest(fs::read(&asset).unwrap()).into(),
        executable_sha256: Sha256::digest(fs::read(member).unwrap()).into(),
        member: official.member,
    };
    (archive, asset)
}

fn fixture_read_only(app: AppId) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let libc = Command::new("getconf").arg("GNU_LIBC_VERSION").output().unwrap();
    let version = String::from_utf8(libc.stdout).unwrap();
    cfg!(target_arch = "aarch64") && app == AppId::CorustAgent
        || !version
            .trim()
            .strip_prefix("glibc 2.")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|minor| minor >= 39)
}

#[test]
fn native_cli_agents_adapters_aionrs() {
    let app = AppId::Aionrs;
    let command = "aionrs";
    if fixture_read_only(app) {
        check_read_only(app, command, "0.2.10", true);
        return;
    }
    let fixture = Fixture::new();
    executable(&fixture.write.prefix.join("bin/aionrs-acp"), "#!/bin/sh\necho 0.2.11\n");
    let status = fixture.status(app);
    assert_eq!(status.entry.cli_command.as_deref(), Some(command));
    assert!(status.installations.is_empty());
    assert!(status.can_install);
    assert_eq!(status.version_mode, NativeCliVersionMode::FixedRelease);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
    assert!(preview(Fixture::request(app, "0.2.0", None), &fixture.env, &fixture.write).is_ok());
    assert!(preview(Fixture::request(app, "0.2.11", None), &fixture.env, &fixture.write).is_err());

    check_archive(fixture, app, command, "0.2.0", "0.2.10", "iOfficeAI/aionrs");
}

fn check_archive(
    mut fixture: Fixture,
    app: AppId,
    command: &str,
    first: &str,
    second: &str,
    repo: &str,
) {
    let recipe = registered(app, HostPlatform::current().unwrap()).unwrap();
    let [official_new, official_old] = recipe.channel.archives().unwrap() else {
        panic!("expected two reviewed upstream binaries");
    };
    assert_eq!((official_old.version, official_new.version), (first, second));
    for release in [official_old, official_new] {
        assert_eq!(release.member, command);
        assert!(release.url.starts_with(&format!("https://github.com/{repo}/releases/download/")));
    }
    let (old, old_asset) = fixture_archive(fixture.root.path(), official_old);
    let (new, new_asset) = fixture_archive(fixture.root.path(), official_new);
    let archives = Box::leak(Box::new([new, old]));
    let rule = Recipe {
        app,
        executable: recipe.executable,
        platforms: recipe.platforms,
        channel: Channel::Archive(archives),
    };
    let [new, old] = &*archives;
    let install = Fixture::request(app, old.version, None);
    let observed = || {
        let entry = fixture.status(app).entry;
        if app == AppId::CorustAgent {
            app_discovery::read::read_native_cli_with_probe(
                &entry,
                &fixture.env,
                false,
                |_| true,
                |path| {
                    native_cli::probe_adapter(&rule, path, std::ffi::OsStr::new("/usr/bin:/bin"))
                },
            )
            .unwrap()
            .installations
        } else {
            fixture.status(app).installations
        }
    };
    let apply = |archive, asset, request| {
        native_cli::apply_archive_fixture(
            &rule,
            archive,
            asset,
            request,
            &fixture.write,
            observed(),
        )
    };
    assert!(apply(old, &new_asset, &install).is_err());
    assert!(fixture.status(app).installations.is_empty());
    apply(old, &old_asset, &install).unwrap();
    let before = observed().remove(0);
    assert_eq!(before.version.as_deref(), Some(old.version));
    assert!(fixture.status(app).managed_installation.is_none());
    let update = Fixture::request(app, new.version, Some(before.id.clone()));
    apply(new, &new_asset, &update).unwrap();
    let after = observed().remove(0);
    assert_eq!(after.version.as_deref(), Some(new.version));
    assert_eq!(after.id, before.id);
    assert!(apply(new, &new_asset, &update).is_err());

    let (outside, id) = observed_external(&mut fixture, app, command, app == AppId::Aionrs);
    fixture.env.search_paths.remove(0);
    let original = fs::read(&outside).unwrap();
    assert!(fixture.apply(Fixture::request(app, new.version, Some(id))).is_err());
    assert_eq!(fs::read(outside).unwrap(), original);
}

#[test]
fn native_cli_agents_adapters_corust() {
    let app = AppId::CorustAgent;
    let command = "corust-agent-acp";
    if fixture_read_only(app) {
        check_read_only(app, command, "0.6.0", false);
        return;
    }
    let fixture = Fixture::new();
    assert!(fixture.status(app).can_install);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_install);
    assert!(preview(Fixture::request(app, "0.5.1", None), &fixture.env, &fixture.write).is_ok());
    assert!(preview(Fixture::request(app, "0.1.0", None), &fixture.env, &fixture.write).is_err());
    check_archive(fixture, app, command, "0.5.1", "0.6.0", "rustingai/corust-agent-release");
}

#[test]
fn native_cli_agents_adapters_glm() {
    let fixture = Fixture::new();
    let path = fixture.write.prefix.join("bin/glm-acp-agent");
    for (id, name, version) in
        [(2, "glm-acp-agent", "1.19.0"), (1, "wrong", "1.19.0"), (1, "glm-acp-agent", "bad")]
    {
        let reply = serde_json::json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":1,"agentInfo":{"name":name,"version":version}}});
        executable(&path, &format!("#!/bin/sh\nread -r request\necho '{reply}'\n"));
        let status = fixture.status(AppId::GlmAgent);
        assert!(status.installations[0].version.is_none());
        assert!(!status.can_update);
    }
    check_npm(AppId::GlmAgent, AppId::Dirac, "glm-acp-agent", "glm-acp-agent", "1.18.0", "1.19.0");
}

#[test]
fn native_cli_agents_adapters_deepagents() {
    check_npm(
        AppId::DeepAgents,
        AppId::Dirac,
        "deepagents-acp",
        "deepagents-acp",
        "0.1.46",
        "0.1.47",
    );
}

#[test]
fn native_cli_agents_adapters_dirac() {
    check_npm(AppId::Dirac, AppId::DeepAgents, "dirac", "dirac-cli", "0.6.5", "0.6.6");
}

#[test]
#[ignore = "downloads the official AionRS binary into a temporary prefix"]
fn official_native_cli_agents_adapters_aionrs() {
    official_archive(AppId::Aionrs, "0.2.0", "0.2.10");
}

#[test]
#[cfg(not(all(target_os = "linux", target_arch = "aarch64")))]
#[ignore = "downloads original Corust binaries into a temporary prefix"]
fn official_native_cli_agents_adapters_corust() {
    official_archive(AppId::CorustAgent, "0.5.1", "0.6.0");
}

fn official_archive(app: AppId, first: &str, second: &str) {
    let fixture = official_npm_fixture();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&reqwest::Client::new(), app)).unwrap();
    assert_eq!(releases, [second, first]);
    assert!(fixture.status(app).can_install);
    fixture.apply(Fixture::request(app, first, None)).expect("official archive install");
    let id = fixture.assert_version(app, first);
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    assert!(fixture.apply(Fixture::request(app, first, Some(id.clone()))).is_err());
    let command = fixture.status(app).entry.cli_command.unwrap();
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let external = outside.join(&command);
    fs::copy(fixture.write.prefix.join("bin").join(&command), &external).unwrap();
    let external_env = LocalReadEnvironment {
        host_id: fixture.env.host_id.clone(),
        home: fixture.env.home.clone(),
        search_paths: vec![outside, fixture.write.prefix.join("bin")],
        applications: fixture.env.applications.clone(),
    };
    let external_status = || native_cli_status(app, &external_env, Some(&fixture.write)).unwrap();
    let status = external_status();
    let other = &status.installations[0];
    assert!(other.is_path_default);
    assert_eq!(other.version.as_deref(), Some(first));
    assert_ne!(other.id, id);
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert!(fixture.apply(Fixture::request(app, second, Some(other.id.clone()))).is_err());
    fixture
        .apply(Fixture::request(app, second, Some(id.clone())))
        .expect("official archive update");
    let status = external_status();
    assert_eq!(status.installations[0].version.as_deref(), Some(first));
    let installed = status.installations.iter().find(|inst| inst.id == id).unwrap();
    assert_eq!(installed.version.as_deref(), Some(second));
    assert_eq!(installed.runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert!(!status.can_update);
    assert!(fixture.apply(Fixture::request(app, second, Some(id.clone()))).is_err());
    if app == AppId::Aionrs {
        assert!(fixture.apply(Fixture::request(app, "0.2.11", Some(id))).is_err());
    }
    eprintln!("{app:?} {first} -> {second}, external preserved, same-version refused");
}

#[test]
#[ignore = "requires GLM ACP initialize version probing and downloads into a temporary prefix"]
fn official_native_cli_agents_adapters_glm() {
    official_npm(AppId::GlmAgent, "1.18.0", "1.19.0");
}

#[test]
#[ignore = "downloads official DeepAgents ACP releases into a temporary prefix"]
fn official_native_cli_agents_adapters_deepagents() {
    official_npm(AppId::DeepAgents, "0.1.46", "0.1.47");
}

#[test]
#[ignore = "downloads official Dirac releases into a temporary prefix"]
fn official_native_cli_agents_adapters_dirac() {
    official_npm(AppId::Dirac, "0.6.5", "0.6.6");
}
