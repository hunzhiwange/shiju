use super::{Archive, Channel, HostPlatform, ManagedCommand, Official, Recipe};
use app_versions::latest::NpmReleaseSource;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use vw_api_app_identity::{AppId, AppInstallationSource};

pub(super) const RECIPES: &[Recipe] = &[
    Recipe {
        app: AppId::MiMoCode,
        executable: "mimo",
        platforms: &[HostPlatform::MacosArm64],
        channel: Channel::Archive(MIMO_MACOS_ARM64),
    },
    Recipe {
        app: AppId::MiMoCode,
        executable: "mimo",
        platforms: &[HostPlatform::MacosX64, HostPlatform::LinuxX64],
        // Both tested x64 hosts exceed the current discovery deadline.
        channel: Channel::Archive(&[]),
    },
    Recipe {
        app: AppId::MiMoCode,
        executable: "mimo",
        platforms: &[HostPlatform::LinuxArm64],
        channel: Channel::Archive(MIMO_LINUX_ARM64),
    },
    Recipe {
        app: AppId::KiloCode,
        executable: "kilo",
        platforms: UNIX_PLATFORMS,
        channel: Channel::Npm {
            source: NpmReleaseSource { package: "@kilocode/cli", minimum_major: 7 },
            allowed_scripts: None,
        },
    },
    Recipe {
        app: AppId::Vibe,
        executable: "vibe",
        platforms: &[HostPlatform::MacosArm64, HostPlatform::LinuxArm64, HostPlatform::LinuxX64],
        channel: Channel::Official(Official {
            validate: validate_vibe,
            prepare_home: prepare_vibe_home,
            source: AppInstallationSource::System,
            install: install_vibe,
            update: Some(update_vibe),
            owns: owns_vibe,
            record: record_vibe,
        }),
    },
    Recipe {
        app: AppId::Vibe,
        executable: "vibe",
        platforms: &[HostPlatform::MacosX64],
        // Current PyPI releases pin a cryptography version without an Intel wheel.
        channel: Channel::Archive(&[]),
    },
];

const UNIX_PLATFORMS: &[HostPlatform] = &[
    HostPlatform::MacosArm64,
    HostPlatform::MacosX64,
    HostPlatform::LinuxArm64,
    HostPlatform::LinuxX64,
];

const MIMO_MACOS_ARM64: &[Archive] = &[
    Archive {
        version: "0.1.18",
        url: "https://github.com/XiaomiMiMo/MiMo-Code/releases/download/v0.1.18/mimocode-darwin-arm64.zip",
        sha256: [
            0xe4, 0x6d, 0xc2, 0xc8, 0x06, 0xb7, 0x9a, 0x06, 0xd6, 0x6d, 0x4a, 0xaa, 0xcd, 0xe8,
            0x60, 0xd5, 0x74, 0xf9, 0x48, 0x83, 0xf6, 0x80, 0xe5, 0x91, 0xd8, 0xdd, 0x1c, 0x1f,
            0x20, 0xa5, 0x1d, 0x26,
        ],
        executable_sha256: [
            0x51, 0xe9, 0x79, 0x88, 0x1b, 0x9e, 0xbd, 0x4d, 0x02, 0xa5, 0x75, 0xfc, 0x6f, 0x0f,
            0x7a, 0x13, 0xd6, 0xc2, 0xf1, 0xbc, 0xca, 0x58, 0x4d, 0x46, 0xd2, 0xb5, 0x81, 0x61,
            0xb2, 0xb9, 0xca, 0xb8,
        ],
        member: "mimo",
    },
    Archive {
        version: "0.1.17",
        url: "https://github.com/XiaomiMiMo/MiMo-Code/releases/download/v0.1.17/mimocode-darwin-arm64.zip",
        sha256: [
            0x90, 0xce, 0x4c, 0xe3, 0x45, 0x7d, 0x58, 0x1a, 0x42, 0x62, 0xc4, 0x2f, 0x62, 0xc5,
            0xe2, 0x0b, 0x8d, 0x9d, 0xed, 0xec, 0x0d, 0xdc, 0x05, 0xa0, 0x51, 0xb6, 0x95, 0xf2,
            0x73, 0x2f, 0xe3, 0x81,
        ],
        executable_sha256: [
            0x25, 0x4d, 0x13, 0x72, 0x46, 0x5a, 0xe6, 0x0e, 0x28, 0xa2, 0x68, 0x4b, 0x97, 0xd0,
            0x88, 0xa1, 0x05, 0xd0, 0xe3, 0x46, 0x72, 0x11, 0x03, 0x45, 0xa7, 0xa8, 0x7e, 0xd1,
            0x52, 0xbe, 0x52, 0x70,
        ],
        member: "mimo",
    },
];

const MIMO_LINUX_ARM64: &[Archive] = &[
    Archive {
        version: "0.1.18",
        url: "https://github.com/XiaomiMiMo/MiMo-Code/releases/download/v0.1.18/mimocode-linux-arm64.tar.gz",
        sha256: [
            0xff, 0x60, 0x8a, 0x85, 0x49, 0x25, 0x84, 0x88, 0x9a, 0x00, 0xe0, 0x36, 0xc8, 0x83,
            0xfa, 0xe6, 0xb9, 0xfa, 0xb5, 0xa8, 0x65, 0x82, 0xef, 0x10, 0x8b, 0x38, 0xa1, 0x36,
            0xde, 0x7c, 0x4b, 0xf7,
        ],
        executable_sha256: [
            0x69, 0x75, 0x9a, 0x7d, 0xd2, 0x9f, 0x60, 0x3b, 0xe2, 0x6c, 0x9e, 0x72, 0xa3, 0x30,
            0xb1, 0x81, 0xf6, 0x81, 0x6e, 0xa8, 0x60, 0xcc, 0x40, 0x21, 0x62, 0x7b, 0x40, 0x8c,
            0xbf, 0x97, 0xfa, 0x31,
        ],
        member: "mimo",
    },
    Archive {
        version: "0.1.17",
        url: "https://github.com/XiaomiMiMo/MiMo-Code/releases/download/v0.1.17/mimocode-linux-arm64.tar.gz",
        sha256: [
            0xc7, 0x68, 0x50, 0x12, 0xab, 0xae, 0x6a, 0xb6, 0x3e, 0x1b, 0x38, 0xba, 0x52, 0x66,
            0x6e, 0xa8, 0xba, 0xc4, 0xa0, 0xfd, 0x33, 0xe2, 0xb8, 0x6b, 0xd8, 0xea, 0x2d, 0xe7,
            0x26, 0xb8, 0x0a, 0x43,
        ],
        executable_sha256: [
            0xf8, 0xcc, 0x14, 0x05, 0x48, 0xb4, 0x86, 0xf7, 0xea, 0xa9, 0x9c, 0xe5, 0x70, 0x5d,
            0xf1, 0x8c, 0x06, 0x76, 0xa4, 0x58, 0xb0, 0x88, 0x62, 0x58, 0x2b, 0xf5, 0x88, 0x17,
            0xf5, 0x12, 0x20, 0xc1,
        ],
        member: "mimo",
    },
];

const VIBE_ROOT: &str = ".vibe-native";
const VIBE_TOOL: &str = "tools/mistral-vibe";
const VIBE_COMMANDS: &[&str] = &["vibe", "vibe-acp", "vibe-app-server"];

fn uv() -> Result<PathBuf, String> {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths)
        .filter(|path| path.is_absolute())
        .find_map(|path| path.join("uv").canonicalize().ok().filter(|tool| tool.is_file()))
        .ok_or_else(|| "uv is unavailable on the execution host".into())
}

fn optional_directory(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        _ => Err("Vibe managed directory is not a regular directory".into()),
    }
}

fn vibe_links(prefix: &Path, private: &Path) -> Result<(), String> {
    for command in VIBE_COMMANDS {
        let entry = prefix.join("bin").join(command);
        match entry.symlink_metadata() {
            Ok(meta)
                if meta.is_symlink()
                    && entry.canonicalize().is_ok_and(|real| {
                        real == private.join(VIBE_TOOL).join("bin").join(command)
                    }) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            _ => return Err("Vibe command conflicts with an external entry".into()),
        }
    }
    Ok(())
}

fn validate_vibe(prefix: &Path) -> Result<(), String> {
    uv()?;
    let private = prefix.join(VIBE_ROOT);
    for directory in ["", "home", "cache", "python", "tools", VIBE_TOOL, "tools/mistral-vibe/bin"] {
        optional_directory(&private.join(directory))?;
    }
    vibe_links(prefix, &private)
}

fn prepare_vibe_home(prefix: &Path) -> Result<PathBuf, String> {
    validate_vibe(prefix)?;
    let home = prefix.join(VIBE_ROOT).join("home");
    fs::create_dir_all(&home).map_err(|_| "Vibe private home could not be prepared")?;
    Ok(home)
}

fn owns_vibe(prefix: &Path, entry: &Path) -> bool {
    let private = prefix.join(VIBE_ROOT);
    let tool = private.join(VIBE_TOOL);
    entry == prefix.join("bin/vibe")
        && vibe_links(prefix, &private).is_ok()
        && entry.canonicalize().is_ok_and(|real| real == tool.join("bin/vibe"))
        && tool.join("uv-receipt.toml").symlink_metadata().is_ok_and(|meta| meta.is_file())
}

fn record_vibe(prefix: &Path, entry: &Path) -> Result<(), String> {
    if owns_vibe(prefix, entry) {
        Ok(())
    } else {
        Err("uv did not create a managed Vibe installation".into())
    }
}

fn install_vibe(prefix: &Path) -> Result<ManagedCommand, String> {
    validate_vibe(prefix)?;
    let private = prefix.join(VIBE_ROOT);
    match private.join(VIBE_TOOL).symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        _ => return Err("Vibe tool directory is occupied".into()),
    }
    vibe_command(prefix, "mistral-vibe")
}

fn update_vibe(prefix: &Path, entry: &Path) -> Result<ManagedCommand, String> {
    validate_vibe(prefix)?;
    record_vibe(prefix, entry)?;
    // @latest also upgrades an installation originally made with an exact pin.
    vibe_command(prefix, "mistral-vibe@latest")
}

fn vibe_command(prefix: &Path, package: &str) -> Result<ManagedCommand, String> {
    let private = prefix.join(VIBE_ROOT);
    let env = [
        ("UV_TOOL_BIN_DIR", prefix.join("bin")),
        ("UV_TOOL_DIR", private.join("tools")),
        ("UV_CACHE_DIR", private.join("cache")),
        ("UV_PYTHON_INSTALL_DIR", private.join("python")),
    ]
    .into_iter()
    .map(|(key, path)| {
        let value = path.to_str().ok_or("Vibe requires an absolute UTF-8 installation path")?;
        Ok((key.to_owned(), value.to_owned()))
    })
    .collect::<Result<Vec<_>, String>>()?;
    Ok(ManagedCommand {
        program: uv()?,
        args: [
            "tool",
            "install",
            "--no-config",
            "--python",
            "3.14",
            "--managed-python",
            "--default-index",
            "https://pypi.org/simple",
            package,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
        env,
    })
}
