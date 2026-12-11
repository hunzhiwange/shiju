use super::{Archive, Channel, HostPlatform, Recipe};
use app_versions::latest::NpmReleaseSource;
use vw_api_app_identity::AppId;

const AUTOHAND_HOSTS: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
    HostPlatform::WindowsX64,
];
const SIGIT: &[HostPlatform] = &[
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
    HostPlatform::WindowsArm64,
    HostPlatform::WindowsX64,
];
const DIMCODE: &[HostPlatform] =
    &[HostPlatform::MacosArm64, HostPlatform::LinuxArm64, HostPlatform::WindowsX64];

const fn npm(
    app: AppId,
    executable: &'static str,
    package: &'static str,
    minimum_major: u64,
    platforms: &'static [HostPlatform],
) -> Recipe {
    Recipe {
        app,
        executable,
        platforms,
        channel: Channel::Npm {
            source: NpmReleaseSource { package, minimum_major },
            allowed_scripts: None,
        },
    }
}

const fn discover_only(
    app: AppId,
    executable: &'static str,
    platforms: &'static [HostPlatform],
) -> Recipe {
    Recipe { app, executable, platforms, channel: Channel::Archive(&[]) }
}

pub(super) const RECIPES: &[Recipe] = &[
    npm(AppId::DimCode, "dim", "dimcode", 0, DIMCODE),
    discover_only(AppId::DimCode, "dim", &[HostPlatform::MacosX64, HostPlatform::LinuxX64]),
    npm(AppId::Autohand, "autohand", "autohand-cli", 0, AUTOHAND_HOSTS),
    npm(AppId::Auggie, "auggie", "@augmentcode/auggie", 1, super::NPM_HOSTS),
    npm(AppId::Snow, "snow", "snow-ai", 0, super::NPM_HOSTS),
    Recipe {
        app: AppId::Sigit,
        executable: "sigit",
        platforms: &[HostPlatform::MacosArm64],
        channel: Channel::Archive(SIGIT_MACOS_ARM64),
    },
    discover_only(AppId::Sigit, "sigit", &[HostPlatform::MacosX64]),
    npm(AppId::Sigit, "sigit", "@getsigit/sigit", 1, SIGIT),
];

// GitHub's archive contains the stock executable used by the native CLI.
// Its digest is independent of the separately published raw binary and the ACP build.
const SIGIT_MACOS_ARM64: &[Archive] = &[
    Archive {
        version: "1.7.11",
        url: "https://github.com/getsigit/sigit/releases/download/v1.7.11/sigit-macos-arm64.tar.gz",
        sha256: [
            0xe6, 0xf1, 0x1f, 0x82, 0x31, 0x08, 0x73, 0x01, 0x39, 0x6f, 0x3e, 0x69, 0xfa, 0x88,
            0x97, 0x3c, 0xba, 0x75, 0x82, 0x3e, 0x72, 0xe1, 0x21, 0x96, 0x22, 0x1c, 0x33, 0x4e,
            0x6c, 0x01, 0x41, 0x56,
        ],
        executable_sha256: [
            0x93, 0x37, 0x79, 0xec, 0x84, 0xb7, 0x8b, 0xf5, 0xe0, 0x64, 0x61, 0x47, 0x66, 0x98,
            0x0e, 0xf4, 0xaf, 0x3d, 0xd8, 0x66, 0x5f, 0x4f, 0xf3, 0xfc, 0x8b, 0x77, 0x99, 0xf9,
            0x3e, 0x33, 0xd9, 0x3d,
        ],
        member: "sigit",
    },
    Archive {
        version: "1.7.10",
        url: "https://github.com/getsigit/sigit/releases/download/v1.7.10/sigit-macos-arm64.tar.gz",
        sha256: [
            0x28, 0x02, 0xe3, 0xa5, 0xa4, 0x30, 0xe7, 0x2b, 0x3c, 0x44, 0x8e, 0x83, 0xe6, 0x85,
            0x09, 0xad, 0x56, 0x68, 0xe4, 0xa1, 0x98, 0x73, 0xb0, 0xff, 0x0c, 0x91, 0x75, 0x75,
            0x40, 0x00, 0x36, 0xf1,
        ],
        executable_sha256: [
            0xc4, 0x43, 0x74, 0x67, 0x16, 0x2a, 0x5a, 0x37, 0xb1, 0x2f, 0x0e, 0x82, 0x64, 0x12,
            0xa5, 0xf4, 0x10, 0xc7, 0xd9, 0x87, 0x22, 0x14, 0xb5, 0x03, 0xb2, 0x11, 0xa2, 0xd4,
            0x3f, 0xd9, 0x1d, 0xca,
        ],
        member: "sigit",
    },
];
