use crate::app::Message;
use iced::widget::pane_grid;

pub(crate) fn with_sidebar_divider<'a>(
    grid: pane_grid::PaneGrid<'a, Message>,
    on_resize: impl Fn(pane_grid::ResizeEvent) -> Message + 'a,
) -> pane_grid::PaneGrid<'a, Message> {
    const DIVIDER_WIDTH: f32 = 1.0;
    const DIVIDER_HIT_WIDTH: f32 = 18.0;

    grid.spacing(DIVIDER_WIDTH)
        .on_resize(DIVIDER_HIT_WIDTH - DIVIDER_WIDTH, on_resize)
        .style(|theme| {
            let mut style = pane_grid::default(theme);
            style.picked_split.width = 2.0;
            style.hovered_split.width = 2.0;
            style
        })
}
