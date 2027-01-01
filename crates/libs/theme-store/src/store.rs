use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use theme_model::{ThemeDefinition, ThemeIconSource};

use super::assets::{
    ThemeAssetKind, ThemeAssetSources, copy_theme_asset, read_and_validate_icon_source,
    relative_asset_name, resolve_theme_icon_asset_path, validate_relative_icon_asset_path,
    write_theme_icon_asset_bytes,
};

#[derive(Debug, Clone)]
pub struct ThemeStore {
    root: PathBuf,
}

impl ThemeStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn list(&self) -> Result<Vec<ThemeDefinition>> {
        if !self.root.exists() {
            return Ok(Vec::new());
        }

        let mut themes = Vec::new();
        let entries = fs::read_dir(&self.root)
            .with_context(|| format!("failed to read themes root {}", self.root.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| {
                format!("failed to read entry under themes root {}", self.root.display())
            })?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if id == "overlays" {
                continue;
            }
            match self.load(id) {
                Ok(definition) => themes.push(definition),
                Err(err) => {
                    tracing::warn!(
                        target: "vw_desktop",
                        theme_id = %id,
                        error = %err,
                        "skipping unreadable theme directory"
                    );
                }
            }
        }
        themes.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(themes)
    }

    pub fn load(&self, id: &str) -> Result<ThemeDefinition> {
        let path = self.theme_json_path(id);
        let content = fs::read_to_string(&path)
            .with_context(|| format!("failed to read theme file {}", path.display()))?;
        let definition: ThemeDefinition = serde_json::from_str(&content)
            .with_context(|| format!("failed to parse theme file {}", path.display()))?;
        if definition.id != id {
            bail!("theme id mismatch: directory `{id}` but theme.json has `{}`", definition.id);
        }
        definition.validate()?;
        Ok(definition)
    }

    pub fn theme_asset_path(&self, id: &str, relative_name: &str) -> PathBuf {
        self.theme_dir(id).join(relative_name)
    }

    pub fn theme_icon_asset_path(&self, theme_id: &str, relative: &str) -> Option<PathBuf> {
        if !is_valid_theme_id(theme_id) {
            return None;
        }
        let dir = self.theme_dir(theme_id);
        if fs::symlink_metadata(&dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return None;
        }
        let icons_dir = dir.join("icons");
        if fs::symlink_metadata(&icons_dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return None;
        }
        let path = resolve_theme_icon_asset_path(&dir, relative).ok()?;
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return None;
        }
        Some(path)
    }

    pub fn save(&self, definition: &ThemeDefinition) -> Result<()> {
        self.save_with_sources(definition, &ThemeAssetSources::default()).map(|_| ())
    }

    pub fn save_with_sources(
        &self,
        definition: &ThemeDefinition,
        sources: &ThemeAssetSources,
    ) -> Result<ThemeDefinition> {
        let mut normalized = definition.clone();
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
        if let Some(sidebar_bg) = sources.sidebar_bg.as_deref() {
            let _ = relative_asset_name(ThemeAssetKind::SidebarBg, sidebar_bg)?;
        }
        if let Some(composer_rim_texture) = sources.composer_rim_texture.as_deref() {
            let _ = relative_asset_name(ThemeAssetKind::ComposerRimTexture, composer_rim_texture)?;
        }

        let mut validated_icons = Vec::with_capacity(sources.icon_overrides.len());
        for (slot_key, source_path) in &sources.icon_overrides {
            let (relative, bytes) = read_and_validate_icon_source(slot_key, source_path)?;
            validated_icons.push((slot_key.clone(), relative, bytes));
        }

        let dir = self.theme_dir(&normalized.id);
        let theme_existed = dir.exists();
        fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create theme directory {}", dir.display()))?;

        let copy_result = (|| -> Result<()> {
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
            if let Some(sidebar_bg) = sources.sidebar_bg.as_deref() {
                let relative = copy_theme_asset(ThemeAssetKind::SidebarBg, sidebar_bg, &dir)?;
                normalized.assets.sidebar_bg = Some(relative);
            }
            if let Some(composer_rim_texture) = sources.composer_rim_texture.as_deref() {
                let relative = copy_theme_asset(
                    ThemeAssetKind::ComposerRimTexture,
                    composer_rim_texture,
                    &dir,
                )?;
                normalized.assets.composer_rim_texture = Some(relative);
            }
            for (slot_key, relative, bytes) in &validated_icons {
                write_theme_icon_asset_bytes(relative, bytes, &dir)?;
                normalized
                    .icons
                    .overrides
                    .insert(slot_key.clone(), ThemeIconSource::asset(relative.clone()));
            }
            normalized.validate()?;

            let path = dir.join("theme.json");
            let content = serde_json::to_string_pretty(&normalized)
                .context("failed to serialize theme definition")?;
            fs::write(&path, content)
                .with_context(|| format!("failed to write theme file {}", path.display()))?;
            cleanup_unused_icon_assets(&dir, &normalized)?;
            Ok(())
        })();

        if let Err(err) = copy_result {
            if !theme_existed {
                let _ = fs::remove_dir_all(&dir);
            }
            return Err(err);
        }

        Ok(normalized)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let dir = self.theme_dir(id);
        if !dir.exists() {
            bail!("theme `{id}` not found");
        }
        fs::remove_dir_all(&dir)
            .with_context(|| format!("failed to delete theme directory {}", dir.display()))?;
        Ok(())
    }

    fn theme_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn theme_json_path(&self, id: &str) -> PathBuf {
        self.theme_dir(id).join("theme.json")
    }
}

fn is_valid_theme_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn cleanup_unused_icon_assets(theme_dir: &Path, definition: &ThemeDefinition) -> Result<()> {
    let icons_dir = theme_dir.join("icons");
    let Ok(icons_meta) = fs::symlink_metadata(&icons_dir) else {
        return Ok(());
    };
    if icons_meta.file_type().is_symlink() || !icons_meta.is_dir() {
        return Ok(());
    }

    let retained: BTreeSet<&str> =
        definition.icons.overrides.values().filter_map(ThemeIconSource::as_asset_path).collect();

    let entries = fs::read_dir(&icons_dir)
        .with_context(|| format!("failed to read theme icons directory {}", icons_dir.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| {
            format!("failed to read entry under theme icons directory {}", icons_dir.display())
        })?;
        let file_type = entry.file_type().with_context(|| {
            format!("failed to inspect theme icon entry {}", entry.path().display())
        })?;
        if file_type.is_symlink() || !file_type.is_file() {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let relative = format!("icons/{file_name}");
        if validate_relative_icon_asset_path(&relative).is_err() {
            continue;
        }
        if retained.contains(relative.as_str()) {
            continue;
        }
        let target = resolve_theme_icon_asset_path(theme_dir, &relative)?;
        if target.parent() != Some(icons_dir.as_path()) {
            continue;
        }
        fs::remove_file(&target)
            .with_context(|| format!("failed to remove unused theme icon {}", target.display()))?;
    }

    if retained.is_empty() {
        let _ = fs::remove_dir(&icons_dir);
    }

    Ok(())
}
