use super::{App, Message};
use iced::{
    ContentFit, Element, Length, Rectangle,
    widget::{Space, container, image, responsive, row, stack},
};

const HEIGHT: f32 = 128.0;

use super::dance::{FRAMES, sprite};

fn step(tick: usize, right: bool) -> (usize, f32) {
    let t = tick % FRAMES;
    if right != (tick % (2 * FRAMES) >= FRAMES) {
        let phase = t % 24;
        return (phase.min(24 - phase), 0.0);
    }
    let approach = (t.min(FRAMES - 1 - t) as f32 / 30.0).min(1.0);
    let travel = approach * approach * (3.0 - 2.0 * approach);
    (t, travel)
}

pub(super) fn stage(app: &App, tick: usize) -> Element<'static, Message> {
    let sheets = desktop_theme::dance_sheets(app.appearance.active_theme_skin.as_ref(), true);
    let backdrop = app
        .appearance
        .active_theme_skin
        .as_ref()
        .and_then(|skin| skin.background_path.as_ref())
        .map(|path| path.with_file_name("floor.webp"))
        .map(image::Handle::from_path);
    responsive(move |size| {
        let width = size.width;
        let side = (width * 0.31).min(116.0);
        let actor = |right| {
            let (frame, travel) = step(tick, right);
            let x = (width * 0.17).max(side / 2.0);
            let center = x + (width * 0.5 - x) * travel;
            let left = if right { width - center } else { center } - side / 2.0;
            let sprite = sprite(&sheets[right as usize], frame).width(side).height(side);
            container(row![Space::new().width(left.max(0.0)), sprite])
                .width(Length::Fill)
                .height(HEIGHT)
                .align_y(iced::Bottom)
                .padding(iced::Padding::ZERO.bottom(if right { 12.0 } else { 5.0 }))
        };
        let mut scene = stack![].width(Length::Fill).height(HEIGHT).clip(true);
        if let Some(bg) = &backdrop {
            scene = scene.push(
                image(bg.clone())
                    .crop(Rectangle { x: 0, y: 450, width: 1920, height: 660 })
                    .content_fit(ContentFit::Fill)
                    .width(Length::Fill)
                    .height(HEIGHT),
            );
        }
        scene.push(actor(false)).push(actor(true)).into()
    })
    .height(HEIGHT)
    .into()
}

#[cfg(test)]
#[path = "street_tests.rs"]
mod tests;
