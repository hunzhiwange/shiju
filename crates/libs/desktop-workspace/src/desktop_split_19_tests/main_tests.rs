use crate::views::project::layout::main::{MainLayout, main_area};
use iced::widget::Space;

#[test]
fn main_area_builds_split_hidden_and_expanded_workspace_resources() {
    for (chat_fullscreen, resources_expanded, resources_width, show_resources, split_ratio) in [
        (false, false, None, false, 0.5),
        (false, false, None, true, 0.0),
        (false, false, None, true, 1.0),
        (false, false, Some(240.0), true, 0.6),
        (false, true, None, true, 0.5),
        (true, true, None, true, 0.5),
    ] {
        let element: iced::Element<'_, ()> = main_area(
            MainLayout { chat_fullscreen, resources_expanded, resources_width, split_ratio },
            Space::new().into(),
            show_resources.then(|| Space::new().into()),
            (),
            8.0,
        );
        std::hint::black_box(element);
    }
}
