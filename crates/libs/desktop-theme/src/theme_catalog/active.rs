use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use desktop_assets::assets::{
    ActiveIconOverrides, IconOverrideEntry, clear_active_icon_overrides, set_active_icon_overrides,
};

use super::model::{ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons};
use super::presets::WINDOWS_XP_BLISS_THEME_ID;
use super::store::ThemeStore;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveThemeSkin {
    pub theme_id: String,
    pub background_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
    pub chat_header_path: Option<PathBuf>,
    pub chat_body_path: Option<PathBuf>,
    pub chat_input_path: Option<PathBuf>,
    pub sidebar_bg_path: Option<PathBuf>,
    pub composer_rim_texture_path: Option<PathBuf>,
    pub chrome: ThemeChrome,
    pub icons: ThemeIcons,
    pub icon_asset_paths: BTreeMap<String, PathBuf>,
}

impl ActiveThemeSkin {
    pub fn from_definition(store: &ThemeStore, definition: &ThemeDefinition) -> Self {
        let background_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.background.as_deref(),
        );
        let cover_path =
            absolute_asset_if_present(store, &definition.id, definition.assets.cover.as_deref());
        let chat_header_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.chat_header.as_deref(),
        );
        let chat_body_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.chat_body.as_deref(),
        );
        let chat_input_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.chat_input.as_deref(),
        );
        let sidebar_bg_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.sidebar_bg.as_deref(),
        );
        let composer_rim_texture_path = absolute_asset_if_present(
            store,
            &definition.id,
            definition.assets.composer_rim_texture.as_deref(),
        );

        let mut icon_asset_paths = BTreeMap::new();
        for (slot, source) in &definition.icons.overrides {
            if let ThemeIconSource::Asset { path } = source {
                match store.theme_icon_asset_path(&definition.id, path).filter(|p| p.is_file()) {
                    Some(resolved) => {
                        icon_asset_paths.insert(slot.clone(), resolved);
                    }
                    None => {
                        tracing::warn!(
                            target: "vw_desktop",
                            theme_id = %definition.id,
                            slot = %slot,
                            path = %path,
                            "theme icon asset is configured but file is missing or unsafe; skipping override"
                        );
                    }
                }
            }
        }

        if definition.assets.background.is_some() && background_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme background asset is configured but file is missing; degrading to no wallpaper"
            );
        }
        if definition.assets.chat_header.is_some() && chat_header_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme chat_header asset is configured but file is missing; degrading to no panel image"
            );
        }
        if definition.assets.chat_body.is_some() && chat_body_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme chat_body asset is configured but file is missing; degrading to no panel image"
            );
        }
        if definition.assets.chat_input.is_some() && chat_input_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme chat_input asset is configured but file is missing; degrading to no panel image"
            );
        }
        if definition.assets.sidebar_bg.is_some() && sidebar_bg_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme sidebar_bg asset is configured but file is missing; degrading to no sidebar texture"
            );
        }
        if definition.assets.composer_rim_texture.is_some() && composer_rim_texture_path.is_none() {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %definition.id,
                "theme composer_rim_texture asset is configured but file is missing; degrading to no rim texture"
            );
        }

        let mut chrome = definition.chrome.clone();
        if definition.id == WINDOWS_XP_BLISS_THEME_ID && chrome.panel_bg.as_deref() == Some("#f7f5ec") {
            chrome.panel_bg = Some("#ffffff".to_owned());
        }

        Self {
            theme_id: definition.id.clone(),
            background_path,
            cover_path,
            chat_header_path,
            chat_body_path,
            chat_input_path,
            sidebar_bg_path,
            composer_rim_texture_path,
            chrome,
            icons: definition.icons.clone(),
            icon_asset_paths,
        }
    }

    pub fn has_wallpaper_assets(&self) -> bool {
        self.background_path.is_some()
            || self.chat_header_path.is_some()
            || self.chat_body_path.is_some()
            || self.chat_input_path.is_some()
            || self.sidebar_bg_path.is_some()
    }
}

fn absolute_asset_if_present(
    store: &ThemeStore,
    theme_id: &str,
    relative: Option<&str>,
) -> Option<PathBuf> {
    let relative = relative?;
    let path = store.theme_asset_path(theme_id, relative);
    path.is_file().then_some(path)
}

pub fn resolve_active_theme_skin(store: &ThemeStore, theme_id: &str) -> Result<ActiveThemeSkin> {
    let definition = store
        .load(theme_id)
        .with_context(|| format!("failed to load theme `{theme_id}` for active skin"))?;
    Ok(ActiveThemeSkin::from_definition(store, &definition))
}

pub fn sync_active_theme_skin(
    active_custom_theme_id: Option<&str>,
    active_theme_skin: &mut Option<ActiveThemeSkin>,
) {
    let Some(theme_id) = active_custom_theme_id else {
        *active_theme_skin = None;
        return;
    };
    let Some(store) = super::theme_store_from_home() else {
        *active_theme_skin = None;
        return;
    };
    match resolve_active_theme_skin(&store, theme_id) {
        Ok(skin) => {
            *active_theme_skin = Some(skin);
        }
        Err(err) => {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %theme_id,
                error = %err,
                "failed to resolve active theme skin; clearing wallpaper cache"
            );
            *active_theme_skin = None;
        }
    }
}

pub fn clear_active_theme_skin(active_theme_skin: &mut Option<ActiveThemeSkin>) {
    *active_theme_skin = None;
}

pub fn sync_active_theme_icons(skin: Option<&ActiveThemeSkin>) {
    let Some(skin) = skin else {
        clear_active_icon_overrides();
        return;
    };

    if skin.icons.family.is_none() && skin.icons.overrides.is_empty() {
        clear_active_icon_overrides();
        return;
    }

    let mut entries = Vec::with_capacity(skin.icons.overrides.len());
    for (slot, source) in &skin.icons.overrides {
        match source {
            ThemeIconSource::Named { family, name } => {
                entries.push((
                    slot.clone(),
                    IconOverrideEntry::Named { family: family.clone(), name: name.clone() },
                ));
            }
            ThemeIconSource::Asset { path } => {
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = path;
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    use desktop_assets::assets::validate_custom_svg_bytes;

                    let Some(asset_path) = skin.icon_asset_paths.get(slot) else {
                        tracing::warn!(
                            target: "vw_desktop",
                            theme_id = %skin.theme_id,
                            slot = %slot,
                            path = %path,
                            "theme icon override file is unavailable; falling back to default icon"
                        );
                        continue;
                    };
                    match std::fs::read(asset_path) {
                        Ok(bytes) => match validate_custom_svg_bytes(&bytes) {
                            Ok(()) => {
                                entries
                                    .push((slot.clone(), IconOverrideEntry::CustomSvgBytes(bytes)));
                            }
                            Err(reason) => {
                                tracing::warn!(
                                    target: "vw_desktop",
                                    theme_id = %skin.theme_id,
                                    slot = %slot,
                                    path = %asset_path.display(),
                                    reason = %reason,
                                    "rejected invalid custom theme icon svg"
                                );
                            }
                        },
                        Err(err) => {
                            tracing::warn!(
                                target: "vw_desktop",
                                theme_id = %skin.theme_id,
                                slot = %slot,
                                path = %asset_path.display(),
                                error = %err,
                                "failed to read custom theme icon svg"
                            );
                        }
                    }
                }
            }
        }
    }

    let (overrides, diagnostics) =
        ActiveIconOverrides::from_entries(skin.icons.family.as_deref(), entries);
    for diagnostic in diagnostics {
        tracing::warn!(
            target: "vw_desktop",
            theme_id = %skin.theme_id,
            slot = %diagnostic.slot_key,
            reason = %diagnostic.reason,
            "theme icon override diagnostic"
        );
    }

    if overrides.is_empty() {
        clear_active_icon_overrides();
    } else {
        set_active_icon_overrides(overrides);
    }
}

#[cfg(test)]
#[path = "active_tests.rs"]
mod active_tests;
