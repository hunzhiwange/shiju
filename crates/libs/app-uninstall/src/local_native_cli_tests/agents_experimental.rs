#![cfg(target_os = "macos")]

use super::*;
use app_lifecycle::native_cli::{Archive, Channel, HostPlatform, Recipe, registered};
use sha2::{Digest, Sha256};
use std::{os::unix::net::UnixListener, process::Command};
use vw_api_app_identity::AppInstallationSource;
use vw_api_app_operations::NativeCliVersionMode;

const HARN: (&str, &str) = ("0.10.202", "0.10.204");
const NOVA: (&str, &str) = ("1.1.66", "1.1.70");

fn releases(app: AppId) -> Result<Vec<String>, app_versions::latest::UnknownReason> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(native_cli_releases(&reqwest::Client::new(), app))
}

fn harn_fixture_archive(root: &Path, release: &Archive, notices: &[&str]) -> (Archive, PathBuf) {
    let source = root.join(release.version);
    fs::create_dir(&source).unwrap();
    let member = source.join(release.member);
    executable(
        &member,
        &format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 2\necho 'harn {}'\n", release.version),
    );
    for notice in notices {
        fs::write(source.join(notice), notice).unwrap();
    }
    let archive = root.join(format!("harn-{}.tar.xz", release.version));
    assert!(
        Command::new("/usr/bin/tar")
            .current_dir(source)
            .arg("-cJf")
            .arg(&archive)
            .arg(release.member)
            .args(notices)
            .status()
            .unwrap()
            .success()
    );
    (
        Archive {
            sha256: Sha256::digest(fs::read(&archive).unwrap()).into(),
            executable_sha256: Sha256::digest(fs::read(member).unwrap()).into(),
            ..*release
        },
        archive,
    )
}

#[test]
fn native_cli_agents_experimental_harn() {
    let mut fixture = Fixture::new();
    let status = fixture.status(AppId::Harn);
    assert_eq!(status.entry.cli_command.as_deref(), Some("harn"));
    assert_eq!(status.version_mode, NativeCliVersionMode::FixedRelease);
    assert_eq!(releases(AppId::Harn).unwrap(), [HARN.1, HARN.0]);
    assert!(status.can_install);
    assert!(!native_cli_status(AppId::Harn, &fixture.env, None).unwrap().can_install);
    let request = Fixture::request(AppId::Harn, HARN.0, None);
    assert!(preview(request.clone(), &fixture.env, &fixture.write).is_ok());
    assert!(
        preview(Fixture::request(AppId::Harn, "0.10.201", None), &fixture.env, &fixture.write)
            .is_err()
    );

    let worker = fixture.root.path().join("acp-worker");
    let socket = fixture.root.path().join("socket");
    fs::create_dir(&worker).unwrap();
    fs::create_dir(&socket).unwrap();
    fs::write(worker.join("shiju_stdio.py"), "").unwrap();
    executable(&worker.join("harn"), "#!/bin/sh\necho 'harn 0.10.201'\n");
    let _socket = UnixListener::bind(socket.join("harn")).unwrap();
    fixture.env.search_paths.extend([worker, socket]);
    assert!(fixture.status(AppId::Harn).installations.is_empty());
    fixture.env.search_paths.truncate(1);

    let recipe = registered(AppId::Harn, HostPlatform::current().unwrap()).unwrap();
    let Channel::ArchiveWithNotices { releases, notices } = recipe.channel else {
        panic!("Harn recipe must retain the official notices");
    };
    assert!(releases.iter().all(|release| {
        release.url.starts_with("https://github.com/burin-labs/harn/releases/download/")
    }));
    let (old, old_path) = harn_fixture_archive(fixture.root.path(), &releases[1], notices);
    let (new, new_path) = harn_fixture_archive(fixture.root.path(), &releases[0], notices);
    let reviewed = Box::leak(Box::new([new, old]));
    let recipe =
        Recipe { channel: Channel::ArchiveWithNotices { releases: reviewed, notices }, ..*recipe };
    let [new, old] = &*reviewed;
    let observe =
        |env| read::read_native_cli(&status.entry, env, &[], false).unwrap().installations;
    let apply = |archive, path, request, env| {
        super::super::native_cli::apply_archive_fixture(
            &recipe,
            archive,
            path,
            request,
            &fixture.write,
            observe(env),
        )
    };
    assert!(apply(old, &new_path, &request, &fixture.env).is_err());
    apply(old, &old_path, &request, &fixture.env).unwrap();
    let managed = &observe(&fixture.env)[0];
    assert_eq!(managed.version.as_deref(), Some(HARN.0));
    let old_root = Path::new(managed.real_path.as_deref().unwrap()).parent().unwrap();
    for notice in notices {
        assert_eq!(fs::read_to_string(old_root.join("licenses").join(notice)).unwrap(), *notice);
    }
    let outside = fixture.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let external = outside.join("harn");
    fs::copy(&managed.path, &external).unwrap();
    let mut external_env =
        LocalReadEnvironment { search_paths: vec![outside], ..copy_env(&fixture.env) };
    external_env.search_paths.extend(fixture.env.search_paths.clone());
    let installations = observe(&external_env);
    assert!(installations[0].is_path_default);
    let external_id = installations[0].id.clone();
    let update = Fixture::request(AppId::Harn, HARN.1, Some(managed.id.clone()));
    let other_host =
        LocalReadEnvironment { host_id: "different-host".into(), ..copy_env(&fixture.env) };
    assert!(apply(new, &new_path, &update, &other_host).is_err());
    let external_update = Fixture::request(AppId::Harn, HARN.1, Some(external_id));
    assert!(apply(new, &new_path, &external_update, &external_env).is_err());
    executable(&external.with_file_name("codex"), "#!/bin/sh\necho 'codex 1.2.3'\n");
    let codex = native_cli_status(AppId::Codex, &external_env, None).unwrap();
    let wrong_app = Fixture::request(AppId::Harn, HARN.1, Some(codex.installations[0].id.clone()));
    assert!(apply(new, &new_path, &wrong_app, &external_env).is_err());
    apply(new, &new_path, &update, &external_env).unwrap();
    let installations = observe(&external_env);
    assert_eq!(installations[0].version.as_deref(), Some(HARN.0));
    assert_eq!(installations[1].version.as_deref(), Some(HARN.1));
    assert_eq!(installations[1].id, managed.id);
}

fn copy_env(env: &LocalReadEnvironment) -> LocalReadEnvironment {
    LocalReadEnvironment {
        host_id: env.host_id.clone(),
        home: env.home.clone(),
        search_paths: env.search_paths.clone(),
        applications: env.applications.clone(),
    }
}

#[test]
fn native_cli_agents_experimental_nova() {
    let fixture = Fixture::new();
    let status = fixture.status(AppId::Nova);
    assert_eq!(status.entry.cli_command.as_deref(), Some("nova"));
    assert_eq!(status.version_mode, NativeCliVersionMode::Selectable);
    assert!(status.can_install);
    for platform in [HostPlatform::LinuxArm64, HostPlatform::LinuxX64] {
        let recipe = registered(AppId::Nova, platform).unwrap();
        assert_eq!(recipe.executable, "nova");
        assert!(recipe.channel.archives().unwrap().is_empty());
    }
    assert!(!native_cli_status(AppId::Nova, &fixture.env, None).unwrap().can_install);
    let request = Fixture::request(AppId::Nova, NOVA.0, None);
    assert!(preview(request.clone(), &fixture.env, &fixture.write).is_ok());
    assert!(
        preview(
            Fixture::request(AppId::Nova, "https://example.com/nova.tgz", None),
            &fixture.env,
            &fixture.write
        )
        .is_err()
    );
    executable(
        &fixture.write.npm,
        r#"#!/bin/sh
set -eu
[ "$1 $2" = 'install --global' ]
[ "${3%@*}" = '@compass-ai/nova' ]
[ "$4" = '--registry=https://registry.npmjs.org' ]
[ "$5" = '--engine-strict' ]
[ "$7" = '--ignore-scripts=true' ]
version=${3##*@}
dir="$npm_config_prefix/lib/node_modules/@compass-ai/nova"
mkdir -p "$dir/scripts" "$dir/node_modules/dependency" "$npm_config_prefix/bin"
printf '{"name":"@compass-ai/nova","version":"%s","bin":{"nova":"scripts/bin-wrapper.mjs"}}\n' "$version" > "$dir/package.json"
printf '%s\n' "$version" > "$dir/node_modules/dependency/release"
cat > "$dir/scripts/bin-wrapper.mjs" <<'EOF'
#!/bin/sh
set -eu
[ "$1" = '--version' ]
bin=$(/usr/bin/readlink -f "$0")
/bin/cat "${bin%/scripts/*}/node_modules/dependency/release"
EOF
chmod 700 "$dir/scripts/bin-wrapper.mjs"
ln -s '../lib/node_modules/@compass-ai/nova/scripts/bin-wrapper.mjs' "$npm_config_prefix/bin/nova"
"#,
    );
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    let foreign = outside.join("nova");
    let mock_openstack = "#!/bin/sh\necho '11.0.0'\n";
    executable(&foreign, mock_openstack);
    let mut external_env = copy_env(&fixture.env);
    external_env.search_paths.insert(0, outside.clone());
    let outside_status =
        native_cli_status(AppId::Nova, &external_env, Some(&fixture.write)).unwrap();
    assert!(outside_status.installations.is_empty());
    assert!(outside_status.can_install);
    fixture.apply(request).unwrap();
    let id = fixture.assert_version(AppId::Nova, NOVA.0);
    let update = Fixture::request(AppId::Nova, NOVA.1, Some(id.clone()));
    let other_host =
        LocalReadEnvironment { host_id: "different-host".into(), ..copy_env(&fixture.env) };
    assert!(preview(update.clone(), &other_host, &fixture.write).is_err());
    assert!(fixture.apply(Fixture::request(AppId::Nova, NOVA.0, Some(id.clone()))).is_err());

    executable(&outside.join("harn"), "#!/bin/sh\necho 'harn 0.10.202'\n");
    let harn = native_cli_status(AppId::Harn, &external_env, None).unwrap();
    assert!(
        fixture
            .apply(Fixture::request(AppId::Nova, NOVA.1, Some(harn.installations[0].id.clone())))
            .is_err()
    );
    assert!(!native_cli_status(AppId::Nova, &fixture.env, None).unwrap().can_update);
    fixture.apply(update).unwrap();
    assert_eq!(fixture.assert_version(AppId::Nova, NOVA.1), id);
    assert_eq!(fs::read_to_string(&foreign).unwrap(), mock_openstack);

    let package = fixture.write.prefix.join("lib/node_modules/@compass-ai/nova");
    fs::create_dir(package.join("dist")).unwrap();
    fs::write(package.join("dist/shiju-session-model.mjs"), "").unwrap();
    assert!(fixture.status(AppId::Nova).installations.is_empty());
    assert!(fixture.apply(Fixture::request(AppId::Nova, "1.1.71", Some(id))).is_err());
    assert_eq!(fs::read_to_string(foreign).unwrap(), mock_openstack);
}

fn harn_managed(fixture: &Fixture, version: &str) -> AppInstallationId {
    let status = fixture.status(AppId::Harn);
    let inst = &status.installations[0];
    assert_eq!(status.managed_installation.as_ref(), Some(&inst.id));
    assert_eq!(inst.version.as_deref(), Some(version));
    assert_eq!(inst.source, AppInstallationSource::Native);
    assert_eq!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable);
    let entry = fixture.write.prefix.join("bin/harn");
    let real = entry.canonicalize().unwrap();
    assert_eq!(Path::new(&inst.path), entry);
    assert_eq!(inst.real_path.as_deref().map(Path::new), Some(real.as_path()));
    assert_eq!(real.parent().unwrap().parent(), Some(fixture.write.prefix.as_path()));
    for name in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.txt"] {
        assert!(
            fs::metadata(real.parent().unwrap().join("licenses").join(name)).unwrap().len() > 0
        );
    }
    inst.id.clone()
}

#[test]
#[ignore = "downloads the signed-off Harn release archives into an isolated prefix"]
fn official_native_cli_agents_experimental_harn() {
    let fixture = Fixture::new();
    assert_eq!(releases(AppId::Harn).unwrap(), [HARN.1, HARN.0]);
    assert!(fixture.status(AppId::Harn).can_install);
    fixture.apply(Fixture::request(AppId::Harn, HARN.0, None)).expect("official Harn install");
    let id = harn_managed(&fixture, HARN.0);
    assert!(fixture.status(AppId::Harn).can_update);
    assert!(!native_cli_status(AppId::Harn, &fixture.env, None).unwrap().can_update);
    assert!(fixture.apply(Fixture::request(AppId::Harn, HARN.0, Some(id.clone()))).is_err());
    fixture
        .apply(Fixture::request(AppId::Harn, HARN.1, Some(id.clone())))
        .expect("official Harn upgrade");
    assert_eq!(harn_managed(&fixture, HARN.1), id);
    assert!(!fixture.status(AppId::Harn).can_update);
}

#[test]
#[ignore = "downloads the official Compass Nova packages into an isolated prefix"]
fn official_native_cli_agents_experimental_nova() {
    let fixture = official_npm_fixture();
    let releases = releases(AppId::Nova).unwrap();
    assert!(releases.iter().any(|version| version == NOVA.0));
    assert!(releases.iter().any(|version| version == NOVA.1));
    assert!(fixture.status(AppId::Nova).can_install);
    fixture.apply(Fixture::request(AppId::Nova, NOVA.0, None)).expect("official Nova install");
    let id = fixture.assert_version(AppId::Nova, NOVA.0);
    let entry = fixture.write.prefix.join("bin/nova");
    let package = fixture.write.prefix.join("lib/node_modules/@compass-ai/nova");
    assert_eq!(entry.canonicalize().unwrap(), package.join("scripts/bin-wrapper.mjs"));
    assert!(package.join("node_modules/semver/package.json").is_file());
    assert!(fixture.apply(Fixture::request(AppId::Nova, NOVA.0, Some(id.clone()))).is_err());
    assert!(!native_cli_status(AppId::Nova, &fixture.env, None).unwrap().can_update);

    let outside = fixture.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let external = outside.join("nova");
    symlink(&entry, &external).unwrap();
    let mut external_env = copy_env(&fixture.env);
    external_env.search_paths.insert(0, outside);
    external_env.search_paths.push(fixture.write.npm.parent().unwrap().into());
    let status = native_cli_status(AppId::Nova, &external_env, Some(&fixture.write)).unwrap();
    let inst = &status.installations[0];
    assert!(inst.is_path_default);
    assert_eq!(inst.version.as_deref(), Some(NOVA.0));
    assert_ne!(inst.id, id);
    assert!(fixture.apply(Fixture::request(AppId::Nova, NOVA.1, Some(inst.id.clone()))).is_err());

    fixture
        .apply(Fixture::request(AppId::Nova, NOVA.1, Some(id.clone())))
        .expect("official Nova upgrade");
    assert_eq!(fixture.assert_version(AppId::Nova, NOVA.1), id);
    assert!(package.join("node_modules/semver/package.json").is_file());
    assert_eq!(fs::read_link(external).unwrap(), entry);
}
