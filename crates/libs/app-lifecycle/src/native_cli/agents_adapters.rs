use super::{Archive, Channel, HostPlatform, NpmReleaseSource, Recipe};
use vw_api_app_identity::AppId;

const APPLE_SILICON: &[HostPlatform] = &[HostPlatform::MacosArm64];
const OTHER_UNIX: &[HostPlatform] =
    &[HostPlatform::MacosX64, HostPlatform::LinuxArm64, HostPlatform::LinuxX64];
const UNIX: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];

const fn discovery_only(
    app: AppId,
    executable: &'static str,
    platforms: &'static [HostPlatform],
) -> Recipe {
    Recipe { app, executable, platforms, channel: Channel::Archive(&[]) }
}

const fn npm(app: AppId, executable: &'static str, package: &'static str) -> Recipe {
    Recipe {
        app,
        executable,
        platforms: APPLE_SILICON,
        channel: Channel::Npm {
            source: NpmReleaseSource { package, minimum_major: 0 },
            allowed_scripts: None,
        },
    }
}

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        app: AppId::Aionrs,
        executable: "aionrs",
        platforms: APPLE_SILICON,
        channel: Channel::Archive(AIONRS),
    },
    npm(AppId::DeepAgents, "deepagents-acp", "deepagents-acp"),
    // The registry enforces the selected release's Node engine with --engine-strict.
    npm(AppId::Dirac, "dirac", "dirac-cli"),
    discovery_only(AppId::Aionrs, "aionrs", OTHER_UNIX),
    discovery_only(AppId::DeepAgents, "deepagents-acp", OTHER_UNIX),
    discovery_only(AppId::Dirac, "dirac", OTHER_UNIX),
    // Corust's original entry has no version flag. Its ACP initialize version
    // is identical across reviewed releases, so it needs release digest readback.
    discovery_only(AppId::CorustAgent, "corust-agent-acp", UNIX),
    // GLM advertises the package version through ACP initialize only.
    discovery_only(AppId::GlmAgent, "glm-acp-agent", UNIX),
];

const AIONRS: &[Archive] = &[
    Archive {
        version: "0.2.10",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.10/aionrs-v0.2.10-aarch64-apple-darwin.tar.gz",
        sha256: [
            0x0a, 0x93, 0x94, 0x8f, 0x36, 0x9d, 0x59, 0xb9, 0xf7, 0xca, 0x81, 0x56, 0x84, 0x19,
            0x74, 0x09, 0xcf, 0x96, 0x61, 0xba, 0x6c, 0x96, 0x69, 0xd0, 0x51, 0x09, 0x75, 0x5e,
            0xc6, 0x1c, 0xca, 0x04,
        ],
        executable_sha256: [
            0x63, 0xf2, 0xa3, 0x26, 0xd2, 0x61, 0x56, 0xa0, 0x19, 0x7d, 0xcd, 0xf8, 0xe6, 0x03,
            0x0f, 0x2a, 0x7f, 0x12, 0x1f, 0x14, 0xea, 0xc7, 0x2b, 0x76, 0x0a, 0x5a, 0xbf, 0x30,
            0x85, 0x46, 0xcf, 0x74,
        ],
        member: "aionrs",
    },
    Archive {
        version: "0.2.0",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.0/aionrs-v0.2.0-aarch64-apple-darwin.tar.gz",
        sha256: [
            0x7f, 0x8e, 0xed, 0x5d, 0x65, 0x56, 0xf1, 0x16, 0xde, 0x06, 0xfa, 0xe4, 0xec, 0x64,
            0xd3, 0x49, 0x94, 0xd3, 0x26, 0xb9, 0x26, 0xb5, 0x20, 0x4d, 0x8c, 0x28, 0xb7, 0x54,
            0xe2, 0xa2, 0xb1, 0x58,
        ],
        executable_sha256: [
            0xa4, 0x71, 0x53, 0xd9, 0xda, 0x3f, 0x11, 0xea, 0x08, 0x29, 0x53, 0xe6, 0xa2, 0x93,
            0xe3, 0x08, 0x0e, 0xbe, 0xe4, 0x15, 0x1f, 0xd6, 0x16, 0x9a, 0xa7, 0x00, 0xee, 0x2f,
            0xf3, 0xab, 0x33, 0xb2,
        ],
        member: "aionrs",
    },
];
