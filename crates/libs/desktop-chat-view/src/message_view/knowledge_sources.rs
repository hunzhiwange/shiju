use super::thread_card::list_row_style;
use desktop_assets::assets::Icon;
use desktop_chat_tools::card_style::simplified_code_block_style;
use desktop_i18n::I18n;
use desktop_session::knowledge::{Operation, Source, Target};
use desktop_ui_controls::{
    single_line_label::SingleLineLabel,
    system_settings_common::{
        icon_svg, icons::icon_btn_svg_style, settings_close_button, settings_modal_header,
        settings_modal_layout, settings_modal_overlay_with_escape_and_backdrop_dismiss,
        settings_muted_text_style,
    },
};
use iced::{
    Alignment, Element, Fill, Theme,
    widget::{button, column, container, row, rule, text},
};

fn source_title(i18n: I18n, source: &Source) -> String {
    let title = source.title.trim();
    let title = if title.is_empty() { i18n.__("未命名") } else { title };
    format!("[{}] {title}", source.number)
}

pub(super) fn source_row(i18n: I18n, answer: &str, source: &Source) -> (String, Target) {
    (source_title(i18n, source), Target { answer: answer.to_owned(), source: source.clone() })
}

pub(super) fn card<'a, M: Clone + 'static>(
    i18n: I18n,
    answer: &str,
    sources: &[Source],
    emit: impl Fn(Operation) -> M,
) -> Element<'a, M> {
    let header = row![
        icon_svg(Icon::Journals, 16.).style(icon_btn_svg_style),
        text(i18n.__("参考资料")).size(14),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let mut list =
        column![container(header).width(Fill).padding([10, 14]).style(|theme: &Theme| {
            container::Style::default().background(theme.palette().text.scale_alpha(0.035))
        }),];
    for (index, source) in sources.iter().enumerate() {
        let (label, target) = source_row(i18n, answer, source);
        let content = row![
            SingleLineLabel::new(label, 14.),
            icon_svg(Icon::ChevronRight, 14.).style(icon_btn_svg_style),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        list = list.push(rule::horizontal(1)).push(
            button(content)
                .padding([11, 14])
                .width(Fill)
                .style(list_row_style(false, index + 1 == sources.len()))
                .on_press(emit(Operation::Open(target))),
        );
    }
    container(list).width(Fill).padding(1).style(simplified_code_block_style).into()
}

pub fn with_preview<'a, M: Clone + 'static>(
    root: Element<'a, M>,
    i18n: I18n,
    source: &Source,
    content: Option<&'a str>,
    close: M,
) -> Element<'a, M> {
    let title = column![
        text(i18n.__("参考资料")).size(13).style(settings_muted_text_style),
        text(source_title(i18n, source)).size(18).wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(4);
    let header = settings_modal_header(title, settings_close_button(close.clone()));
    let body = text(content.unwrap_or_else(|| i18n.__("加载中…")))
        .size(14)
        .wrapping(text::Wrapping::WordOrGlyph);
    let card = settings_modal_layout(header, body, None).width(Fill).max_width(700).max_height(560);
    settings_modal_overlay_with_escape_and_backdrop_dismiss(root, close, card)
}
