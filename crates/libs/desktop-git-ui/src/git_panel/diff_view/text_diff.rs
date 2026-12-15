use iced::widget::{MouseArea, column, container, row, text};
use iced::{Background, Color, Element, Length};
use similar::{ChangeTag, TextDiff};

use crate::DiffTheme;
use super::{DiffMessage, DiffViewState, DiffRenderCtx};

#[derive(Debug, Clone)]
pub enum TextDiffMessage { Diff(DiffMessage), FileMenu(String), Toggle, Close }

use super::super::utils::{lang_for_file, render_line_content};
use super::{
    DiffSplitPaneTone, diff_highlight_enabled, diff_split_divider, diff_split_pane,
    diff_split_pane_with_background, diff_split_row, header, markers, selection,
    split_line_number_area, wrap_diff_row_with_context_menu,
};

/// Keep hunk coordinates even when the gateway omits unchanged sections.
pub(crate) fn patch_body<M: 'static>(
    path: &str,
    patch: &str,
    dark: bool,
    compact: bool,
) -> Option<Element<'static, M>> {
    use desktop_chat_tools::tools::apply_patch_preview::numbered_preview_lines;
    use markers::{LineMarkerKind, LineNumberTone};

    let theme = if dark { DiffTheme::Monokai } else { DiffTheme::GitHub };
    let (base, _, add, add_word, del, del_word, _, _) = super::super::utils::get_diff_colors(theme);
    let lang = lang_for_file(path);
    let mut lines = numbered_preview_lines(patch).peekable();
    lines.peek()?;
    let mut list = column![];
    for (index, (number, line)) in lines.enumerate() {
        if compact && index == 14 {
            list = list.push(text("…").size(12));
            break;
        }
        let (marker, tone, bg, word) = match line.as_bytes()[0] {
            b'+' => (LineMarkerKind::Add, LineNumberTone::Add, add, add_word),
            b'-' => (LineMarkerKind::Delete, LineNumberTone::Delete, del, del_word),
            _ => (LineMarkerKind::None, LineNumberTone::Neutral, base, base),
        };
        let code = &line[1..];
        let shortened;
        let code = if compact && let Some((end, _)) = code.char_indices().nth(180) {
            shortened = format!("{}…", &code[..end]);
            &shortened
        } else {
            code
        };
        let content = render_line_content(code, lang, theme, true, &[], bg, word);
        let number = markers::line_number_cell_with_tone(number.to_string(), tone);
        let number = if compact {
            container(number)
                .style(move |_| {
                    container::Style::default().background(Color::BLACK.scale_alpha(if dark {
                        0.25
                    } else {
                        0.04
                    }))
                })
                .into()
        } else {
            number
        };
        let selection = if compact {
            iced::widget::Space::new().into()
        } else {
            super::file_view::diff_line_select_spacer()
        };
        list = list.push(super::merged_line(
            marker,
            false,
            selection,
            number,
            container(content)
                .width(Length::Fill)
                .padding(if compact { [1, 7] } else { [0, 2] })
                .into(),
            bg,
        ));
    }
    Some(list.into())
}

pub fn change_preview<M: 'static>(
    path: &str,
    patch: &str,
    dark: bool,
) -> Option<Element<'static, M>> {
    patch_body(path, patch, dark, true)
}

pub fn view_custom_text_diff(
    state: &DiffViewState<'_>,
    render_ctx: &DiffRenderCtx<'_>,
    title: String,
    file: Option<String>,
    old_content: String,
    new_content: String,
    close_control: Option<Element<'static, TextDiffMessage>>,
    expanded: bool,
    effective_theme: DiffTheme,
    bg_default: Color,
    add_line_bg: Color,
    add_word_bg: Color,
    del_line_bg: Color,
    del_word_bg: Color,
) -> Element<'static, TextDiffMessage> {
    let file_key = file.clone().unwrap_or_else(|| title.clone());
    let lang = lang_for_file(&file_key);
    let diff = TextDiff::from_lines(&old_content, &new_content);

    let mut old_line: usize = 0;
    let mut new_line: usize = 0;
    let mut insertions: usize = 0;
    let mut deletions: usize = 0;

    let hover_color = Color::from_rgba8(255, 210, 0, 1.0);
    let hover_alpha: f32 = 0.22;
    let hover_mix: f32 = 0.22;
    let hover_tint = Color::from_rgba(hover_color.r, hover_color.g, hover_color.b, hover_alpha);

    let mut list = column![].spacing(0);

    for change in diff.iter_all_changes() {
        let tag = change.tag();

        match tag {
            ChangeTag::Insert => insertions = insertions.saturating_add(1),
            ChangeTag::Delete => deletions = deletions.saturating_add(1),
            ChangeTag::Equal => {}
        }

        if !expanded {
            continue;
        }

        let marker = match tag {
            ChangeTag::Insert => markers::LineMarkerKind::Add,
            ChangeTag::Delete => markers::LineMarkerKind::Delete,
            ChangeTag::Equal => markers::LineMarkerKind::None,
        };

        let old_idx = if matches!(tag, ChangeTag::Insert) { None } else { Some(old_line) };
        let new_idx = if matches!(tag, ChangeTag::Delete) { None } else { Some(new_line) };

        let raw = change.to_string();
        let content = raw.strip_suffix('\n').unwrap_or(raw.as_str());

        let event_is_old = matches!(tag, ChangeTag::Delete);
        let event_line = if event_is_old { old_idx.unwrap_or(0) } else { new_idx.unwrap_or(0) };
        let hovered = selection::is_diff_hovered(state, &file_key, event_line, event_is_old);

        let (line_bg, word_bg) = match tag {
            ChangeTag::Insert => {
                let lb = if hovered {
                    selection::mix_color(add_line_bg, hover_color, hover_mix)
                } else {
                    add_line_bg
                };
                let wb = if hovered {
                    selection::mix_color(add_word_bg, hover_color, hover_mix)
                } else {
                    add_word_bg
                };
                (lb, wb)
            }
            ChangeTag::Delete => {
                let lb = if hovered {
                    selection::mix_color(del_line_bg, hover_color, hover_mix)
                } else {
                    del_line_bg
                };
                let wb = if hovered {
                    selection::mix_color(del_word_bg, hover_color, hover_mix)
                } else {
                    del_word_bg
                };
                (lb, wb)
            }
            ChangeTag::Equal => {
                if hovered {
                    (hover_tint, hover_tint)
                } else {
                    (bg_default, bg_default)
                }
            }
        };

        let row_element: Element<'_, DiffMessage> = if state.merge_view {
            let selected =
                selection::is_diff_selected(state, render_ctx, &file_key, event_line, event_is_old);
            let marker_emphasis = hovered || selected;

            let line_num_area: Element<'_, DiffMessage> = if let Some((i, is_old, tone)) = old_idx
                .filter(|_| matches!(tag, ChangeTag::Delete))
                .map(|i| (i, true, markers::LineNumberTone::Delete))
                .or_else(|| {
                    new_idx.map(|i| {
                        (
                            i,
                            false,
                            if matches!(tag, ChangeTag::Insert) {
                                markers::LineNumberTone::Add
                            } else {
                                markers::LineNumberTone::Neutral
                            },
                        )
                    })
                }) {
                MouseArea::new(markers::line_number_cell_with_tone((i + 1).to_string(), tone))
                    .on_press(DiffMessage::DiffDragSelectStart(
                        file_key.clone(),
                        i,
                        is_old,
                        content.to_string(),
                    ))
                    .on_enter(DiffMessage::DiffDragSelectHover(
                        file_key.clone(),
                        i,
                        is_old,
                    ))
                    .into()
            } else {
                markers::empty_line_number_cell()
            };

            let content_row = render_line_content(
                content,
                lang,
                effective_theme,
                diff_highlight_enabled(state),
                &[],
                line_bg,
                word_bg,
            );

            let content_area: Element<'_, DiffMessage> =
                MouseArea::new(container(content_row).width(Length::Fill).padding([0, 2]))
                    .on_press(DiffMessage::DiffDragSelectStart(
                        file_key.clone(),
                        event_line,
                        event_is_old,
                        content.to_string(),
                    ))
                    .on_enter(DiffMessage::DiffDragSelectHover(
                        file_key.clone(),
                        event_line,
                        event_is_old,
                    ))
                    .into();

            let row = super::merged_line(
                marker,
                marker_emphasis,
                super::file_view::diff_line_select_spacer(),
                line_num_area,
                content_area,
                line_bg,
            );
            let row = if selected {
                container(row).style(|_| iced::widget::container::Style {
                    border: selection::selected_border(),
                    ..Default::default()
                }).into()
            } else {
                row
            };

            let wrapped = MouseArea::new(row)
                .on_enter(DiffMessage::DiffHoverEnter(
                    file_key.clone(),
                    event_line,
                    event_is_old,
                ))
                .on_exit(DiffMessage::DiffHoverExit(
                    file_key.clone(),
                    event_line,
                    event_is_old,
                ))
                .into();

            wrap_diff_row_with_context_menu(
                state,
                &file_key,
                event_line,
                event_is_old,
                content.to_string(),
                wrapped,
            )
        } else {
            let left_selected = old_idx
                .is_some_and(|i| selection::is_diff_selected(state, render_ctx, &file_key, i, true));
            let right_selected = new_idx.is_some_and(|i| {
                selection::is_diff_selected(state, render_ctx, &file_key, i, false)
            });
            let pane_emphasis = hovered || left_selected || right_selected;

            let left_num_area = split_line_number_area(
                &file_key,
                old_idx.map(|i| (i, true)),
                content,
                match tag {
                    ChangeTag::Delete => markers::LineNumberTone::Delete,
                    ChangeTag::Equal | ChangeTag::Insert => markers::LineNumberTone::Neutral,
                },
            );
            let right_num_area = split_line_number_area(
                &file_key,
                new_idx.map(|i| (i, false)),
                content,
                match tag {
                    ChangeTag::Insert => markers::LineNumberTone::Add,
                    ChangeTag::Equal | ChangeTag::Delete => markers::LineNumberTone::Neutral,
                },
            );

            let left_part: Element<'_, DiffMessage> = if let Some(i) = old_idx {
                let content_cell: Element<'_, DiffMessage> =
                    if matches!(tag, ChangeTag::Delete) || matches!(tag, ChangeTag::Equal) {
                        let row = render_line_content(
                            content,
                            lang,
                            effective_theme,
                            diff_highlight_enabled(state),
                            &[],
                            line_bg,
                            word_bg,
                        );
                        MouseArea::new(container(row).width(Length::Fill).padding([0, 2]))
                            .on_press(DiffMessage::DiffDragSelectStart(
                                file_key.clone(),
                                i,
                                true,
                                content.to_string(),
                            ))
                            .on_enter(DiffMessage::DiffDragSelectHover(
                                file_key.clone(),
                                i,
                                true,
                            ))
                            .into()
                    } else {
                        container(text("")).width(Length::Fill).into()
                    };

                let left_pane_padding =
                    if matches!(tag, ChangeTag::Delete) { [0, 1] } else { [0, 2] };

                diff_split_pane_with_background(
                    container(
                        row![left_num_area, content_cell]
                            .spacing(0)
                            .align_y(iced::Alignment::Center)
                            .width(Length::Fill),
                    )
                    .padding(left_pane_padding)
                    .into(),
                    line_bg,
                    pane_emphasis,
                )
            } else {
                diff_split_pane(
                    container(
                        row![left_num_area, container(text("")).width(Length::Fill)]
                            .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    DiffSplitPaneTone::Empty,
                    pane_emphasis,
                )
            };

            let right_part: Element<'_, DiffMessage> = if let Some(i) = new_idx {
                let content_cell: Element<'_, DiffMessage> =
                    if matches!(tag, ChangeTag::Insert) || matches!(tag, ChangeTag::Equal) {
                        let row = render_line_content(
                            content,
                            lang,
                            effective_theme,
                            diff_highlight_enabled(state),
                            &[],
                            line_bg,
                            word_bg,
                        );
                        MouseArea::new(container(row).width(Length::Fill).padding([0, 2]))
                            .on_press(DiffMessage::DiffDragSelectStart(
                                file_key.clone(),
                                i,
                                false,
                                content.to_string(),
                            ))
                            .on_enter(DiffMessage::DiffDragSelectHover(
                                file_key.clone(),
                                i,
                                false,
                            ))
                            .into()
                    } else {
                        container(text("")).width(Length::Fill).into()
                    };

                diff_split_pane_with_background(
                    container(
                        row![right_num_area, content_cell]
                            .spacing(0)
                            .align_y(iced::Alignment::Center)
                            .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    line_bg,
                    pane_emphasis,
                )
            } else {
                diff_split_pane(
                    container(
                        row![right_num_area, container(text("")).width(Length::Fill)]
                            .width(Length::Fill),
                    )
                    .padding([0, 2])
                    .into(),
                    DiffSplitPaneTone::Empty,
                    pane_emphasis,
                )
            };

            let row = container(diff_split_row([
                markers::line_marker_cell_emphasis(marker, pane_emphasis),
                left_part,
                diff_split_divider(),
                right_part,
            ]))
            .width(Length::Fill)
            .padding([0, 1])
            .style(move |_| iced::widget::container::Style {
                background: Some(Background::Color(line_bg)),
                ..Default::default()
            });

            let wrapped = MouseArea::new(row)
                .on_enter(DiffMessage::DiffHoverEnter(
                    file_key.clone(),
                    event_line,
                    event_is_old,
                ))
                .on_exit(DiffMessage::DiffHoverExit(
                    file_key.clone(),
                    event_line,
                    event_is_old,
                ))
                .into();

            wrap_diff_row_with_context_menu(
                state,
                &file_key,
                event_line,
                event_is_old,
                content.to_string(),
                wrapped,
            )
        };

        list = list.push(row_element);

        if old_idx.is_some() {
            old_line = old_line.saturating_add(1);
        }
        if new_idx.is_some() {
            new_line = new_line.saturating_add(1);
        }
    }

    let status = header::text_diff_status(&old_content, &new_content);
    let build = |more| {
        header::build_diff_header(title, status, insertions, deletions, close_control, more, expanded, Some(TextDiffMessage::Toggle))
    };
    let header = match file.filter(|path| !path.trim().is_empty()) {
        Some(path) => super::file_view::file_header::with_actions(
            desktop_i18n::I18n::new(state.desktop_locale),
            TextDiffMessage::FileMenu(path),
            |more| build(Some(more)),
        ),
        None => build(None),
    };

    if !expanded {
        return header;
    }

    let body: Element<'static, DiffMessage> = list.into();
    container(column![header, container(body.map(TextDiffMessage::Diff)).padding([0, 0])].spacing(0)).into()
}
