use std::path::PathBuf;

use anyhow::{Context, Result};

use super::model::{ThemeChrome, ThemeDefinition};
use super::store::ThemeStore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveThemeSkin {
    pub theme_id: String,
    pub background_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
    pub chat_header_path: Option<PathBuf>,
    pub chat_body_path: Option<PathBuf>,
    pub chat_input_path: Option<PathBuf>,
    pub chrome: ThemeChrome,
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

        Self {
            theme_id: definition.id.clone(),
            background_path,
            cover_path,
            chat_header_path,
            chat_body_path,
            chat_input_path,
            chrome: definition.chrome.clone(),
        }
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

#[cfg(test)]
#[path = "active_tests.rs"]
mod active_tests;
