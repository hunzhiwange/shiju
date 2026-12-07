use super::workspace::Message;
use desktop_editor::components::markdown_editor::selectable_markdown;
use desktop_i18n::I18n;
use desktop_skill_hub::skill_hub::PublicDetailMode;
use desktop_ui_controls::selectable_text::markdown_selection::selectable_readonly_text;
use iced::widget::{column, markdown};
use iced::{Element, Font, Length, Theme};

pub(super) fn view<'a>(
    text: &'a str,
    items: &'a [markdown::Item],
    mode: PublicDetailMode,
    theme: &Theme,
    i18n: I18n,
) -> Element<'a, Message> {
    if mode == PublicDetailMode::Markdown || items.is_empty() {
        // 分开两种视图的控件树，切换时重置选区。
        column![selectable_readonly_text(text, Length::Fill, Font::DEFAULT, &[], i18n)].into()
    } else {
        selectable_markdown(
            items,
            text,
            markdown::Settings::with_text_size(14, theme),
            i18n,
            |_| Message::None,
        )
    }
}
