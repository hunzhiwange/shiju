use super::Icon;
use iced::widget::image;
use once_cell::sync::Lazy;
use std::collections::HashMap;

const IMAGE_ASSETS: &[(Icon, &[u8])] = &[
    (Icon::Logo, include_bytes!("../../../../../assets/logo.png")),
    (Icon::AppFinder, include_bytes!("../../../../../assets/icons/app/finder.png")),
    (Icon::AppTerminal, include_bytes!("../../../../../assets/icons/app/terminal.png")),
    (Icon::AppTextMate, include_bytes!("../../../../../assets/icons/app/textmate.png")),
    (Icon::AppXcode, include_bytes!("../../../../../assets/icons/app/xcode.png")),
    (Icon::AppWindsurf, include_bytes!("../../../../../assets/icons/app/windsurf.png")),
    (Icon::AppHermes, include_bytes!("../../../../../assets/icons/app/hermes.png")),
];

pub(crate) fn image_asset_bytes(icon: Icon) -> Option<&'static [u8]> {
    IMAGE_ASSETS.iter().find_map(|&(candidate, bytes)| (candidate == icon).then_some(bytes))
}

static IMAGES: Lazy<HashMap<Icon, image::Handle>> = Lazy::new(|| {
    IMAGE_ASSETS.iter().map(|&(icon, bytes)| (icon, image::Handle::from_bytes(bytes))).collect()
});

pub fn get_image(icon: Icon) -> image::Handle {
    IMAGES.get(&icon).cloned().expect("Image missing in assets map")
}
#[cfg(test)]
#[path = "images_tests.rs"]
mod images_tests;
