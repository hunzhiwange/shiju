use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, danger_action_btn_style,
    primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_modal_card, settings_modal_header, settings_modal_overlay_with_escape,
    settings_muted_text_style, settings_text_input_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Id, Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

use crate::views::project::components::custom_sections::{
    CustomSectionModalMode, CustomSectionModalState,
};

pub const CUSTOM_SECTION_INPUT_ID: &str = "custom_section_modal_input";

pub fn custom_section_input_id() -> Id {
    Id::new(CUSTOM_SECTION_INPUT_ID)
}

#[derive(Clone, Debug)]
pub enum Event {
    NameChanged(String),
    Submit,
    Cancel,
}

pub fn with_custom_section_modal<'a, Message: Clone + 'static>(
    modal: Option<&'a CustomSectionModalState>,
    locale: config_ui::DesktopLocale,
    emit: impl Fn(Event) -> Message + Copy + 'a,
    root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(modal) = modal else {
        return root_content;
    };
    let i18n = I18n::new(locale);
    let cancel = emit(Event::Cancel);
    let submit = emit(Event::Submit);

    if let CustomSectionModalMode::ArchiveChats { chat_count, .. } = &modal.mode {
        let header = settings_modal_header(
            text(i18n.__("确认归档聊天")).size(20),
            settings_close_button(cancel.clone()),
        );
        let description = if *chat_count == 1 {
            i18n.format(
                "确定将分区「%s」中的 1 个聊天归档吗？归档后可在「已归档的聊天」中查看和恢复。",
                &[modal.name.as_str().into()],
            )
        } else {
            i18n.format(
                "确定将分区「%s」中的 %u 个聊天归档吗？归档后可在「已归档的聊天」中查看和恢复。",
                &[modal.name.as_str().into(), (*chat_count).into()],
            )
        }
        .expect("valid archive custom section chats template");
        let body = container(
            scrollable(
                container(text(description).size(13).style(settings_muted_text_style))
                    .padding([0, 7])
                    .width(Length::Fill),
            )
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .width(Length::Fill),
        )
        .max_height(150);
        let actions = row![
            Space::new().width(Length::Fill),
            button(text(i18n.__("取消")).size(13))
                .on_press(cancel.clone())
                .padding([9, 14])
                .style(rounded_action_btn_style),
            button(text(i18n.__("确认归档")).size(13))
                .on_press(submit)
                .padding([9, 14])
                .style(danger_action_btn_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let card = settings_modal_card(column![header, body, actions].spacing(16))
            .width(Length::Fixed(440.0));
        return settings_modal_overlay_with_escape(
            root_content,
            cancel,
            container(card).padding(12),
        );
    }

    let is_create = matches!(modal.mode, CustomSectionModalMode::Create { .. });
    let title = if is_create { i18n.__("新建分区") } else { i18n.__("重命名分区") };
    let submit_label = if is_create { i18n.__("创建分区") } else { i18n.__("确定") };
    let can_submit = !modal.name.trim().is_empty();

    let input = text_input(i18n.__("输入分区名称"), &modal.name)
        .id(custom_section_input_id())
        .on_input(move |value| emit(Event::NameChanged(value)))
        .on_submit_maybe(can_submit.then(|| submit.clone()))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fill);

    let mut header_block =
        column![
            settings_modal_header(text(title).size(20), settings_close_button(cancel.clone()),)
        ]
        .spacing(6);
    if is_create {
        header_block = header_block
            .push(text(i18n.__("随心整理聊天和项目")).size(13).style(settings_muted_text_style));
    }

    let actions = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .on_press(cancel.clone())
            .padding([9, 14])
            .style(rounded_action_btn_style),
        button(text(submit_label).size(13))
            .on_press_maybe(can_submit.then_some(submit))
            .padding([9, 14])
            .style(primary_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let card = settings_modal_card(column![header_block, input, actions].spacing(16))
        .width(Length::Fixed(440.0));
    settings_modal_overlay_with_escape(root_content, cancel, container(card).padding(12))
}

#[cfg(test)]
#[path = "custom_section_tests.rs"]
mod tests;
