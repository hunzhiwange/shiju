//! Official installers for the standalone Antigravity, Oh My Pi and Hermes CLIs.
use super::{Channel, HostPlatform, ManagedCommand, Recipe};
use crate::{native_hermes_agy, native_kimi_omp};
use std::path::Path;
use vw_api_app_identity::AppId;

const POSIX: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];

pub const HERMES_CHECKOUT: &str = "checkout";

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub fn running_under_rosetta() -> bool {
    std::process::Command::new("/usr/sbin/sysctl")
        .args(["-in", "sysctl.proc_translated"])
        .output()
        .is_ok_and(|output| output.status.success() && output.stdout == b"1\n")
}

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        app: AppId::Agy,
        executable: "agy",
        platforms: POSIX,
        channel: Channel::ExistingNative { releases: &[] },
    },
    Recipe {
        app: AppId::Omp,
        executable: "omp",
        platforms: POSIX,
        channel: Channel::ExistingNative { releases: &["19.4.11"] },
    },
    Recipe {
        app: AppId::Hermes,
        executable: "hermes",
        platforms: POSIX,
        channel: Channel::ExistingNative { releases: &[] },
    },
];

pub fn install(app: AppId, home: &Path, version: Option<&str>) -> Result<ManagedCommand, String> {
    let bin = home.join("bin");
    let (command, env) = match app {
        AppId::Agy => (native_hermes_agy::agy_managed_install(&bin), vec![]),
        AppId::Omp => (
            native_kimi_omp::omp_managed_install(version),
            vec![("PI_INSTALL_DIR".into(), path_text(&bin)?)],
        ),
        AppId::Hermes => {
            let checkout = home.join(HERMES_CHECKOUT);
            let data = home.join("data");
            let command = native_hermes_agy::hermes_managed_install(path_text(&checkout)?);
            let env = vec![
                ("HERMES_HOME".into(), path_text(&data)?),
                ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
                ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
                ("GIT_TERMINAL_PROMPT".into(), "0".into()),
                ("CI".into(), "1".into()),
            ];
            (command, env)
        }
        _ => return Err("unsupported existing native CLI installer".into()),
    };
    Ok(ManagedCommand { program: Path::new("/bin").join(command.program), args: command.args, env })
}

fn path_text(path: &Path) -> Result<String, String> {
    path.to_str().map(str::to_owned).ok_or_else(|| "invalid installer path".into())
}
