use super::*;
use crate::local::native_cli::employee;
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Child, Command},
    time::Duration,
};
use vw_api_app_operations::NativeCliVersionMode;

fn status(fixture: &Fixture, host: &Path) -> NativeCliStatus {
    let entry = app_discovery::read::native_cli_entry(AppId::ShiJu).unwrap();
    employee::status(entry, &fixture.env, Ok(host.into())).unwrap()
}

fn host_fixture(fixture: &Fixture) -> PathBuf {
    let directory = fixture.env.home.join(".cargo/bin");
    fs::create_dir_all(&directory).unwrap();
    let host = directory.join("shiju");
    executable(
        &host,
        r#"#!/bin/sh
set -eu
[ -z "${SHIJU_EMPLOYEE_ACP_CREDENTIAL+x}" ]
case "$*" in
    --version) printf 'shiju 0.7.10\n' ;;
    status) [ "$HOME" = "$VIBEWINDOW_CONFIG_DIR" ]; printf 'Version:     0.9.0\n' ;;
    'employee-acp --help') printf 'Usage: shiju employee-acp --employee-id <EMPLOYEE_ID>\n' ;;
    'update --help') printf 'Usage: shiju update [OPTIONS]\n      --apply\n' ;;
    hold) exec /bin/sleep 30 ;;
    *) exit 1 ;;
esac
"#,
    );
    host
}

struct RunningHost(Child);

impl RunningHost {
    fn new(host: &Path) -> Self {
        Self(Command::new(host).env_clear().arg("hold").spawn().unwrap())
    }
}

impl Drop for RunningHost {
    fn drop(&mut self) {
        let _ = self.0.kill();
        self.0.wait().unwrap();
    }
}

#[tokio::test]
async fn native_cli_employee_resolves_authenticated_host_executable_and_release() {
    let fixture = Fixture::new();
    let host = host_fixture(&fixture);
    let mut running = RunningHost::new(&host);
    let decoy = fixture.shell_bin().join("shiju");
    executable(&decoy, "#!/bin/sh\nprintf 'shiju 99.0.0\\n'\nexit 66\n");

    let unavailable = fixture.status(AppId::ShiJu);
    assert!(unavailable.installations.is_empty());
    assert!(unavailable.registered_path.is_none());
    assert!(unavailable.registered_installation.is_none());
    assert_eq!(unavailable.manual_guidance[0].action, AppLifecycleAction::Install);
    assert!(
        unavailable.manual_guidance[0].command.as_deref().unwrap().contains("/shiju/releases/")
    );
    let observed = status(&fixture, &host);
    assert_eq!(observed.version_mode, NativeCliVersionMode::InPlace);
    assert!(observed.registered_path.is_none());
    assert!(observed.registered_installation.is_none());
    assert_eq!(observed.installations.len(), 1);
    let installation = &observed.installations[0];
    assert_eq!(installation.target_host_id, fixture.env.host_id);
    assert_eq!(Path::new(&installation.path), host);
    assert_eq!(installation.version.as_deref(), Some("0.9.0"));
    assert_eq!(installation.runtime_status, AppInstallationRuntimeStatus::Runnable);
    assert_eq!(installation.source, AppInstallationSource::Native);
    assert!(!installation.is_path_default);
    assert!(running.0.try_wait().unwrap().is_none());
    assert!(
        register_native_cli(
            AppId::ShiJu,
            &fixture.env,
            &fixture.exec,
            Some(host.to_str().unwrap()),
        )
        .is_err()
    );

    #[cfg(target_os = "macos")]
    let os = "apple-darwin";
    #[cfg(target_os = "linux")]
    let os = "unknown-linux-gnu";
    let target = format!("{}-{os}", std::env::consts::ARCH);
    let release = serde_json::json!({
        "tag_name": "v0.9.1",
        "assets": [
            { "name": format!("shiju-acp-{target}.tar.gz"), "browser_download_url": "https://example.invalid/decoy" },
            { "name": format!("shiju-{target}.tar.gz"),
              "browser_download_url": format!("https://github.com/hunzhiwange/shiju/releases/download/v0.9.1/shiju-{target}.tar.gz"),
              "digest": format!("sha256:{}", "a".repeat(64)) }
        ]
    })
    .to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/latest", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut request = [0; 4096];
        let count = socket.read(&mut request).unwrap();
        assert!(request[..count].starts_with(b"GET /latest HTTP/1.1\r\n"));
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            release.len(),
            release
        )
        .unwrap();
    });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(employee::releases(&client, &endpoint).await.unwrap(), ["0.9.1"]);
    server.join().unwrap();
}

#[test]
fn native_cli_employee_active_host_update_requires_official_confirmation() {
    let fixture = Fixture::new();
    let host = host_fixture(&fixture);
    let _running = RunningHost::new(&host);
    let before = fs::read(&host).unwrap();
    let observed = status(&fixture, &host);
    assert!(!observed.can_install && !observed.can_update);
    let installation_id = observed.installations[0].id.clone();
    let guidance = &observed.manual_guidance[0];
    assert_eq!(guidance.installation_id.as_ref(), Some(&installation_id));
    assert!(guidance.command.as_deref().unwrap().contains(host.to_str().unwrap()));
    for (action, target) in [
        (
            AppLifecycleAction::Update,
            AppActionTarget::Installation { installation_id: installation_id.clone() },
        ),
        (
            AppLifecycleAction::Uninstall,
            AppActionTarget::Installation { installation_id: installation_id.clone() },
        ),
        (
            AppLifecycleAction::Install,
            AppActionTarget::Environment { environment: observed.environment },
        ),
        (
            AppLifecycleAction::Update,
            AppActionTarget::NativeCliVersion {
                version: "99.0.0".into(),
                installation_id: Some(installation_id),
            },
        ),
    ] {
        let request = AppActionPreviewRequest { app_id: AppId::ShiJu, action, target };
        let error = preview(request, &fixture.env, &fixture.exec).unwrap_err();
        assert_eq!(error, "ShiJu CLI changes require the official host updater");
    }
    assert_eq!(fs::read(&host).unwrap(), before);
}

#[tokio::test]
#[ignore = "downloads the current official CLI to update a private copy of SHIJU_EMPLOYEE_TEST_HOST"]
async fn official_native_cli_employee_updates_only_an_isolated_host_copy() {
    let fixture = Fixture::new();
    let source = std::env::var_os("SHIJU_EMPLOYEE_TEST_HOST")
        .map(PathBuf::from)
        .expect("set SHIJU_EMPLOYEE_TEST_HOST to an older ShiJu CLI executable");
    let source = source.canonicalize().unwrap();
    let isolated = tempfile::tempdir_in(fixture.root.path()).unwrap();
    let copy = isolated.path().join("shiju");
    assert_ne!(copy, source);
    let client = reqwest::Client::new();
    let release =
        app_self_update::fetch_shiju_cli_release(&client, app_self_update::OFFICIAL_RELEASE_API)
            .await
            .unwrap()
            .expect("official platform CLI release");

    let production = fs::metadata(&source).unwrap();
    assert!(release.update_isolated_copy(&isolated, &source).await.is_err());
    let linked_root = tempfile::tempdir_in(fixture.root.path()).unwrap();
    fs::remove_dir(linked_root.path()).unwrap();
    symlink(source.parent().unwrap(), linked_root.path()).unwrap();
    assert!(release.update_isolated_copy(&linked_root, &source).await.is_err());
    fs::remove_file(linked_root.path()).unwrap();
    symlink(&source, &copy).unwrap();
    assert!(release.update_isolated_copy(&isolated, &copy).await.is_err());
    fs::remove_file(&copy).unwrap();
    fs::copy(&source, &copy).unwrap();
    let before_status = status(&fixture, &copy);
    let before = before_status.installations.first().expect("probe of the older official CLI copy");
    let before_version = before.version.as_deref().unwrap();
    let expected = release.version().to_string();
    assert!(
        app_versions::latest::select_latest(Some(before_version), Ok(expected.clone()))
            .update_available
    );
    release.update_isolated_copy(&isolated, &copy).await.unwrap();
    let after_status = status(&fixture, &copy);
    let after = after_status.installations.first().expect("probe of the updated official CLI copy");
    assert_eq!(after.id, before.id);
    assert_eq!(after.version.as_deref(), Some(expected.as_str()));
    assert_eq!(after.runtime_status, AppInstallationRuntimeStatus::Runnable);
    let untouched = fs::metadata(source).unwrap();
    assert_eq!(untouched.modified().unwrap(), production.modified().unwrap());
    assert_eq!(untouched.len(), production.len());
    eprintln!("Official isolated ShiJu CLI update: {before_version} -> {expected}");
}
