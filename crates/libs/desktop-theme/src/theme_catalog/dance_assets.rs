use super::{ActiveThemeSkin, panel_surface::cached_panel_background_handle};
use iced::widget::image::Handle;
use std::sync::LazyLock;

// Older installed presets are left intact by the seeder. Fall back to the
// packaged choreography when a user still has the original five-file theme.
pub fn dance_sheets(skin: Option<&ActiveThemeSkin>, street: bool) -> [Handle; 2] {
    static STREET: LazyLock<[Handle; 2]> = LazyLock::new(|| {
        [
            Handle::from_bytes(
                include_bytes!("../../assets/presets/audition/breaker.webp").as_slice(),
            ),
            Handle::from_bytes(
                include_bytes!("../../assets/presets/audition/kicker.webp").as_slice(),
            ),
        ]
    });
    static STAGE: LazyLock<[Handle; 2]> = LazyLock::new(|| {
        [
            Handle::from_bytes(
                include_bytes!("../../assets/presets/qq-xuanwu/rose.webp").as_slice(),
            ),
            Handle::from_bytes(
                include_bytes!("../../assets/presets/qq-xuanwu/azure.webp").as_slice(),
            ),
        ]
    });
    let (names, fallback) = if street {
        (["breaker.webp", "kicker.webp"], &STREET)
    } else {
        (["rose.webp", "azure.webp"], &STAGE)
    };
    let root = skin.and_then(|s| s.background_path.as_deref()).and_then(|p| p.parent());
    std::array::from_fn(|i| {
        root.and_then(|dir| cached_panel_background_handle(&dir.join(names[i])))
            .unwrap_or_else(|| fallback[i].clone())
    })
}
