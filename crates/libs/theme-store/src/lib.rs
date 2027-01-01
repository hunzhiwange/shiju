mod assets;
mod pack;
mod store;

pub use assets::{
    MAX_THEME_ICON_BYTES, ThemeAssetKind, ThemeAssetSources, copy_theme_asset,
    copy_theme_icon_asset, relative_asset_name, resolve_theme_asset_path,
    resolve_theme_icon_asset_path, supported_image_extension, validate_relative_asset_name,
    validate_relative_icon_asset_path, validate_svg_icon_bytes,
};
pub use pack::{
    export_theme_definition_to_pack, export_theme_dir_to_pack, import_theme_pack_into_store,
};
pub use store::ThemeStore;

#[cfg(test)]
mod pack_tests;

#[cfg(test)]
mod assets_tests;

#[cfg(test)]
mod store_tests;
