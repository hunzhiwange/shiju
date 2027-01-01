mod acp_logos;
mod icon;
mod icon_actions;
mod icon_apps;
mod icon_canvas;
mod icon_files;
mod icon_registry;
mod icon_ui;
mod images;
pub(crate) mod named_icon_generated {
    include!(concat!(env!("OUT_DIR"), "/named_icon_generated.rs"));
}
mod named_icons;
mod provider_icons;
mod svg_icons;

pub use acp_logos::{AcpLogo, get_acp_logo};
pub use icon::Icon;
pub use icon_files::file_icon_for;
pub use icon_registry::{
    ActiveIconOverrides, IconOverrideDiagnostic, IconOverrideEntry, IconSlotDescriptor,
    MAX_CUSTOM_SVG_BYTES, active_icon_overrides, all_customizable_icon_slots,
    clear_active_icon_overrides, get_named_icon_svg, icon_for_slot_key, icon_slot_key,
    resolve_family_icon_handle, resolve_icon_handle, set_active_icon_overrides,
    validate_custom_svg_bytes,
};
pub use images::get_image;
pub use named_icons::{
    NamedIconFamily, canonical_named_icon_family, get_named_icon_image,
    get_named_icon_image_with_weight, named_icon_catalog, named_icon_family_json,
    named_icon_family_label,
};
pub use provider_icons::{find_provider_icon, get_provider_icon};
pub use svg_icons::get_icon;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
