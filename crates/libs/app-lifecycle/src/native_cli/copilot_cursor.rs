use super::{Archive, Channel, HostPlatform, NpmReleaseSource, Recipe};
use vw_api_app_identity::AppId;

const UNIX: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];
// Kiro's standalone distribution bundles the ACP subcommand in kiro-cli.
// The stable index binds each archive digest. The member digests bind ownership
// of the executable after the common archive executor installs it.
const KIRO_MACOS: &[Archive] = &[
    Archive {
        version: "3.10.1",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.1/kirocli-universal-darwin.tar.gz",
        sha256: [
            88, 228, 241, 148, 175, 221, 126, 55, 44, 85, 154, 80, 180, 78, 59, 223, 178, 160, 25,
            31, 254, 249, 221, 61, 23, 28, 143, 182, 247, 200, 250, 63,
        ],
        executable_sha256: [
            151, 9, 129, 66, 33, 3, 46, 98, 251, 242, 139, 198, 42, 133, 209, 252, 214, 59, 6, 172,
            107, 207, 203, 17, 54, 57, 18, 185, 230, 173, 139, 207,
        ],
        member: "kirocli/bin/kiro-cli",
    },
    Archive {
        version: "3.10.0",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.0/kirocli-universal-darwin.tar.gz",
        sha256: [
            185, 238, 192, 82, 150, 75, 187, 248, 43, 56, 100, 48, 233, 46, 122, 105, 38, 125, 25,
            194, 192, 243, 213, 188, 226, 60, 26, 194, 138, 16, 231, 46,
        ],
        executable_sha256: [
            237, 32, 144, 63, 172, 32, 0, 1, 227, 92, 132, 232, 240, 233, 120, 92, 159, 3, 204, 73,
            106, 220, 45, 209, 146, 104, 133, 89, 167, 226, 165, 47,
        ],
        member: "kirocli/bin/kiro-cli",
    },
];

const KIRO_LINUX_ARM64: &[Archive] = &[
    Archive {
        version: "3.10.1",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.1/kirocli-aarch64-linux.tar.gz",
        sha256: [
            0xf9, 0x36, 0xca, 0xa6, 0x83, 0x16, 0x0a, 0x89, 0x4a, 0x77, 0x61, 0x29, 0x75, 0x83,
            0xa4, 0x72, 0xbb, 0x90, 0x5a, 0xfa, 0xcf, 0xd6, 0x47, 0x96, 0xe7, 0x68, 0x9d, 0x40,
            0x3d, 0x08, 0xff, 0xee,
        ],
        executable_sha256: [
            0x7f, 0xc2, 0x4b, 0x38, 0x86, 0x97, 0x97, 0x17, 0xa4, 0x4e, 0x79, 0x99, 0x03, 0x5d,
            0x68, 0x23, 0x07, 0xab, 0xbc, 0x16, 0xb1, 0x91, 0x12, 0xeb, 0x2a, 0x4d, 0xa8, 0x4d,
            0xe8, 0x00, 0xa0, 0xee,
        ],
        member: "kirocli/bin/kiro-cli",
    },
    Archive {
        version: "3.10.0",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.0/kirocli-aarch64-linux.tar.gz",
        sha256: [
            0x79, 0x88, 0x18, 0x54, 0x41, 0x7b, 0xf6, 0x2a, 0x46, 0x41, 0xf0, 0xf3, 0x0a, 0xc9,
            0x63, 0xbe, 0xff, 0x3f, 0xe3, 0xb3, 0x85, 0xa4, 0x01, 0x05, 0xe8, 0x1f, 0x15, 0x76,
            0x6c, 0x4f, 0xd9, 0xc9,
        ],
        executable_sha256: [
            0xe8, 0x11, 0xda, 0xd4, 0x59, 0xd1, 0xea, 0x1d, 0x70, 0xb0, 0x5c, 0x6f, 0x5c, 0x03,
            0x59, 0x9e, 0xf9, 0x24, 0x2c, 0x82, 0x6f, 0x6d, 0x9e, 0x94, 0x0d, 0x6f, 0xfa, 0x30,
            0x04, 0x9e, 0xb4, 0x3b,
        ],
        member: "kirocli/bin/kiro-cli",
    },
];

const KIRO_LINUX_X64: &[Archive] = &[
    Archive {
        version: "3.10.1",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.1/kirocli-x86_64-linux.tar.gz",
        sha256: [
            0x69, 0x7d, 0x94, 0x9d, 0xdb, 0x51, 0x6e, 0xfd, 0xcf, 0xe1, 0x61, 0x13, 0xf5, 0xb6,
            0xd0, 0x2a, 0x70, 0x6d, 0x8e, 0xbb, 0x11, 0x41, 0xd4, 0x27, 0x4c, 0x7b, 0x56, 0x76,
            0xb9, 0x79, 0xfc, 0x9b,
        ],
        executable_sha256: [
            0xa6, 0xec, 0x9d, 0x85, 0x9e, 0x03, 0x5f, 0xab, 0x6b, 0x4f, 0xc5, 0x2b, 0x66, 0x32,
            0x90, 0x51, 0x9f, 0xff, 0xfc, 0x0e, 0x16, 0xfd, 0xa6, 0x76, 0xd9, 0x03, 0xf3, 0x52,
            0xc4, 0x94, 0x9f, 0xd5,
        ],
        member: "kirocli/bin/kiro-cli",
    },
    Archive {
        version: "3.10.0",
        url: "https://prod.download.cli.kiro.dev/stable/3.10.0/kirocli-x86_64-linux.tar.gz",
        sha256: [
            0xab, 0x6a, 0x9c, 0x4d, 0xee, 0xff, 0x63, 0xc4, 0xf1, 0xc6, 0xa2, 0x2a, 0xe5, 0x7a,
            0xdc, 0x14, 0xfd, 0xce, 0xb6, 0xde, 0x0b, 0x36, 0xd5, 0xf8, 0x68, 0xc7, 0xa3, 0x12,
            0x79, 0x35, 0x41, 0x16,
        ],
        executable_sha256: [
            0xbd, 0xda, 0x7a, 0x9e, 0xed, 0xaf, 0x02, 0xbd, 0x61, 0x8f, 0xdf, 0xc7, 0xd4, 0xc7,
            0xa5, 0x5d, 0x57, 0x22, 0x4e, 0x46, 0x47, 0x5a, 0x29, 0x9f, 0x51, 0xad, 0xfa, 0xc4,
            0xb7, 0xb0, 0x25, 0x28,
        ],
        member: "kirocli/bin/kiro-cli",
    },
];

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        app: AppId::Copilot,
        executable: "copilot",
        platforms: &[HostPlatform::MacosArm64, HostPlatform::LinuxArm64],
        channel: Channel::Npm {
            source: NpmReleaseSource { package: "@github/copilot", minimum_major: 1 },
            allowed_scripts: None,
        },
    },
    Recipe {
        // x64 acceptance could not consistently read the official CLI version.
        app: AppId::Copilot,
        executable: "copilot",
        platforms: &[HostPlatform::MacosX64, HostPlatform::LinuxX64],
        channel: Channel::Archive(&[]),
    },
    Recipe {
        app: AppId::Droid,
        executable: "droid",
        platforms: UNIX,
        channel: Channel::Npm {
            // The launcher shipped with the package resolves the native dependency.
            // Factory supports this route with scripts disabled and optional dependencies enabled.
            source: NpmReleaseSource { package: "@factory/cli", minimum_major: 1 },
            allowed_scripts: None,
        },
    },
    Recipe {
        app: AppId::Kiro,
        executable: "kiro-cli",
        platforms: &[HostPlatform::MacosArm64],
        channel: Channel::Archive(KIRO_MACOS),
    },
    Recipe {
        // The Intel macOS executable exceeded the Rosetta status probe deadline.
        app: AppId::Kiro,
        executable: "kiro-cli",
        platforms: &[HostPlatform::MacosX64],
        channel: Channel::Archive(&[]),
    },
    Recipe {
        app: AppId::Kiro,
        executable: "kiro-cli",
        platforms: &[HostPlatform::LinuxArm64],
        channel: Channel::Archive(KIRO_LINUX_ARM64),
    },
    Recipe {
        app: AppId::Kiro,
        executable: "kiro-cli",
        platforms: &[HostPlatform::LinuxX64],
        channel: Channel::Archive(KIRO_LINUX_X64),
    },
];
