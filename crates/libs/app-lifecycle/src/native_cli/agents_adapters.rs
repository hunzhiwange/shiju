use super::{Archive, Channel, HostPlatform, NpmReleaseSource, Recipe};
use vw_api_app_identity::AppId;

const UNIX: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];

const fn npm(app: AppId, executable: &'static str, package: &'static str) -> Recipe {
    Recipe {
        app,
        executable,
        platforms: UNIX,
        channel: Channel::Npm {
            source: NpmReleaseSource { package, minimum_major: 0 },
            allowed_scripts: None,
        },
    }
}

const fn archive(
    app: AppId,
    platforms: &'static [HostPlatform],
    releases: &'static [Archive],
) -> Recipe {
    let executable = match app {
        AppId::Aionrs => "aionrs",
        AppId::CorustAgent => "corust-agent-acp",
        _ => panic!("unexpected adapter archive"),
    };
    Recipe { app, executable, platforms, channel: Channel::Archive(releases) }
}

pub(super) const RECIPES: &[Recipe] = &[
    archive(AppId::Aionrs, &[HostPlatform::MacosArm64], AIONRS),
    archive(AppId::Aionrs, &[HostPlatform::MacosX64], AIONRS_INTEL),
    archive(AppId::Aionrs, &[HostPlatform::LinuxArm64], AIONRS_LINUX_ARM64),
    archive(AppId::Aionrs, &[HostPlatform::LinuxX64], AIONRS_LINUX_X64),
    archive(AppId::CorustAgent, &[HostPlatform::MacosArm64], CORUST),
    archive(AppId::CorustAgent, &[HostPlatform::MacosX64], CORUST_INTEL),
    archive(AppId::CorustAgent, &[HostPlatform::LinuxX64], CORUST_LINUX_X64),
    archive(AppId::CorustAgent, &[HostPlatform::LinuxArm64], &[]),
    npm(AppId::GlmAgent, "glm-acp-agent", "glm-acp-agent"),
    npm(AppId::DeepAgents, "deepagents-acp", "deepagents-acp"),
    npm(AppId::Dirac, "dirac", "dirac-cli"),
];

// Both vendors' reviewed GNU releases reference GLIBC_2.39. Keep the command
// discoverable even when the authenticated host cannot load those binaries.
#[cfg(target_os = "linux")]
pub(super) fn linux_fallback(app: AppId, platform: HostPlatform) -> Option<&'static Recipe> {
    #[cfg(target_env = "gnu")]
    {
        // SAFETY: glibc returns a non-null, static, NUL-terminated version string.
        let version = unsafe { std::ffi::CStr::from_ptr(libc::gnu_get_libc_version()) };
        if version
            .to_str()
            .ok()
            .and_then(|v| v.split_once('.'))
            .and_then(|(major, minor)| {
                Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
            })
            .is_some_and(|v| v >= (2, 39))
        {
            return None;
        }
    }
    const READ_ONLY: &[Recipe] = &[
        archive(AppId::Aionrs, &[HostPlatform::LinuxArm64], &[]),
        archive(AppId::Aionrs, &[HostPlatform::LinuxX64], &[]),
        archive(AppId::CorustAgent, &[HostPlatform::LinuxX64], &[]),
    ];
    READ_ONLY.iter().find(|r| r.app == app && r.platforms.contains(&platform))
}

const fn digest(mut hex: &str) -> [u8; 32] {
    assert!(hex.len() == 64);
    let mut bytes = [0; 32];
    let mut i = 0;
    while i < bytes.len() {
        let (pair, rest) = hex.split_at(2);
        bytes[i] = match u8::from_str_radix(pair, 16) {
            Ok(value) => value,
            Err(_) => panic!("invalid release digest"),
        };
        hex = rest;
        i += 1;
    }
    bytes
}

const AIONRS: &[Archive] = &[
    Archive {
        version: "0.2.10",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.10/aionrs-v0.2.10-aarch64-apple-darwin.tar.gz",
        sha256: digest("0a93948f369d59b9f7ca815684197409cf9661ba6c9669d05109755ec61cca04"),
        executable_sha256: digest(
            "63f2a326d26156a0197dcdf8e6030f2a7f121f14eac72b760a5abf308546cf74",
        ),
        member: "aionrs",
    },
    Archive {
        version: "0.2.0",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.0/aionrs-v0.2.0-aarch64-apple-darwin.tar.gz",
        sha256: digest("7f8eed5d6556f116de06fae4ec64d34994d326b926b5204d8c28b754e2a2b158"),
        executable_sha256: digest(
            "a47153d9da3f11ea082953e6a293e3080ebee4151fd6169aa700ee2ff3ab33b2",
        ),
        member: "aionrs",
    },
];

const AIONRS_INTEL: &[Archive] = &[
    Archive {
        version: "0.2.10",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.10/aionrs-v0.2.10-x86_64-apple-darwin.tar.gz",
        sha256: digest("4b4f747e58c5fcdb3a992fa4a958bc34789a143db0e72b0a4679df2a2b6b0643"),
        executable_sha256: digest(
            "e37eb543fa6e2514892f8216a5cd88e3e3dfce44c95e52faf193fd6674d5f93d",
        ),
        member: "aionrs",
    },
    Archive {
        version: "0.2.0",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.0/aionrs-v0.2.0-x86_64-apple-darwin.tar.gz",
        sha256: digest("fdb45a92293e90ec1d6ef0e1563c626aac6439d33d2fd94b91ba3e1aee6267b8"),
        executable_sha256: digest(
            "61d4b58c40fdad232cd3da9d3f14eaecc112e5b843c05f4edb136f2bca28eb93",
        ),
        member: "aionrs",
    },
];

const AIONRS_LINUX_ARM64: &[Archive] = &[
    Archive {
        version: "0.2.10",
        member: "aionrs",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.10/aionrs-v0.2.10-aarch64-unknown-linux-gnu.tar.gz",
        sha256: digest("ba35abb1fee5a4c675f6683c52565193c8c5abdf1ddf6ce4dd2dfa1ad98afae7"),
        executable_sha256: digest(
            "f951037f461c17ab2f2889e33e299a57bfc3340effe6ace46fc54597f061ecf8",
        ),
    },
    Archive {
        version: "0.2.0",
        member: "aionrs",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.0/aionrs-v0.2.0-aarch64-unknown-linux-gnu.tar.gz",
        sha256: digest("9e3e33cdae83b63cc30bb2479acba186b1a411b206bb07206a4a0ff7d47f01b3"),
        executable_sha256: digest(
            "b32908fdc18ded5e9589c9a395c0ee50908b70087370cb1c37b42f05dc1b25f2",
        ),
    },
];

const AIONRS_LINUX_X64: &[Archive] = &[
    Archive {
        version: "0.2.10",
        member: "aionrs",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.10/aionrs-v0.2.10-x86_64-unknown-linux-gnu.tar.gz",
        sha256: digest("c75525eaa13aa094fa6e01c201f59ef16ca09993092d9981c9298bb2f13e6476"),
        executable_sha256: digest(
            "84de4485aae2152e18e8b9a70025c0d50c1a31f3e629cfaa99e3a0170bc87710",
        ),
    },
    Archive {
        version: "0.2.0",
        member: "aionrs",
        url: "https://github.com/iOfficeAI/aionrs/releases/download/v0.2.0/aionrs-v0.2.0-x86_64-unknown-linux-gnu.tar.gz",
        sha256: digest("9092e352ae89baf2f42e4107093f6738c61e01afca289c972f8135e24879bfb5"),
        executable_sha256: digest(
            "da463f6811833eb512463f17f66356ff226385ed1d761ca4281d0384c8d5f4dd",
        ),
    },
];

const CORUST: &[Archive] = &[
    Archive {
        version: "0.6.0",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.6.0/agent-darwin-arm64.tar.gz",
        sha256: digest("6a74d46f645774f0a7e2a95371bad39d63927e231a34d52d2800c79f508f025f"),
        executable_sha256: digest(
            "a2a644a851ee03c583ed9f113cc3acbf54d99ff9f8aaaa782535dbd576d97a2e",
        ),
    },
    Archive {
        version: "0.5.1",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.5.1/agent-darwin-arm64.tar.gz",
        sha256: digest("5e7e80469b59ea9e123788926aca6de239c260fd715fd918e7226490b6aab705"),
        executable_sha256: digest(
            "2ba8843092bbf4c5f0e7d0f07540a11b863353c85ea7aa25d4faa4ce464398ee",
        ),
    },
];

const CORUST_INTEL: &[Archive] = &[
    Archive {
        version: "0.6.0",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.6.0/agent-darwin-x64.tar.gz",
        sha256: digest("1a5ed40bec2abf8b0c3d73032ee9df22d7d63cc0a0e7468d4f5935872fe7cce9"),
        executable_sha256: digest(
            "9dc1ceb21f5c1ff7a7211171bffaf8c8d9aa3d0cd8259cc8777a14773c3b1c44",
        ),
    },
    Archive {
        version: "0.5.1",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.5.1/agent-darwin-x64.tar.gz",
        sha256: digest("254fa8ccff537474fc4ba89c0e9309ee4c453088f36ddcb7bd93a0d47db99e2a"),
        executable_sha256: digest(
            "08146e777290481d8aec4277042a63e9f234959bdb62fc821228aa33494ed298",
        ),
    },
];

const CORUST_LINUX_X64: &[Archive] = &[
    Archive {
        version: "0.6.0",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.6.0/agent-linux-x64.tar.gz",
        sha256: digest("2a2e42572b317c83d38f3c373ef5f417e83b0ccabf2fb43ff2aa038ab9f73ba2"),
        executable_sha256: digest(
            "3392fe6c6609a84824323f755b720f31f2d158ab6c74dbe360843334e02f1547",
        ),
    },
    Archive {
        version: "0.5.1",
        member: "corust-agent-acp",
        url: "https://github.com/rustingai/corust-agent-release/releases/download/v0.5.1/agent-linux-x64.tar.gz",
        sha256: digest("98d5c6955ea331a63058bf86746eb4ce7fd91b890d9eb1621cb58274da1aa93b"),
        executable_sha256: digest(
            "6af212981ff9365ae7c3d32bde9affbe4aa455095033ab023141ddebd72b4a4d",
        ),
    },
];
