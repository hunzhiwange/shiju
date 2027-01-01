use std::path::{Path, PathBuf};

use iced::Theme;

use super::active::ActiveThemeSkin;
use super::convert::to_iced_theme;
use super::overlay::resolve_builtin_appearance;
use super::store::ThemeStore;

pub const CUSTOM_THEME_PREFIX: &str = "custom:";

#[cfg(any(test, feature = "test-support"))]
use std::cell::RefCell;

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static TEST_THEMES_ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub fn themes_root(home: impl AsRef<Path>) -> PathBuf {
    config_runtime_paths::home_config_dir(home).join("themes")
}

#[cfg(any(test, feature = "test-support"))]
pub fn set_test_themes_root(root: Option<PathBuf>) {
    TEST_THEMES_ROOT.with(|slot| {
        *slot.borrow_mut() = root;
    });
}

pub fn theme_store_from_home() -> Option<ThemeStore> {
    current_themes_root().map(ThemeStore::new)
}

pub fn current_themes_root() -> Option<PathBuf> {
    #[cfg(any(test, feature = "test-support"))]
    {
        if let Some(root) = TEST_THEMES_ROOT.with(|slot| slot.borrow().clone()) {
            return Some(root);
        }
    }

    let home = directories::UserDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))?;
    Some(themes_root(home))
}

pub fn resolve_app_theme_name(name: &str, store: Option<&ThemeStore>) -> Option<Theme> {
    resolve_app_appearance(name, store).map(|(theme, _)| theme)
}

/// Resolve palette and skin from the same version of the stored definition.
pub fn resolve_app_appearance(
    name: &str,
    store: Option<&ThemeStore>,
) -> Option<(Theme, Option<ActiveThemeSkin>)> {
    if let Some(theme) = Theme::ALL.iter().find(|theme| theme.to_string() == name).cloned() {
        let root = current_themes_root();
        return match resolve_builtin_appearance(&theme, root.as_deref()) {
            Ok(resolved) => Some(resolved),
            Err(err) => {
                tracing::warn!(
                    target: "vw_desktop",
                    theme = %name,
                    error = %err,
                    "failed to apply builtin theme overlay; falling back to iced builtin"
                );
                Some((theme, None))
            }
        };
    }

    let id = name.strip_prefix(CUSTOM_THEME_PREFIX)?;
    if id.is_empty() {
        return None;
    }
    let Some(store) = store else {
        tracing::warn!(
            target: "vw_desktop",
            theme = %name,
            "custom theme requested but theme store is unavailable"
        );
        return None;
    };

    match store.load(id) {
        Ok(definition) => match to_iced_theme(&definition) {
            Ok(theme) => Some((theme, Some(ActiveThemeSkin::from_definition(store, &definition)))),
            Err(err) => {
                tracing::warn!(
                    target: "vw_desktop",
                    theme_id = %id,
                    error = %err,
                    "failed to convert custom theme"
                );
                None
            }
        },
        Err(err) => {
            tracing::warn!(
                target: "vw_desktop",
                theme_id = %id,
                error = %err,
                "failed to load custom theme"
            );
            None
        }
    }
}

pub fn config_value_for_theme(theme: &Theme, custom_id: Option<&str>) -> String {
    if matches!(theme, Theme::Custom(_))
        && let Some(id) = custom_id.filter(|id| !id.is_empty())
    {
        return format!("{CUSTOM_THEME_PREFIX}{id}");
    }
    theme.to_string()
}

pub fn find_custom_theme_id(theme: &Theme, store: &ThemeStore) -> Option<String> {
    if !matches!(theme, Theme::Custom(_)) {
        return None;
    }
    let definitions = match store.list() {
        Ok(definitions) => definitions,
        Err(err) => {
            tracing::warn!(
                target: "vw_desktop",
                error = %err,
                "failed to list themes while resolving custom id"
            );
            return None;
        }
    };
    let target_name = theme.to_string();
    let target_palette = theme.palette();
    for definition in definitions {
        let Ok(candidate) = to_iced_theme(&definition) else {
            continue;
        };
        if candidate.to_string() == target_name && candidate.palette() == target_palette {
            return Some(definition.id);
        }
    }
    None
}

pub fn custom_theme_id_from_config(name: &str) -> Option<&str> {
    name.strip_prefix(CUSTOM_THEME_PREFIX).filter(|id| !id.is_empty())
}
