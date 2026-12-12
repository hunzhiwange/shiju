use super::Icon;
use iced::widget::image;
use once_cell::sync::Lazy;
use std::collections::HashMap;

static IMAGES: Lazy<HashMap<Icon, image::Handle>> = Lazy::new(|| {
    let mut m = HashMap::new();

    m.insert(
        Icon::Logo,
        image::Handle::from_bytes(include_bytes!("../../../../../assets/logo.png").as_slice()),
    );

    m.insert(
        Icon::AppFinder,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/finder.png").as_slice(),
        ),
    );

    m.insert(
        Icon::AppTerminal,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/terminal.png").as_slice(),
        ),
    );

    m.insert(
        Icon::AppTextMate,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/textmate.png").as_slice(),
        ),
    );

    m.insert(
        Icon::AppXcode,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/xcode.png").as_slice(),
        ),
    );

    m.insert(
        Icon::AppWindsurf,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/windsurf.png").as_slice(),
        ),
    );

    m.insert(
        Icon::AppHermes,
        image::Handle::from_bytes(
            include_bytes!("../../../../../assets/icons/app/hermes.png").as_slice(),
        ),
    );

    m
});

pub fn get_image(icon: Icon) -> image::Handle {
    IMAGES.get(&icon).cloned().expect("Image missing in assets map")
}
#[cfg(test)]
#[path = "images_tests.rs"]
mod images_tests;
