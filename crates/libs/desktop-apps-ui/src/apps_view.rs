use desktop_ui_controls::system_settings_common::{settings_panel_style, settings_modal_overlay};
use iced::{Element, Length};
use iced::widget::{container, column, scrollable};
pub fn view<'a, M: Clone + 'static>(header: Element<'a, M>, grid: Element<'a, M>, active_modal: Option<(Element<'a, M>, M)>) -> Element<'a, M> {
    let header_panel: Element<'a, M> =
        container(header).padding([18, 20]).width(Length::Fill).style(settings_panel_style).into();

    let grid_panel: Element<'a, M> = grid;

    let base_content: Element<'a, M> =
        container(column![header_panel, grid_panel].spacing(14).width(Length::Fill))
            .width(Length::Fill)
            .padding([18, 24])
            .into();

    let base_content: Element<'a, M> =
        scrollable(base_content).width(Length::Fill).height(Length::Fill).into();

    if let Some((modal, close_msg)) = active_modal {
        settings_modal_overlay(Some(base_content), close_msg, modal)
    } else {
        base_content
    }
}
