use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeAssetKind {
    Cover,
    Background,
    ChatHeader,
    ChatBody,
    ChatInput,
}

impl ThemeAssetKind {
    fn file_stem(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Background => "background",
            Self::ChatHeader => "chat_header",
            Self::ChatBody => "chat_body",
            Self::ChatInput => "chat_input",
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
    if !source.is_file() {
        bail!("theme asset source is not a file: {}", source.display());
    }
    let relative = relative_asset_name(kind, source)?;
    let dest = resolve_theme_asset_path(theme_dir, &relative)?;
    fs::create_dir_all(theme_dir)
        .with_context(|| format!("failed to create theme directory {}", theme_dir.display()))?;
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
