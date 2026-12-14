use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use iced::Theme;

use super::assets::{ThemeAssetKind, ThemeAssetSources, copy_theme_asset, relative_asset_name};
use super::convert::to_iced_theme;
use super::model::ThemeDefinition;
use super::store::ThemeStore;

pub fn builtin_overlay_slug(builtin_name: &str) -> String {
    let mut out = String::new();
    let mut pending_sep: Option<char> = None;
    for c in builtin_name.chars() {
        let lower = c.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            if let Some(sep) = pending_sep.take()
                && !out.is_empty() {
                    out.push(sep);
                }
            out.push(lower);
        } else if lower == '_' {
            pending_sep = Some('_');
        } else if c.is_whitespace() || lower == '-' {
            pending_sep = Some('-');
        }
    }
    if out.is_empty() {
        return "theme".to_string();
    }
    out.chars().take(64).collect()
}

pub fn overlay_dir(themes_root: impl AsRef<Path>, builtin_name: &str) -> PathBuf {
    themes_root.as_ref().join("overlays").join(builtin_overlay_slug(builtin_name))
}

pub fn builtin_overlay_exists(themes_root: impl AsRef<Path>, builtin_name: &str) -> bool {
    overlay_dir(themes_root, builtin_name).join("theme.json").is_file()
}

pub fn load_builtin_overlay(
    themes_root: impl AsRef<Path>,
    builtin_name: &str,
) -> Result<Option<ThemeDefinition>> {
    let slug = builtin_overlay_slug(builtin_name);
    let path = overlay_dir(&themes_root, builtin_name).join("theme.json");
    if !path.is_file() {
        return Ok(None);
    }
    let store = ThemeStore::new(themes_root.as_ref().join("overlays"));
    let definition = store.load(&slug)?;
    Ok(Some(definition))
}

pub fn save_builtin_overlay(
    themes_root: impl AsRef<Path>,
    builtin_name: &str,
    definition: &ThemeDefinition,
) -> Result<ThemeDefinition> {
    save_builtin_overlay_with_sources(
        themes_root,
        builtin_name,
        definition,
        &ThemeAssetSources::default(),
    )
}

pub fn save_builtin_overlay_with_sources(
    themes_root: impl AsRef<Path>,
    builtin_name: &str,
    definition: &ThemeDefinition,
    sources: &ThemeAssetSources,
) -> Result<ThemeDefinition> {
    let slug = builtin_overlay_slug(builtin_name);
    let mut normalized = definition.clone();
    normalized.id = slug.clone();
    if normalized.name.trim().is_empty() {
        normalized.name = builtin_name.to_string();
    }
    normalized.normalize();
    normalized.validate()?;

    if let Some(cover) = sources.cover.as_deref() {
        let _ = relative_asset_name(ThemeAssetKind::Cover, cover)?;
    }
    if let Some(background) = sources.background.as_deref() {
        let _ = relative_asset_name(ThemeAssetKind::Background, background)?;
    }
    if let Some(chat_header) = sources.chat_header.as_deref() {
        let _ = relative_asset_name(ThemeAssetKind::ChatHeader, chat_header)?;
    }
    if let Some(chat_body) = sources.chat_body.as_deref() {
        let _ = relative_asset_name(ThemeAssetKind::ChatBody, chat_body)?;
    }
    if let Some(chat_input) = sources.chat_input.as_deref() {
        let _ = relative_asset_name(ThemeAssetKind::ChatInput, chat_input)?;
    }

    let dir = overlay_dir(&themes_root, builtin_name);
    let existed = dir.exists();
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create overlay directory {}", dir.display()))?;

    let write_result = (|| -> Result<()> {
        if let Some(cover) = sources.cover.as_deref() {
            let relative = copy_theme_asset(ThemeAssetKind::Cover, cover, &dir)?;
            normalized.assets.cover = Some(relative);
        }
        if let Some(background) = sources.background.as_deref() {
            let relative = copy_theme_asset(ThemeAssetKind::Background, background, &dir)?;
            normalized.assets.background = Some(relative);
        }
        if let Some(chat_header) = sources.chat_header.as_deref() {
            let relative = copy_theme_asset(ThemeAssetKind::ChatHeader, chat_header, &dir)?;
            normalized.assets.chat_header = Some(relative);
        }
        if let Some(chat_body) = sources.chat_body.as_deref() {
            let relative = copy_theme_asset(ThemeAssetKind::ChatBody, chat_body, &dir)?;
            normalized.assets.chat_body = Some(relative);
        }
        if let Some(chat_input) = sources.chat_input.as_deref() {
            let relative = copy_theme_asset(ThemeAssetKind::ChatInput, chat_input, &dir)?;
            normalized.assets.chat_input = Some(relative);
        }
        normalized.validate()?;

        let path = dir.join("theme.json");
        let content = serde_json::to_string_pretty(&normalized)
            .context("failed to serialize builtin overlay")?;
        fs::write(&path, content)
            .with_context(|| format!("failed to write overlay file {}", path.display()))?;
        Ok(())
    })();

    if let Err(err) = write_result {
        if !existed {
            let _ = fs::remove_dir_all(&dir);
        }
        return Err(err);
    }

    Ok(normalized)
}

pub fn delete_builtin_overlay(themes_root: impl AsRef<Path>, builtin_name: &str) -> Result<()> {
    let dir = overlay_dir(themes_root, builtin_name);
    if !dir.exists() {
        return Ok(());
    }
    fs::remove_dir_all(&dir)
        .with_context(|| format!("failed to delete overlay directory {}", dir.display()))?;
    Ok(())
}

pub fn overlay_theme_store(themes_root: impl AsRef<Path>) -> ThemeStore {
    ThemeStore::new(themes_root.as_ref().join("overlays"))
}

pub fn resolve_builtin_with_overlay(builtin: &Theme, themes_root: Option<&Path>) -> Result<Theme> {
    if matches!(builtin, Theme::Custom(_)) {
        bail!("expected a builtin iced theme, got custom");
    }
    let Some(root) = themes_root else {
        return Ok(builtin.clone());
    };
    let name = builtin.to_string();
    let Some(mut definition) = load_builtin_overlay(root, &name)? else {
        return Ok(builtin.clone());
    };
    definition.name = name;
    to_iced_theme(&definition)
}

pub fn find_builtin_theme(name: &str) -> Option<&'static Theme> {
    Theme::ALL.iter().find(|theme| theme.to_string() == name)
}
