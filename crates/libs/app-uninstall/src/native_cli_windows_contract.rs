//! Pure Windows release selection and entry validation, also exercised on Unix.
use app_lifecycle::native_cli::{self, HostPlatform};
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use vw_api_app_identity::AppId;
use vw_api_app_operations::{AppActionPreviewRequest, AppActionTarget, AppLifecycleAction};

pub fn executable(app: AppId, platform: HostPlatform) -> Option<String> {
    let entry = app_discovery::native_cli::native_cli_entry(app)?;
    native_cli::registered(app, platform)
        .map(|r| r.executable.to_owned())
        .or(entry.cli_command)
        // Read-only products still use their reviewed command, never the ACP spec.
        .or_else(|| {
            match app {
                AppId::Cursor => Some("cursor-agent"),
                AppId::Kiro => Some("kiro-cli"),
                AppId::Trae => Some("traecli"),
                AppId::Goose => Some("goose"),
                AppId::VtCode => Some("vtcode"),
                AppId::Stakpak => Some("stakpak"),
                AppId::Poolside => Some("pool"),
                AppId::Junie => Some("junie"),
                AppId::MiMoCode => Some("mimo"),
                AppId::CortexCode => Some("cortex"),
                AppId::Amp => Some("amp"),
                AppId::Vibe => Some("vibe"),
                AppId::Harn => Some("harn"),
                AppId::Aionrs => Some("aionrs"),
                AppId::CorustAgent => Some("corust-agent-acp"),
                AppId::DimCode => Some("dim"),
                AppId::Autohand => Some("autohand"),
                AppId::Nova => Some("nova"),
                _ => None,
            }
            .map(str::to_owned)
        })
}

pub fn pe_matches(mut file: impl Read + Seek, platform: HostPlatform) -> bool {
    let mut header = [0; 64];
    if file.read_exact(&mut header).is_err() || &header[..2] != b"MZ" {
        return false;
    }
    let offset = u32::from_le_bytes(header[60..].try_into().unwrap());
    let mut pe = [0; 26];
    offset >= 64
        && file.seek(SeekFrom::Start(offset.into())).is_ok()
        && file.read_exact(&mut pe).is_ok()
        && &pe[..4] == b"PE\0\0"
        && pe[24..] == [11, 2]
        && u16::from_le_bytes([pe[22], pe[23]]) & 0x2002 == 2
        && matches!(
            (platform, u16::from_le_bytes([pe[4], pe[5]])),
            (HostPlatform::WindowsArm64, 0xaa64) | (HostPlatform::WindowsX64, 0x8664)
        )
}

pub fn package_bin(manifest: &serde_json::Value, package: &str, command: &str) -> Option<PathBuf> {
    if manifest["name"].as_str()? != package {
        return None;
    }
    let bin = &manifest["bin"];
    let member = bin[command].as_str().or_else(|| {
        (package.rsplit('/').next() == Some(command)).then(|| bin.as_str()).flatten()
    })?;
    let member = member.strip_prefix("./").unwrap_or(member);
    if member.split('/').any(|part| {
        part.is_empty()
            || part == "."
            || part.ends_with([' ', '.'])
            || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return None;
    }
    let path = Path::new(member);
    (!path.is_absolute()).then(|| path.to_owned())
}

/// Versioned targets carry no paths or execution environment from the client.
pub fn selection<'a>(
    request: &'a AppActionPreviewRequest,
    current: Option<(&str, &str)>,
    platform: HostPlatform,
    releases: &[&str],
) -> Result<&'a str, String> {
    if matches!(request.target, AppActionTarget::OpenCodeCliVersion { .. })
        && request.app_id != AppId::OpenCode
    {
        return Err("OpenCode target requires OpenCode".into());
    }
    let (version, id) =
        request.target.cli_version().ok_or("Windows native CLI version required")?;
    let prior = match (request.action, id, current) {
        (AppLifecycleAction::Install, None, None) => None,
        (AppLifecycleAction::Update, Some(id), Some((expected, old))) if id.0 == expected => {
            Some(old)
        }
        _ => return Err("managed Windows installation mismatch".into()),
    };
    if let Some(source) = native_cli::npm_source(request.app_id, platform) {
        let selected = source.version(version).ok_or("invalid fixed version")?;
        if prior.is_some_and(|old| source.version(old).is_none_or(|old| old >= selected)) {
            return Err("select a newer native CLI version".into());
        }
    } else {
        let position = |v: &str| releases.iter().position(|r| *r == v);
        let index = position(version).ok_or("unreviewed Windows release")?;
        if prior.is_some_and(|old| position(old).is_none_or(|i| i <= index)) {
            return Err("select a newer Windows release".into());
        }
    }
    Ok(version)
}
