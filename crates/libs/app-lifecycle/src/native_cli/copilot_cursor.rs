use super::{Archive, Channel, HostPlatform, NpmReleaseSource, Recipe};
use vw_api_app_identity::AppId;

const MACOS_ARM64: &[HostPlatform] = &[HostPlatform::MacosArm64];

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

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        app: AppId::Copilot,
        executable: "copilot",
        platforms: MACOS_ARM64,
        channel: Channel::Npm {
            source: NpmReleaseSource { package: "@github/copilot", minimum_major: 1 },
            allowed_scripts: None,
        },
    },
    Recipe {
        app: AppId::Droid,
        executable: "droid",
        platforms: MACOS_ARM64,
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
        platforms: MACOS_ARM64,
        channel: Channel::Archive(KIRO_MACOS),
    },
];
