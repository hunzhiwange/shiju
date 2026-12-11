use super::{Channel, HostPlatform, ManagedCommand, Official, Recipe};
use app_versions::latest::NpmReleaseSource;
use std::{
    fs,
    path::{Path, PathBuf},
};
use vw_api_app_identity::{AppId, AppInstallationSource};

const UNIX_HOSTS: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];

const fn npm(app: AppId, executable: &'static str, package: &'static str) -> Recipe {
    Recipe {
        app,
        executable,
        platforms: super::NPM_HOSTS,
        channel: Channel::Npm {
            source: NpmReleaseSource { package, minimum_major: 0 },
            allowed_scripts: None,
        },
    }
}

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        // Intel macOS needs sysctl on the probe PATH. Linux x64's npm build
        // exceeded the status probe deadline in the available test host.
        platforms: &[
            HostPlatform::MacosArm64,
            HostPlatform::LinuxArm64,
            HostPlatform::WindowsX64,
            HostPlatform::WindowsArm64,
        ],
        ..npm(AppId::Qoder, "qoder", "@qoder-ai/qodercli")
    },
    npm(AppId::Qwen, "qwen", "@qwen-code/qwen-code"),
    npm(AppId::CodeBuddy, "codebuddy", "@tencent-ai/codebuddy-code"),
    Recipe {
        // Linux x64's CLI exceeded the status probe deadline in acceptance.
        platforms: &[
            HostPlatform::MacosArm64,
            HostPlatform::MacosX64,
            HostPlatform::LinuxArm64,
            HostPlatform::WindowsX64,
            HostPlatform::WindowsArm64,
        ],
        ..npm(AppId::Iflow, "iflow", "@iflow-ai/iflow-cli")
    },
    Recipe {
        app: AppId::Trae,
        executable: "traecli",
        platforms: UNIX_HOSTS,
        channel: Channel::Official(Official {
            validate: trae_validate,
            prepare_home: trae_prepare_home,
            source: AppInstallationSource::Native,
            install: trae_install,
            update: Some(trae_update),
            owns: trae_owns,
            record: trae_record,
        }),
    },
];

const TRAE_ROOT: &str = ".shiju-trae";
const TRAE_INSTALLER_URL: &str = "https://trae.cn/trae-cli/install_v2.sh";
const TRAE_INSTALLER_SHA256: &str =
    "8cfaa9f0ef2a04d0304d57d168f5a00c08e6066432e02a354e5db93f55c9edaf";

fn trae_validate(prefix: &Path) -> Result<(), String> {
    let home = prefix.join(TRAE_ROOT);
    match home.symlink_metadata() {
        Ok(metadata)
            if metadata.is_dir() && home.canonicalize().is_ok_and(|actual| actual == home) =>
        {
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("invalid TRAE managed directory".into()),
    }
}

fn trae_prepare_home(prefix: &Path) -> Result<PathBuf, String> {
    trae_validate(prefix)?;
    let home = prefix.join(TRAE_ROOT);
    match fs::create_dir(&home) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => trae_validate(prefix)?,
        Err(_) => return Err("TRAE managed directory unavailable".into()),
    }
    Ok(home)
}

fn trae_owns(prefix: &Path, entry: &Path) -> bool {
    if trae_validate(prefix).is_err() || entry != prefix.join("bin/traecli") {
        return false;
    }
    let Some(generation) = fs::read_link(entry).ok().and_then(|path| {
        let generation = path.strip_prefix("../.shiju-trae").ok()?.parent()?.parent()?;
        let name = generation.to_str()?.strip_prefix("release.")?;
        if name.len() != 8 || !name.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return None;
        }
        (path == Path::new("../.shiju-trae").join(generation).join("bin/traecli"))
            .then(|| prefix.join(TRAE_ROOT).join(generation))
    }) else {
        return false;
    };
    let marker = generation.join(".shiju-owned");
    let releases = generation.join("state/releases");
    marker.symlink_metadata().is_ok_and(|metadata| metadata.is_file() && metadata.len() == 9)
        && fs::read(&marker).is_ok_and(|marker| marker == b"traecli\n1")
        && releases.canonicalize().is_ok_and(|actual| actual == releases)
        && entry.canonicalize().is_ok_and(|real| {
            real.file_name().is_some_and(|name| name == "traex")
                && real.parent().and_then(Path::parent) == Some(releases.as_path())
        })
}

fn trae_record(prefix: &Path, entry: &Path) -> Result<(), String> {
    trae_owns(prefix, entry)
        .then_some(())
        .ok_or_else(|| "TRAE installation was not published".into())
}

fn trae_install(prefix: &Path) -> Result<ManagedCommand, String> {
    trae_command(prefix, false)
}

fn trae_update(prefix: &Path, entry: &Path) -> Result<ManagedCommand, String> {
    trae_record(prefix, entry)?;
    trae_command(prefix, true)
}

fn trae_command(prefix: &Path, updating: bool) -> Result<ManagedCommand, String> {
    trae_validate(prefix)?;
    let entry = prefix.join("bin/traecli");
    Ok(ManagedCommand {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            TRAE_INSTALL.into(),
            "trae-install".into(),
            entry.to_str().ok_or("invalid TRAE installation path")?.into(),
            if updating { "update" } else { "install" }.into(),
            TRAE_INSTALLER_URL.into(),
            TRAE_INSTALLER_SHA256.into(),
        ],
        env: Vec::new(),
    })
}

// The official script installs a CLI and its matching sidecar. Run it in a fresh
// generation so download, cancellation and vendor installation failures leave the
// existing entry intact. Open the current entry only for the version readback.
const TRAE_INSTALL: &str = r#"
set -eu
umask 077
entry=$1
operation=$2
installer_url=$3
installer_sha=$4
previous=
manifest_url='https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/v2/public/stable/latest.json'
manifest=$(/usr/bin/curl -fsS --proto '=https' --max-time 30 "$manifest_url")
install_release() { /bin/sh "$@"; }
case "$(/usr/bin/uname -s)" in
    Darwin)
        field() { printf '%s' "$manifest" | /usr/bin/plutil -extract "$1" raw -o - -; }
        checksum() { /usr/bin/shasum -a 256 "$1"; }
        publish_update() { /bin/mv -h "$1" "$2"; }
        # The vendor selects the physical host's build under Rosetta. Run its
        # Python and other system helpers on that same architecture.
        if [ "$(/usr/sbin/sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
            install_release() { /usr/bin/arch -arm64 /bin/sh "$@"; }
        fi
        ;;
    Linux)
        field() {
            printf '%s' "$manifest" | node -e '
                const data = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
                const value = data[process.argv[1]];
                if (typeof value !== "string") process.exit(1);
                process.stdout.write(value);
            ' "$1"
        }
        checksum() { /usr/bin/sha256sum "$1"; }
        publish_update() { /bin/mv -T "$1" "$2"; }
        ;;
    *) exit 1 ;;
esac
[ "$(field product)" = traecli ]
[ "$(field distribution)" = public ]
release=$(field version)
printf '%s\n' "$release" | /usr/bin/grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
if [ "$operation" = update ]; then
    previous_link=$(readlink "$entry")
    previous=$("$entry" --version | /usr/bin/sed -n '1s/^traecli //p')
    [ -n "$previous" ]
    /usr/bin/awk -v old="$previous" -v new="$release" 'BEGIN {
        if (split(old, a, ".") != 3 || split(new, b, ".") != 3) exit 1
        for (i=1; i<=3; i++) {
            if (a[i]+0 < b[i]+0) exit 0
            if (a[i]+0 > b[i]+0) exit 1
        }
        exit 1
    }' </dev/null
fi
generation=$(mktemp -d "$HOME/release.XXXXXXXX")
trap 'if [ "$(readlink "$entry" || :)" != "${link:-}" ] || [ -z "${link:-}" ]; then rm -rf "$generation"; fi' EXIT
installer="$generation/installer.sh"
/usr/bin/curl -fsSL --proto '=https' --proto-redir '=https' \
    --max-time 30 "$installer_url" -o "$installer"
actual=$(checksum "$installer" | awk '{print $1}')
[ "$actual" = "$installer_sha" ]
mkdir "$generation/home" "$generation/tmp"
HOME="$generation/home" TMPDIR="$generation/tmp" PATH=/usr/bin:/bin \
    TRAECLI_CHANNEL=public TRAECLI_INSTALL_DIR="$generation/bin" \
    TRAECLI_STATE_DIR="$generation/state" TRAECLI_INSTALL_ASSUME_YES=1 \
    TRAECLI_INSTALL_MIGRATE_BREW=0 TRAECLI_INSTALL_KEEP_EXISTING_COMMANDS=1 \
    install_release "$installer" --release "$release" --no-auto-update
rm "$installer"
next=$("$generation/bin/traecli" --version | /usr/bin/sed -n '1p')
[ "$next" = "traecli $release" ]
printf 'traecli\n1' > "$generation/.shiju-owned"
link="../.shiju-trae/${generation##*/}/bin/traecli"
if [ "$operation" = update ]; then
    [ "$(readlink "$entry")" = "$previous_link" ]
    ln -s "$link" "$generation/entry"
    publish_update "$generation/entry" "$entry"
else
    ln -s "$link" "$entry"
fi
"#;
