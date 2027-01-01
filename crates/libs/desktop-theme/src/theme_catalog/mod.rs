mod active;
mod assets;
mod chrome_style;
mod convert;
mod frosted_cache;
mod glass_tokens;
mod model;
mod overlay;
mod pack;
mod dance_assets;
pub use dance_assets::dance_sheets;
mod panel_surface;
mod presets;
mod resolve;
mod store;
mod variants;

pub use active::{
    ActiveThemeSkin, clear_active_theme_skin, resolve_active_theme_skin, sync_active_theme_icons,
    sync_active_theme_skin,
};
pub use assets::ThemeAssetSources;
pub use chrome_style::{
    ChromeStyleOverrides, DEFAULT_WALLPAPER_PANEL_ALPHA, input_surface_color, panel_surface_color,
    resolve_chrome_style, resolve_chrome_style_from_skin, resolve_chrome_style_from_theme,
};
pub use convert::to_iced_theme;
pub use frosted_cache::{
    FROSTED_CACHE_DIR_NAME, FROSTED_CACHE_MAX_MEMORY_ENTRIES, FROSTED_MAX_LONG_EDGE_PX,
    FrostedCacheKey, FrostedWallpaperResult, cached_frosted_handle_count,
    clear_frosted_memory_cache, frosted_cache_dir, lookup_cached_frosted_handle,
    prepare_frosted_wallpaper, prune_frosted_cache_dir,
};
pub use glass_tokens::{BALANCED_MAX_BLUR_RADIUS_PX, ResolvedGlassTokens, resolve_glass_tokens};
pub use model::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, ThemeAssets,
    ThemeChrome, ThemeDefinition, ThemeIconSource, ThemeIcons, ThemePaletteHex,
    WindowBackdropPreference,
};
pub use overlay::{
    builtin_overlay_exists, builtin_overlay_slug, delete_builtin_overlay, find_builtin_theme,
    load_builtin_overlay, overlay_theme_store, resolve_builtin_appearance,
    resolve_builtin_with_overlay, save_builtin_overlay, save_builtin_overlay_with_sources,
};
pub use pack::{
    export_theme_definition_to_pack, export_theme_dir_to_pack, import_theme_pack_into_store,
};
pub use panel_surface::{PanelImageFit, with_panel_background};
pub use presets::{
    AVA_WARFARE_DARK_THEME_ID, AVA_WARFARE_THEME_ID, COUNTER_STRIKE_DARK_THEME_ID,
    COUNTER_STRIKE_THEME_ID, CROSSFIRE_DARK_THEME_ID, CROSSFIRE_THEME_ID,
    DOTA1_ANCIENTS_DARK_THEME_ID, DOTA1_ANCIENTS_THEME_ID, DOTA2_MAP_DARK_THEME_ID,
    DOTA2_MAP_THEME_ID, EnsurePresetsReport, HONOR_OF_KINGS_DARK_THEME_ID, HONOR_OF_KINGS_THEME_ID,
    MONOCHROME_THEME_ID, NEED_FOR_SPEED_DARK_THEME_ID, NEED_FOR_SPEED_THEME_ID,
    OBSIDIAN_GLASS_THEME_ID, PORCELAIN_GLASS_THEME_ID, QQ_2009_DARK_THEME_ID, QQ_2009_THEME_ID,
    QQ_SPEED_DARK_THEME_ID, QQ_SPEED_THEME_ID, QQ_XUANWU_DARK_THEME_ID, QQ_XUANWU_THEME_ID,
    AUDITION_DARK_THEME_ID, AUDITION_THEME_ID,
    SHIJU_THEME_ID, TTPLAYER_CLASSIC_DARK_THEME_ID, TTPLAYER_CLASSIC_THEME_ID,
    WECHAT_DARK_THEME_ID, WECHAT_THEME_ID, WINDOWS_7_AERO_DARK_THEME_ID, WINDOWS_7_AERO_THEME_ID,
    WINDOWS_7_GLASS_DARK_THEME_ID, WINDOWS_7_GLASS_THEME_ID,
    WINDOWS_XP_BLISS_DARK_THEME_ID, WINDOWS_XP_BLISS_THEME_ID, WINDOWS_XP_CLASSIC_DARK_THEME_ID,
    WINDOWS_XP_CLASSIC_THEME_ID,
    bundled_preset_is_modified, ensure_bundled_presets, is_bundled_preset_id,
    list_bundled_preset_ids, restore_bundled_preset,
};
pub use resolve::{
    CUSTOM_THEME_PREFIX, config_value_for_theme, current_themes_root, custom_theme_id_from_config,
    find_custom_theme_id, resolve_app_appearance, resolve_app_theme_name, theme_store_from_home,
    themes_root,
};
pub use store::ThemeStore;
pub use variants::{ThemePair, adapt_theme, palette_for_mode, theme_pair};

#[cfg(any(test, feature = "test-support"))]
pub use resolve::set_test_themes_root;

#[cfg(test)]
#[path = "convert_tests.rs"]
mod convert_tests;

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod resolve_tests;

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod overlay_tests;

#[cfg(test)]
#[path = "presets_assets_tests.rs"]
mod presets_assets_tests;

#[cfg(test)]
#[path = "presets_tests.rs"]
mod presets_tests;
