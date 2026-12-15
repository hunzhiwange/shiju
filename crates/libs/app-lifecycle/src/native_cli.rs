use app_versions::latest::{NpmReleaseSource, native_cli_npm_source};
use std::path::Path;
use vw_api_app_identity::{AppId, AppInstallationSource};

mod agents_adapters;
mod agents_binary;
mod agents_commands;
mod agents_editor;
mod agents_experimental;
mod agents_vendor;
mod copilot_cursor;
mod employee;
pub mod existing_native;

const fn digest(hex: &str) -> [u8; 32] {
    const fn nibble(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("invalid SHA-256 digest"),
        }
    }

    let hex = hex.as_bytes();
    let mut digest = [0; 32];
    assert!(hex.len() == digest.len() * 2);
    let mut index = 0;
    while index < digest.len() {
        digest[index] = (nibble(hex[2 * index]) << 4) | nibble(hex[2 * index + 1]);
        index += 1;
    }
    digest
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    MacosArm64,
    MacosX64,
    LinuxArm64,
    LinuxX64,
    WindowsArm64,
    WindowsX64,
}

impl HostPlatform {
    pub fn current() -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => Some(Self::MacosArm64),
            ("macos", "x86_64") => Some(Self::MacosX64),
            ("linux", "aarch64") => Some(Self::LinuxArm64),
            ("linux", "x86_64") => Some(Self::LinuxX64),
            ("windows", "aarch64") => Some(Self::WindowsArm64),
            ("windows", "x86_64") => Some(Self::WindowsX64),
            _ => None,
        }
    }
}

pub struct Recipe {
    pub app: AppId,
    pub executable: &'static str,
    pub platforms: &'static [HostPlatform],
    pub channel: Channel,
}

pub enum Channel {
    Npm {
        source: NpmReleaseSource,
        allowed_scripts: Option<&'static str>,
    },
    Archive(&'static [Archive]),
    ArchiveWithNotices {
        releases: &'static [Archive],
        notices: &'static [&'static str],
    },
    MacosBundle(MacosBundle),
    TarBundle(TarBundle),
    Official(Official),
    ExistingNative {
        releases: &'static [&'static str],
    },
    HostRelease,
}

impl Channel {
    pub fn archives(&self) -> Option<&'static [Archive]> {
        match self {
            Self::Archive(releases) | Self::ArchiveWithNotices { releases, .. } => Some(releases),
            Self::MacosBundle(bundle) => Some(bundle.releases),
            Self::TarBundle(bundle) => Some(bundle.releases),
            _ => None,
        }
    }
}

pub struct MacosBundle {
    pub releases: &'static [Archive],
    pub path: &'static str,
    pub signing_requirement: &'static str,
    pub launcher: &'static [u8],
}

pub struct TarBundle {
    pub releases: &'static [Archive],
    pub tree_sha256: &'static [(&'static str, [u8; 32])],
}

pub struct Archive {
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: [u8; 32],
    pub executable_sha256: [u8; 32],
    pub member: &'static str,
}

pub struct Official {
    pub validate: fn(&Path) -> Result<(), String>,
    pub prepare_home: fn(&Path) -> Result<std::path::PathBuf, String>,
    pub source: AppInstallationSource,
    pub install: fn(&Path) -> Result<ManagedCommand, String>,
    pub update: Option<fn(&Path, &Path) -> Result<ManagedCommand, String>>,
    pub owns: fn(&Path, &Path) -> bool,
    pub record: fn(&Path, &Path) -> Result<(), String>,
}

pub struct ManagedCommand {
    pub program: std::path::PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

const NPM_HOSTS: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
    HostPlatform::WindowsX64,
    HostPlatform::WindowsArm64,
];

const GROUPS: &[&[Recipe]] = &[
    copilot_cursor::RECIPES,
    agents_editor::RECIPES,
    agents_binary::RECIPES,
    agents_vendor::RECIPES,
    agents_commands::RECIPES,
    agents_adapters::RECIPES,
    agents_experimental::RECIPES,
    employee::RECIPES,
    existing_native::RECIPES,
];

pub fn registered(app: AppId, platform: HostPlatform) -> Option<&'static Recipe> {
    #[cfg(target_os = "linux")]
    if matches!(app, AppId::Aionrs | AppId::CorustAgent)
        && Some(platform) == HostPlatform::current()
        && let Some(recipe) = agents_adapters::linux_fallback(app, platform)
    {
        return Some(recipe);
    }
    GROUPS
        .iter()
        .flat_map(|group| *group)
        .find(|recipe| recipe.app == app && recipe.platforms.contains(&platform))
}

pub fn npm_source(app: AppId, platform: HostPlatform) -> Option<NpmReleaseSource> {
    if let Some(recipe) = registered(app, platform) {
        return match recipe.channel {
            Channel::Npm { source, .. } => Some(source),
            _ => None,
        };
    }
    if app == AppId::OpenCode
        || matches!(
            platform,
            HostPlatform::MacosArm64 | HostPlatform::WindowsArm64 | HostPlatform::WindowsX64
        )
    {
        native_cli_npm_source(app)
    } else {
        None
    }
}

pub fn npm_install_args(
    app: AppId,
    platform: HostPlatform,
    version: &str,
) -> Result<Vec<String>, &'static str> {
    if let Some(recipe) = registered(app, platform) {
        if let Channel::Npm { source, allowed_scripts } = recipe.channel {
            return super::npm::fixed_install_args(source, allowed_scripts, version);
        }
        return Err("native CLI recipe does not use npm");
    }
    npm_source(app, platform).ok_or("native CLI npm recipe unavailable on this host")?;
    super::npm::native_cli_install_args(app, version)
}

pub fn npm_allows_scripts(app: AppId, platform: HostPlatform) -> bool {
    if let Some(recipe) = registered(app, platform) {
        return matches!(recipe.channel, Channel::Npm { allowed_scripts: Some(_), .. });
    }
    npm_source(app, platform).is_some() && super::npm::allow_scripts(app)
}
