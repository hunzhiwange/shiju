use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use theme_model::{validate_icon_asset_path, validate_icon_token};

pub const MAX_THEME_ICON_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeAssetKind {
    Cover,
    Background,
    ChatHeader,
    ChatBody,
    ChatInput,
    SidebarBg,
    ComposerRimTexture,
}

impl ThemeAssetKind {
    fn file_stem(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Background => "background",
            Self::ChatHeader => "chat_header",
            Self::ChatBody => "chat_body",
            Self::ChatInput => "chat_input",
            Self::SidebarBg => "sidebar_bg",
            Self::ComposerRimTexture => "composer_rim_texture",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ThemeAssetSources {
    pub cover: Option<PathBuf>,
    pub background: Option<PathBuf>,
    pub chat_header: Option<PathBuf>,
    pub chat_body: Option<PathBuf>,
    pub chat_input: Option<PathBuf>,
    pub sidebar_bg: Option<PathBuf>,
    pub composer_rim_texture: Option<PathBuf>,
    pub icon_overrides: BTreeMap<String, PathBuf>,
}

pub fn supported_image_extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" => Some(ext),
        _ => None,
    }
}

pub fn relative_asset_name(kind: ThemeAssetKind, source: &Path) -> Result<String> {
    let Some(ext) = supported_image_extension(source) else {
        let display = source.extension().and_then(|e| e.to_str()).unwrap_or("(none)");
        bail!(
            "unsupported image extension `.{display}` for theme asset (allowed: png, jpg, jpeg, webp)"
        );
    };
    Ok(format!("{}.{}", kind.file_stem(), ext))
}

pub fn copy_theme_asset(kind: ThemeAssetKind, source: &Path, theme_dir: &Path) -> Result<String> {
    let metadata = fs::symlink_metadata(source)
        .with_context(|| format!("theme asset source is not a file: {}", source.display()))?;
    if metadata.file_type().is_symlink() {
        bail!("theme asset source must not be a symlink: {}", source.display());
    }
    if !metadata.is_file() {
        bail!("theme asset source is not a file: {}", source.display());
    }
    let relative = relative_asset_name(kind, source)?;
    let dest = resolve_theme_asset_path(theme_dir, &relative)?;
    fs::create_dir_all(theme_dir)
        .with_context(|| format!("failed to create theme directory {}", theme_dir.display()))?;
    if fs::symlink_metadata(&dest).is_ok_and(|meta| meta.file_type().is_symlink()) {
        bail!("theme asset destination must not be a symlink: {}", dest.display());
    }
    fs::copy(source, &dest).with_context(|| {
        format!("failed to copy theme asset from {} to {}", source.display(), dest.display())
    })?;
    Ok(relative)
}

pub fn resolve_theme_asset_path(theme_dir: &Path, relative_name: &str) -> Result<PathBuf> {
    validate_relative_asset_name(relative_name)?;
    Ok(theme_dir.join(relative_name))
}

pub fn validate_relative_asset_name(name: &str) -> Result<()> {
    if name.is_empty() {
        bail!("invalid asset name: expected non-empty relative filename");
    }
    if name.starts_with('/') || name.starts_with('\\') {
        bail!("invalid asset name: absolute paths are not allowed, got `{name}`");
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        bail!("invalid asset name: expected a single relative filename, got `{name}`");
    }
    Ok(())
}

pub fn validate_relative_icon_asset_path(relative: &str) -> Result<()> {
    validate_icon_asset_path("icon asset", relative)
}

pub fn resolve_theme_icon_asset_path(theme_dir: &Path, relative: &str) -> Result<PathBuf> {
    validate_relative_icon_asset_path(relative)?;
    Ok(theme_dir.join(relative))
}

pub fn validate_svg_icon_bytes(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        bail!("invalid theme icon svg: file is empty");
    }
    if bytes.len() > MAX_THEME_ICON_BYTES {
        bail!("theme icon svg exceeds the {} KiB size limit", MAX_THEME_ICON_BYTES / 1024);
    }
    let text =
        std::str::from_utf8(bytes).context("invalid theme icon svg: expected valid UTF-8")?;
    if text.contains('\0') {
        bail!("invalid theme icon svg: null bytes are not allowed");
    }
    let lower = text.to_ascii_lowercase();
    if !lower.contains("<svg") {
        bail!("invalid theme icon svg: missing `<svg` root element");
    }
    if lower.contains("<script") {
        bail!("unsafe theme icon svg: `<script` tags are not allowed");
    }
    if lower.contains("javascript:") {
        bail!("unsafe theme icon svg: `javascript:` URIs are not allowed");
    }
    if contains_onload_attribute(&lower) {
        bail!("unsafe theme icon svg: `onload` event handlers are not allowed");
    }
    Ok(())
}

fn contains_onload_attribute(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut search_start = 0usize;
    while let Some(offset) = lower[search_start..].find("onload") {
        let idx = search_start + offset;
        let prev_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let after = idx + "onload".len();
        if prev_ok {
            let rest = &bytes[after..];
            if let Some(pos) = rest.iter().position(|b| !b.is_ascii_whitespace()) {
                if rest[pos] == b'=' {
                    return true;
                }
            }
        }
        search_start = after;
    }
    false
}

pub(crate) fn read_and_validate_icon_source(
    slot_key: &str,
    source: &Path,
) -> Result<(String, Vec<u8>)> {
    validate_icon_token("icon slot", slot_key)?;
    let is_svg = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    if !is_svg {
        let display = source.extension().and_then(|e| e.to_str()).unwrap_or("(none)");
        bail!("unsupported icon extension `.{display}` for theme icon asset (allowed: svg)");
    }

    let metadata = fs::symlink_metadata(source)
        .with_context(|| format!("theme icon asset source is not a file: {}", source.display()))?;
    if metadata.file_type().is_symlink() {
        bail!("theme icon asset source must not be a symlink: {}", source.display());
    }
    if !metadata.is_file() {
        bail!("theme icon asset source is not a file: {}", source.display());
    }
    if metadata.len() > MAX_THEME_ICON_BYTES as u64 {
        bail!(
            "theme icon svg `{}` exceeds the {} KiB size limit",
            source.display(),
            MAX_THEME_ICON_BYTES / 1024
        );
    }

    let file = fs::File::open(source)
        .with_context(|| format!("failed to open theme icon asset {}", source.display()))?;
    let mut bytes = Vec::new();
    file.take((MAX_THEME_ICON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read theme icon asset {}", source.display()))?;
    validate_svg_icon_bytes(&bytes)?;

    let relative = format!("icons/{slot_key}.svg");
    validate_relative_icon_asset_path(&relative)?;
    Ok((relative, bytes))
}

pub(crate) fn write_theme_icon_asset_bytes(
    relative: &str,
    bytes: &[u8],
    theme_dir: &Path,
) -> Result<()> {
    let dest = resolve_theme_icon_asset_path(theme_dir, relative)?;
    let icons_dir = theme_dir.join("icons");
    if fs::symlink_metadata(&icons_dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        bail!("theme icons directory must not be a symlink: {}", icons_dir.display());
    }
    fs::create_dir_all(&icons_dir).with_context(|| {
        format!("failed to create theme icons directory {}", icons_dir.display())
    })?;
    if fs::symlink_metadata(&dest).is_ok_and(|meta| meta.file_type().is_symlink()) {
        bail!("theme icon asset destination must not be a symlink: {}", dest.display());
    }
    fs::write(&dest, bytes)
        .with_context(|| format!("failed to write theme icon asset {}", dest.display()))?;
    Ok(())
}

pub fn copy_theme_icon_asset(slot_key: &str, source: &Path, theme_dir: &Path) -> Result<String> {
    let (relative, bytes) = read_and_validate_icon_source(slot_key, source)?;
    write_theme_icon_asset_bytes(&relative, &bytes, theme_dir)?;
    Ok(relative)
}
