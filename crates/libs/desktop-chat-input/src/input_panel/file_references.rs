use super::slice_message::Message;
use iced::widget::tooltip::Position;
use iced::widget::{button, container, mouse_area, row, text, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use desktop_assets::assets::{self, Icon};

#[derive(Debug, Clone, Copy)]
pub enum FileReferenceLocation {
    Line { line: usize },
    LineColumn { line: usize, column: usize },
    LineRange { start_line: usize, end_line: usize },
    Range { start_line: usize, start_column: usize, end_line: usize, end_column: usize },
}

#[derive(Debug, Clone)]
pub struct ParsedFileReference {
    pub path: String,
    pub location: Option<FileReferenceLocation>,
}

pub fn parse_file_reference(reference: &str) -> ParsedFileReference {
    fn parse_num(s: &str) -> Option<usize> {
        (!s.is_empty()).then_some(())?;
        s.parse::<usize>().ok()
    }

    if let Some((before_end_col, end_column_str)) = reference.rsplit_once(':')
        && let Some(end_column) = parse_num(end_column_str)
        && let Some((before_end_line, end_line_str)) = before_end_col.rsplit_once('-')
        && let Some(end_line) = parse_num(end_line_str)
        && let Some((before_start_col, start_column_str)) = before_end_line.rsplit_once(':')
        && let Some(start_column) = parse_num(start_column_str)
        && let Some((path, start_line_str)) = before_start_col.rsplit_once(':')
        && let Some(start_line) = parse_num(start_line_str)
        && !path.is_empty()
    {
        return ParsedFileReference {
            path: path.to_string(),
            location: Some(FileReferenceLocation::Range {
                start_line,
                start_column,
                end_line,
                end_column,
            }),
        };
    }

    if let Some((before_column, column_str)) = reference.rsplit_once(':')
        && let Some(column) = parse_num(column_str)
        && let Some((path, line_str)) = before_column.rsplit_once(':')
        && let Some(line) = parse_num(line_str)
        && !path.is_empty()
    {
        return ParsedFileReference {
            path: path.to_string(),
            location: Some(FileReferenceLocation::LineColumn { line, column }),
        };
    }

    if let Some((before_end_line, end_line_str)) = reference.rsplit_once('-')
        && let Some(end_line) = parse_num(end_line_str)
        && let Some((path, start_line_str)) = before_end_line.rsplit_once(':')
        && let Some(start_line) = parse_num(start_line_str)
        && !path.is_empty()
    {
        return ParsedFileReference {
            path: path.to_string(),
            location: Some(FileReferenceLocation::LineRange { start_line, end_line }),
        };
    }

    if let Some((path, line_str)) = reference.rsplit_once(':')
        && let Some(line) = parse_num(line_str)
        && !path.is_empty()
    {
        return ParsedFileReference {
            path: path.to_string(),
            location: Some(FileReferenceLocation::Line { line }),
        };
    }

    ParsedFileReference { path: reference.to_string(), location: None }
}

pub fn format_reference_location(
    i18n: desktop_i18n::I18n,
    location: FileReferenceLocation,
) -> String {
    match location {
        FileReferenceLocation::Line { line } => {
            desktop_i18n::__!(i18n, "第 %u 行", line).expect("valid file location template")
        }
        FileReferenceLocation::LineColumn { line, column } => {
            desktop_i18n::__!(i18n, "第 %u 行, 第 %u 列", line, column)
                .expect("valid file location template")
        }
        FileReferenceLocation::LineRange { start_line, end_line } => {
            desktop_i18n::__!(i18n, "第 %u-%u 行", start_line, end_line)
                .expect("valid file location template")
        }
        FileReferenceLocation::Range { start_line, start_column, end_line, end_column } => {
            desktop_i18n::__!(
                i18n,
                "第 %u 行, 第 %u 列 到 第 %u 行, 第 %u 列",
                start_line,
                start_column,
                end_line,
                end_column
            )
            .expect("valid file range template")
        }
    }
}

pub fn format_reference_location_compact(location: FileReferenceLocation) -> String {
    match location {
        FileReferenceLocation::Line { line } => line.to_string(),
        FileReferenceLocation::LineColumn { line, column } => format!("{}:{}", line, column),
        FileReferenceLocation::LineRange { start_line, end_line } => {
            format!("{}-{}", start_line, end_line)
        }
        FileReferenceLocation::Range { start_line, start_column, end_line, end_column } => {
            format!("{}:{}-{}:{}", start_line, start_column, end_line, end_column)
        }
    }
}

pub fn tooltip_dark_style(_theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba8(24, 24, 24, 0.96))),
        text_color: Some(Color::WHITE),
        border: Border { radius: 8.0.into(), width: 0.0, color: Color::TRANSPARENT },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.40),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn file_reference_style(theme: &Theme, is_hovered: bool) -> iced::widget::container::Style {
    let palette = theme.palette();
    let bg = if is_hovered { palette.primary.scale_alpha(0.14) } else { palette.text.scale_alpha(0.06) };
    iced::widget::container::Style {
        background: Some(Background::Color(bg)),
        border: Border { radius: 10.0.into(), ..Border::default() },
        text_color: Some(palette.text),
        ..Default::default()
    }
}

pub fn file_reference_card<'a>(
    i18n: desktop_i18n::I18n,
    file_path: String,
    is_hovered: bool,
) -> Element<'a, Message> {
    let icon = Icon::FileText;
    let file_path_for_display = file_path.clone();
    let file_path_for_delete = file_path;
    let parsed_ref = parse_file_reference(&file_path_for_display);

    let icon_svg = iced::widget::svg::Svg::<iced::Theme>::new(assets::get_icon(icon))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(move |theme: &Theme, _| iced::widget::svg::Style {
            color: Some(theme.palette().primary),
        });

    let file_name = std::path::Path::new(&parsed_ref.path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| parsed_ref.path.clone());

    let leading_icon: Element<'_, Message> = if is_hovered {
        button(
            container(
                iced::widget::svg::Svg::<iced::Theme>::new(assets::get_icon(Icon::X))
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0))
                    .style(|theme: &Theme, _| iced::widget::svg::Style {
                        color: Some(theme.palette().text.scale_alpha(0.72)),
                    }),
            )
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
        )
        .padding(0)
        .style(|theme: &Theme, status| {
            let p = theme.extended_palette();
            let bg = match status {
                iced::widget::button::Status::Hovered => {
                    Some(Background::Color(p.background.strong.color.scale_alpha(0.5)))
                }
                _ => None,
            };
            iced::widget::button::Style {
                background: bg,
                border: Border { radius: 4.0.into(), width: 0.0, color: Color::TRANSPARENT },
                text_color: theme.palette().text,
                ..Default::default()
            }
        })
        .on_press(Message::RemoveFileReference(file_path_for_delete.clone()))
        .into()
    } else {
        icon_svg.into()
    };

    let location_text = parsed_ref.location.map(format_reference_location_compact);

    let title = if let Some(location) = location_text {
        row![
            text(file_name).size(12),
            text(location).size(11).style(|theme: &Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().secondary.base.text),
            })
        ]
        .spacing(6)
        .align_y(Alignment::Center)
    } else {
        row![text(file_name).size(12)]
    };

    let content = row![leading_icon].spacing(6).align_y(Alignment::Center).push(title);

    let tooltip_location_text =
        parsed_ref.location.map(|location| format_reference_location(i18n, location));
    let tooltip_tip = container({
        let mut tip = iced::widget::column![
            text(format!("@{}", parsed_ref.path))
                .size(12)
                .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) })
        ]
        .spacing(2);

        if let Some(location) = tooltip_location_text {
            tip = tip.push(text(location).size(11).style(|_theme: &Theme| {
                iced::widget::text::Style { color: Some(Color::WHITE.scale_alpha(0.78)) }
            }));
        }

        tip
    })
    .style(tooltip_dark_style)
    .padding([6, 8]);

    let card = container(content)
        .padding([5.0, 8.0])
        .width(Length::Shrink)
        .style(move |theme: &Theme| file_reference_style(theme, is_hovered));

    tooltip(card, tooltip_tip, Position::Top).into()
}

pub fn extract_draft_file_mentions(draft: &session_ui_types::CollaborationDraft) -> Vec<String> {
    extract_file_mentions(&draft.file_scan_body())
}

pub fn extract_file_mentions(text: &str) -> Vec<String> {
    desktop_editor::components::input_mention_highlighter::mention_ranges(text)
        .into_iter()
        .filter_map(|range| {
            let mention = &text[range.start + 1..range.end];
            if mention.starts_with('"') {
                serde_json::from_str::<String>(mention).ok()
            } else {
                Some(mention.to_string())
            }
        })
        .collect()
}

pub fn render_file_references<'a>(
    i18n: desktop_i18n::I18n,
    file_mentions: &[String],
    hovered_index: Option<usize>,
) -> Element<'a, Message> {
    if file_mentions.is_empty() {
        return iced::widget::Space::new().height(Length::Fixed(0.0)).into();
    }

    let mut refs_row = row![].spacing(6);
    for (idx, file_path) in file_mentions.iter().enumerate() {
        let hovered = hovered_index == Some(idx);
        let card = file_reference_card(i18n, file_path.clone(), hovered);
        let card = mouse_area(card)
            .on_enter(Message::FileReferenceHoverChanged(Some(idx)))
            .on_exit(Message::FileReferenceHoverChanged(None));
        refs_row = refs_row.push(card);
    }
    container(refs_row.wrap()).width(Length::Fill).padding([4, 0]).into()
}

pub fn remove_file_reference(editor: &mut iced::widget::text_editor::Content, path: &str) {
    use desktop_editor::components::input_mention_highlighter::{file_mention, mention_ranges};
    use iced::widget::text_editor;
    let text = editor.text().to_string();
    let mention_pattern = file_mention(path);

    let mut new_text = text.clone();
    for mut range in mention_ranges(&text).into_iter().rev() {
        if text[range.clone()] != mention_pattern {
            continue;
        }
        range.end += text[range.end..]
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>();
        new_text.replace_range(range, "");
    }
    let new_text = new_text.trim();

    *editor = text_editor::Content::with_text(new_text);
    editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));

}
