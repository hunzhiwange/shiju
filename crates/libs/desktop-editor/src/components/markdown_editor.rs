use desktop_ui_controls::system_settings_common::settings_text_editor;
use iced::widget::scrollable::Direction;
use iced::widget::{TextEditor, button, container, markdown, row, scrollable, text, text_editor};
use iced::{Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, highlighter};

mod formatting;
pub use formatting::{MarkdownFormat, perform_markdown_action};

mod preview;

fn span_color(html: &str) -> Option<u32> {
    let style = html.strip_prefix("<span style=")?.strip_suffix('>')?.trim();
    let style = style
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| style.strip_prefix('\'')?.strip_suffix('\''))?;
    let (property, value) = style.trim().trim_end_matches(';').split_once(':')?;
    if !property.trim().eq_ignore_ascii_case("color") {
        return None;
    }

    let value = value.trim();
    // The CSS parser also accepts bare hex strings, which are not CSS color names.
    if !value.starts_with('#')
        && (!value.bytes().all(|b| b.is_ascii_alphabetic())
            || value.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    let [r, g, b, alpha] = csscolorparser::parse(value).ok()?.to_rgba8();
    (alpha == 255).then_some(u32::from_be_bytes([0, r, g, b]))
}

pub use preview::{
    InlineStyles, PreviewDocument, Script, TaskToggle, inline_text, parse_preview, preview,
    selectable_markdown, selectable_preview,
};

pub fn is_markdown_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownViewMode {
    Edit,
    Preview,
    Split,
}

fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn source_editor<'a, Message: Clone + 'a>(
    content: &'a text_editor::Content,
    theme: &Theme,
    id: Option<iced::widget::Id>,
) -> TextEditor<'a, highlighter::Highlighter, Message> {
    let highlight_theme = if is_dark_theme(theme) {
        highlighter::Theme::Base16Ocean
    } else {
        highlighter::Theme::InspiredGitHub
    };
    let editor = settings_text_editor(content);
    let editor = match id {
        Some(id) => editor.id(id),
        None => editor,
    };
    editor.line_height(1.5).highlight_with::<highlighter::Highlighter>(
        highlighter::Settings { theme: highlight_theme, token: "md".into() },
        |highlight, _theme| {
            let mut format = highlight.to_format();
            if let Some(font) = &mut format.font {
                font.family = Font::DEFAULT.family;
            }
            format
        },
    )
}

fn preview_settings(settings: impl Into<markdown::Settings>) -> markdown::Settings {
    let mut settings = settings.into();
    settings.style.inline_code_font = Font::DEFAULT;
    settings.style.code_block_font = Font::DEFAULT;
    settings
}

fn mode_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    selected: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let background = if selected {
        match status {
            iced::widget::button::Status::Hovered => {
                Some(Background::Color(theme.palette().primary.scale_alpha(if is_dark {
                    0.24
                } else {
                    0.16
                })))
            }
            iced::widget::button::Status::Pressed => {
                Some(Background::Color(theme.palette().primary.scale_alpha(if is_dark {
                    0.30
                } else {
                    0.20
                })))
            }
            _ => Some(Background::Color(theme.palette().primary.scale_alpha(if is_dark {
                0.18
            } else {
                0.12
            }))),
        }
    } else {
        match status {
            iced::widget::button::Status::Hovered => Some(Background::Color(if is_dark {
                palette.background.weak.color.scale_alpha(0.82)
            } else {
                Color::WHITE.scale_alpha(0.92)
            })),
            iced::widget::button::Status::Pressed => Some(Background::Color(if is_dark {
                palette.background.strong.color.scale_alpha(0.88)
            } else {
                palette.background.weak.color.scale_alpha(0.94)
            })),
            _ => Some(Background::Color(Color::TRANSPARENT)),
        }
    };

    iced::widget::button::Style {
        background,
        text_color: if selected {
            theme.palette().primary
        } else {
            theme.palette().text.scale_alpha(0.86)
        },
        border: Border {
            radius: 999.0.into(),
            width: 1.0,
            color: if selected {
                theme.palette().primary.scale_alpha(if is_dark { 0.44 } else { 0.28 })
            } else if matches!(status, iced::widget::button::Status::Hovered) {
                palette.background.strong.color.scale_alpha(if is_dark { 0.72 } else { 0.16 })
            } else {
                Color::TRANSPARENT
            },
        },
        shadow: if selected {
            Shadow {
                color: theme.palette().primary.scale_alpha(if is_dark { 0.16 } else { 0.08 }),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 16.0,
            }
        } else {
            Shadow::default()
        },
        ..Default::default()
    }
}

pub fn mode_switch<'a, Message: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    mode: MarkdownViewMode,
    on_change: fn(MarkdownViewMode) -> Message,
) -> Element<'a, Message> {
    let btn = |label: &'static str, target: MarkdownViewMode| {
        let selected = mode == target;
        let b = button(text(i18n.__(label)).size(12)).padding([6, 12]);
        if selected {
            b.style(move |theme, status| mode_button_style(theme, status, selected))
        } else {
            b.style(move |theme, status| mode_button_style(theme, status, selected))
                .on_press(on_change(target))
        }
    };

    row![
        btn("编辑", MarkdownViewMode::Edit),
        btn("预览", MarkdownViewMode::Preview),
        btn("分屏", MarkdownViewMode::Split)
    ]
    .spacing(4)
    .into()
}

pub fn view<'a, Message, Viewer>(
    editor_content: &'a text_editor::Content,
    preview_content: &'a markdown::Content,
    theme: &Theme,
    viewer: &'a Viewer,
    mode: MarkdownViewMode,
    on_editor_action: fn(text_editor::Action) -> Message,
) -> Element<'a, Message>
where
    Message: Clone + 'static,
    Viewer: markdown::Viewer<'a, Message> + 'a,
{
    let editor =
        source_editor(editor_content, theme, None).on_action(on_editor_action).height(Length::Fill);

    let preview = markdown::view_with(preview_content.items(), preview_settings(theme), viewer);
    let preview = scrollable(preview)
        .direction(Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)))
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill);

    let panel_style = |theme: &Theme| iced::widget::container::Style {
        background: Some(theme.extended_palette().background.base.color.into()),
        border: Border {
            width: 1.0,
            color: theme.extended_palette().background.strong.color,
            radius: 10.0.into(),
        },
        ..Default::default()
    };

    match mode {
        MarkdownViewMode::Edit => {
            container(editor).width(Length::Fill).height(Length::Fill).style(panel_style).into()
        }
        MarkdownViewMode::Preview => container(preview)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10)
            .style(panel_style)
            .into(),
        MarkdownViewMode::Split => row![
            container(editor).width(Length::Fill).height(Length::Fill).style(panel_style),
            container(preview)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(10)
                .style(panel_style),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into(),
    }
}

#[cfg(test)]
#[path = "markdown_editor_tests.rs"]
mod markdown_editor_tests;
