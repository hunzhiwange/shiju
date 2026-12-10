use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[path = "local_native_cli_tests/agents_adapters.rs"]
mod agents_adapters;
#[path = "local_native_cli_tests/agents_binary.rs"]
mod agents_binary;
#[path = "local_native_cli_tests/agents_commands.rs"]
mod agents_commands;
#[path = "local_native_cli_tests/agents_editor.rs"]
mod agents_editor;
#[path = "local_native_cli_tests/agents_experimental.rs"]
mod agents_experimental;
#[path = "local_native_cli_tests/agents_vendor.rs"]
mod agents_vendor;
#[path = "local_native_cli_tests/copilot_cursor.rs"]
mod copilot_cursor;
#[path = "local_native_cli_tests/employee.rs"]
mod employee;
#[path = "local_native_cli_tests/existing_native.rs"]
mod existing_native;

fn executable(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

struct Fixture {
    root: tempfile::TempDir,
    env: LocalReadEnvironment,
    write: WriteEnvironment,
}

impl Fixture {
    fn with_npm(npm: PathBuf) -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let prefix = root.path().join("managed");
        fs::create_dir_all(prefix.join("bin")).unwrap();
        let env = LocalReadEnvironment {
            host_id: "native-cli-fixture".into(),
            home: root.path().into(),
            search_paths: vec![prefix.join("bin")],
            applications: root.path().join("Applications"),
        };
        let write = WriteEnvironment { prefix, npm };
        Self { root, env, write }
    }

    fn new() -> Self {
        let mut fixture = Self::with_npm(PathBuf::new());
        let tools = fixture.root.path().join("tools");
        fs::create_dir(&tools).unwrap();
        executable(&tools.join("node"), "#!/bin/sh\nprintf 'v24.22.3\\n'\n");
        fixture.write.npm = tools.join("npm");
        fixture.npm_fixture("printf 'echo %s\\n' \"$version\"");
        fixture
    }

    fn npm_fixture(&self, output: &str) {
        executable(
            &self.write.npm,
            &format!(
                r#"#!/bin/sh
set -eu
[ "$1 $2" = "install --global" ]
[ "$4" = "--registry=https://registry.npmjs.org" ]
[ "$5" = "--engine-strict" ]
package=${{3%@*}}
version=${{3##*@}}
case "$package" in
    @openai/codex) cli=codex ;;
    @google/gemini-cli) cli=gemini ;;
    *) exit 2 ;;
esac
dir="$npm_config_prefix/lib/node_modules/$package"
mkdir -p "$dir" "$npm_config_prefix/bin"
printf '{{"name":"%s","version":"%s","bin":{{"%s":"cli"}}}}\n' "$package" "$version" "$cli" > "$dir/package.json"
{{
printf '#!/bin/sh\n'
{output}
}} > "$dir/cli"
chmod 700 "$dir/cli"
ln -s "../lib/node_modules/$package/cli" "$npm_config_prefix/bin/$cli"
"#
            ),
        );
    }

    fn status(&self, app: AppId) -> NativeCliStatus {
        native_cli_status(app, &self.env, Some(&self.write)).unwrap()
    }

    fn request(
        app_id: AppId,
        version: &str,
        installation_id: Option<AppInstallationId>,
    ) -> AppActionPreviewRequest {
        AppActionPreviewRequest {
            app_id,
            action: if installation_id.is_some() {
                AppLifecycleAction::Update
            } else {
                AppLifecycleAction::Install
            },
            target: AppActionTarget::NativeCliVersion { version: version.into(), installation_id },
        }
    }

    fn apply(&self, request: AppActionPreviewRequest) -> Result<(), String> {
        let plan = preview(request, &self.env, &self.write)?;
        run(
            plan,
            LocalReadEnvironment {
                host_id: self.env.host_id.clone(),
                home: self.env.home.clone(),
                search_paths: self.env.search_paths.clone(),
                applications: self.env.applications.clone(),
            },
            self.write.clone(),
        )
    }

    fn assert_version(&self, app: AppId, expected: &str) -> AppInstallationId {
        let status = self.status(app);
        let inst = &status.installations[0];
        assert_eq!(inst.version.as_deref(), Some(expected));
        assert!(inst.is_path_default);
        assert_eq!(inst.runtime_status, AppInstallationRuntimeStatus::Runnable);
        assert!(status.can_update);
        assert!(!status.can_install);
        assert_eq!(status.managed_installation.as_ref(), Some(&inst.id));
        inst.id.clone()
    }
}

use vw_api_app_operations::NativeCliStatus;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_codex_installs_and_upgrades_twice() {
    let fixture = Fixture::new();
    let app = AppId::Codex;
    let status = fixture.status(app);
    assert!(status.installations.is_empty());
    assert!(status.can_install);
    let mut id = None;
    for version in ["0.99.9", "0.100.0", "1.2.3"] {
        fixture.apply(Fixture::request(app, version, id)).unwrap();
        id = Some(fixture.assert_version(app, version));
    }
    for invalid in ["1.2.3", "0.99.0", "2.0.0-beta", "https://invalid.test/pkg", "--force"] {
        assert!(fixture.apply(Fixture::request(app, invalid, id.clone())).is_err());
    }
    assert_eq!(fixture.assert_version(app, "1.2.3"), id.unwrap());
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_gemini_rejects_external_and_foreign_ownership() {
    let fixture = Fixture::new();
    let app = AppId::Gemini;
    let external = fixture.root.path().join("external");
    fs::create_dir(&external).unwrap();
    executable(&external.join("gemini"), "#!/bin/sh\necho 0.1.0\n");
    let mut full = LocalReadEnvironment {
        host_id: fixture.env.host_id.clone(),
        home: fixture.env.home.clone(),
        search_paths: vec![external.clone(), fixture.write.prefix.join("bin")],
        applications: fixture.env.applications.clone(),
    };
    let status = native_cli_status(app, &full, Some(&fixture.write)).unwrap();
    let inst = &status.installations[0];
    assert!(inst.is_path_default);
    assert!(!status.can_install);
    assert!(!status.can_update);
    assert!(fixture.apply(Fixture::request(app, "0.2.0", Some(inst.id.clone()))).is_err());

    let link = fixture.write.prefix.join("bin/gemini");
    symlink(external.join("gemini"), &link).unwrap();
    assert!(fixture.apply(Fixture::request(app, "0.2.0", None)).is_err());
    fs::remove_file(&link).unwrap();
    symlink(external.join("missing"), &link).unwrap();
    assert!(fixture.apply(Fixture::request(app, "0.2.0", None)).is_err());
    fs::remove_file(&link).unwrap();

    fixture.apply(Fixture::request(app, "0.2.0", None)).unwrap();
    let id = fixture.assert_version(app, "0.2.0");
    let status = native_cli_status(app, &full, Some(&fixture.write)).unwrap();
    assert!(status.installations[0].is_path_default);
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert!(!native_cli_status(app, &full, None).unwrap().can_update);
    full.search_paths.remove(0);
    assert!(native_cli_status(app, &full, Some(&fixture.write)).unwrap().can_update);
    let manifest = fixture.write.prefix.join("lib/node_modules/@google/gemini-cli/package.json");
    fs::write(manifest, r#"{"name":"@openai/codex","version":"0.2.0","bin":{"gemini":"cli"}}"#)
        .unwrap();
    assert!(fixture.apply(Fixture::request(app, "0.3.0", Some(id))).is_err());
    assert!(fixture.status(app).managed_installation.is_none());
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_preserves_existing_package_when_written_version_is_wrong() {
    let fixture = Fixture::new();
    let app = AppId::Gemini;
    fixture.apply(Fixture::request(app, "0.1.0", None)).unwrap();
    let id = fixture.assert_version(app, "0.1.0");
    fixture.npm_fixture("printf 'echo %s\\n' '0.1.0'");
    assert!(fixture.apply(Fixture::request(app, "0.2.0", Some(id.clone()))).is_err());
    assert_eq!(fixture.assert_version(app, "0.1.0"), id);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_restores_previous_entry_when_activation_changes_version() {
    let fixture = Fixture::new();
    let app = AppId::Gemini;
    fixture.apply(Fixture::request(app, "0.1.0", None)).unwrap();
    let id = fixture.assert_version(app, "0.1.0");
    fixture.npm_fixture(
        r#"printf 'case "$0" in */.native-cli-*/prefix/bin/*) echo %s ;; *) echo 0.1.0 ;; esac\n' "$version""#,
    );
    assert!(fixture.apply(Fixture::request(app, "0.2.0", Some(id.clone()))).is_err());
    assert_eq!(fixture.assert_version(app, "0.1.0"), id);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn native_cli_refuses_unavailable_prefix_and_symlinked_package_parents() {
    let fixture = Fixture::new();
    let app = AppId::Codex;
    let outside = fixture.root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, fixture.write.prefix.join("lib")).unwrap();
    assert!(!fixture.status(app).can_install);
    assert!(fixture.apply(Fixture::request(app, "0.88.0", None)).is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    let missing =
        WriteEnvironment { prefix: fixture.root.path().join("missing"), ..fixture.write.clone() };
    assert!(!native_cli_status(app, &fixture.env, Some(&missing)).unwrap().can_install);
    assert!(preview(Fixture::request(app, "0.88.0", None), &fixture.env, &missing).is_err());
}

fn official_npm_fixture() -> Fixture {
    let path = std::env::var_os("PATH").unwrap();
    let npm = std::env::split_paths(&path)
        .map(|dir| dir.join("npm"))
        .find(|path| path.is_absolute() && path.is_file() && path.with_file_name("node").is_file())
        .expect("approved npm and sibling Node on PATH");
    Fixture::with_npm(npm)
}

fn official_npm(app: AppId, first: &str, second: &str) {
    let fixture = official_npm_fixture();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let client =
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let releases = runtime.block_on(native_cli_releases(&client, app)).unwrap();
    assert!(releases.iter().any(|version| version == first));
    assert!(releases.iter().any(|version| version == second));
    assert!(fixture.status(app).can_install);
    fixture.apply(Fixture::request(app, first, None)).expect("official first install");
    let id = fixture.assert_version(app, first);
    assert!(
        preview(Fixture::request(app, first, Some(id.clone())), &fixture.env, &fixture.write)
            .is_err()
    );
    assert!(!native_cli_status(app, &fixture.env, None).unwrap().can_update);
    let command = fixture.status(app).entry.cli_command.unwrap();
    let outside = fixture.root.path().join("external");
    fs::create_dir(&outside).unwrap();
    symlink(fixture.write.prefix.join("bin").join(&command), outside.join(command)).unwrap();
    let external_env = LocalReadEnvironment {
        host_id: fixture.env.host_id.clone(),
        home: fixture.env.home.clone(),
        search_paths: vec![
            outside,
            fixture.write.prefix.join("bin"),
            fixture.write.npm.parent().unwrap().into(),
        ],
        applications: fixture.env.applications.clone(),
    };
    let status = native_cli_status(app, &external_env, Some(&fixture.write)).unwrap();
    let external = &status.installations[0];
    let external_id = &external.id;
    assert!(external.is_path_default);
    assert_eq!(external.version.as_deref(), Some(first));
    assert_ne!(&id, external_id);
    assert_eq!(status.managed_installation.as_ref(), Some(&id));
    assert!(
        preview(
            Fixture::request(app, second, Some(external_id.clone())),
            &fixture.env,
            &fixture.write
        )
        .is_err()
    );
    fixture
        .apply(Fixture::request(app, second, Some(id.clone())))
        .expect("official fixed version update");
    assert_eq!(fixture.assert_version(app, second), id);
}

macro_rules! official_test {
    ($test:ident, $app:ident, $first:literal, $second:literal) => {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        #[test]
        #[ignore = "downloads official packages and executes them in a temporary prefix"]
        fn $test() {
            official_npm(AppId::$app, $first, $second);
        }
    };
}

official_test!(official_native_cli_existing_npm_opencode, OpenCode, "2.5.0", "2.5.1");
official_test!(official_native_cli_existing_npm_claude, Claude, "2.1.340", "2.1.341");
official_test!(official_native_cli_existing_npm_codex, Codex, "0.174.0", "0.175.0");
official_test!(official_native_cli_existing_npm_gemini, Gemini, "0.72.1", "0.73.0");
official_test!(official_native_cli_existing_npm_grok_build, GrokBuild, "1.0.105", "1.0.106");
official_test!(official_native_cli_existing_npm_openclaw, OpenClaw, "2026.12.6", "2026.12.7");
official_test!(official_native_cli_existing_npm_pi, Pi, "1.8.0", "1.9.0");
official_test!(official_native_cli_existing_npm_kimi, Kimi, "2.9.1", "2.10.0");
