use desktop_ui_controls::system_settings_common::{
    panels::settings_right_drawer_overlay, settings_modal_overlay,
};
use iced::widget::{container, row, stack};
use iced::{Element, Length, Theme};
#[derive(Clone, Copy)]
pub struct PageView {
    pub viewing_logs: bool,
    pub task_board_settings_modal_open: bool,
}

struct PageSlots<'a, M> {
    navigation: Option<Element<'a, M>>,
    board: Element<'a, M>,
    drag: Element<'a, M>,
    detail_panel: Option<Element<'a, M>>,
    settings: Option<Element<'a, M>>,
    context_closed: M,
    close_logs: M,
    close_settings: M,
}

fn build_view<'a, M: Clone + 'static>(app: PageView, slots: PageSlots<'a, M>) -> Element<'a, M> {
    let main_surface = row(slots.navigation.into_iter().chain([slots.board]))
        .width(Length::Fill)
        .height(Length::Fill);
    let main_mouse_area = iced::widget::mouse_area(main_surface).on_press(slots.context_closed);

    let base = container(main_mouse_area)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(task_board_container_style);

    let base = stack![base, slots.drag].into();
    let main_content = settings_right_drawer_overlay(
        base,
        slots.detail_panel.map(|panel| (slots.close_logs, container(panel).padding(16).into())),
    );

    if app.task_board_settings_modal_open {
        return settings_modal_overlay(
            Some(main_content),
            slots.close_settings,
            container(slots.settings.expect("visible settings slot")).padding(12),
        );
    }

    main_content
}

fn task_board_container_style(theme: &Theme) -> container::Style {
    container::Style { background: Some(theme.palette().background.into()), ..Default::default() }
}

/// Lazy content factories keep page assembly in the domain.
pub struct PageBuilders<'a, M> {
    pub navigation: Option<Element<'a, M>>,
    pub board: Box<dyn Fn() -> Element<'a, M> + 'a>,
    pub drag: Box<dyn Fn() -> Element<'a, M> + 'a>,
    pub detail: Box<dyn Fn() -> Element<'a, M> + 'a>,
    pub settings: Box<dyn Fn() -> Element<'a, M> + 'a>,
    pub context_closed: M,
    pub close_logs: M,
    pub close_settings: M,
}
pub fn assemble<'a, M: Clone + 'static>(
    input: PageView,
    builders: PageBuilders<'a, M>,
) -> Element<'a, M> {
    build_view(
        input,
        PageSlots {
            navigation: builders.navigation,
            board: (builders.board)(),
            drag: (builders.drag)(),
            detail_panel: input.viewing_logs.then(|| (builders.detail)()),
            settings: input.task_board_settings_modal_open.then(|| (builders.settings)()),
            context_closed: builders.context_closed,
            close_logs: builders.close_logs,
            close_settings: builders.close_settings,
        },
    )
}
