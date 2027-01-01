use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use iced::Theme;

use super::active::ActiveThemeSkin;
use super::assets::ThemeAssetSources;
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
                && !out.is_empty()
            {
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
    normalized.id = slug;
    if normalized.name.trim().is_empty() {
        normalized.name = builtin_name.to_string();
    }
    overlay_theme_store(&themes_root).save_with_sources(&normalized, sources)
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
    resolve_builtin_appearance(builtin, themes_root).map(|(theme, _)| theme)
}

pub fn resolve_builtin_appearance(
    builtin: &Theme,
    themes_root: Option<&Path>,
) -> Result<(Theme, Option<ActiveThemeSkin>)> {
    if matches!(builtin, Theme::Custom(_)) {
        bail!("expected a builtin iced theme, got custom");
    }
    let Some(root) = themes_root else {
        return Ok((builtin.clone(), None));
    };
    let name = builtin.to_string();
    let Some(mut definition) = load_builtin_overlay(root, &name)? else {
        return Ok((builtin.clone(), None));
    };
    definition.name = name;
    let theme = to_iced_theme(&definition)?;
    let skin = ActiveThemeSkin::from_definition(&overlay_theme_store(root), &definition);
    Ok((theme, Some(skin)))
}

pub fn find_builtin_theme(name: &str) -> Option<&'static Theme> {
    Theme::ALL.iter().find(|theme| theme.to_string() == name)
}
