use super::{Icon, icon_actions, icon_apps, icon_canvas, icon_files, icon_ui};
use iced::widget::svg;
use once_cell::sync::Lazy;
use std::collections::HashMap;

static ICONS: Lazy<HashMap<Icon, svg::Handle>> = Lazy::new(|| {
    let mut m = HashMap::new();
    icon_actions::register_icons(&mut m);
    icon_ui::register_icons(&mut m);
    icon_canvas::register_icons(&mut m);
    icon_files::register_icons(&mut m);
    icon_apps::register_icons(&mut m);
    m
});

pub fn get_icon(icon: Icon) -> svg::Handle {
    if let Some(handle) = super::icon_registry::resolve_icon_handle(icon) {
        return handle;
    }
    ICONS.get(&icon).cloned().expect("Icon missing in assets map")
}
#[cfg(test)]
#[path = "svg_icons_tests.rs"]
mod svg_icons_tests;
