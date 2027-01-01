use crate::message_measure::ChangePreview;
use crate::message_view::{
    assistant_body::change_card_turn,
    contracts::{change_record_unavailable, change_total, open_change_card, show_change_card},
    render_snapshot::{Action, MessageViewSnapshot},
    styles::{fallback_glass_tokens, glass_card_surface_style, glass_elevated_surface_style},
};
use desktop_assets::assets::Icon;
use desktop_chat_tools::card_style::{chat_scroll_direction, is_dark_theme};
use desktop_i18n::{I18n, chat::changed_files};
use desktop_session::session_gateway::changes::{CardAction, Load, SessionChangeCounts};
use desktop_ui_controls::system_settings_common::{icon_svg, rounded_action_btn_style};
use iced::{
    Alignment, Background, Border, Color, Element, Fill, Length, Theme,
    widget::{
        Space, button, column, container, rich_text, row, scrollable, span, stack, svg, text,
    },
};

use crate::message_view::contracts::COLLAPSED_FILES;

fn counts<'a, M: 'static>(value: Option<SessionChangeCounts>, dark: bool) -> Element<'a, M> {
    let Some(value) = value else {
        return text("—").size(13).into();
    };
    let (green, red) = if dark {
        (Color::from_rgb8(53, 211, 121), Color::from_rgb8(255, 91, 85))
    } else {
        (Color::from_rgb8(12, 121, 66), Color::from_rgb8(186, 39, 37))
    };
    row![
        text(format!("+{}", value.additions)).size(13).color(green),
        text(format!("-{}", value.deletions)).size(13).color(red),
    ]
    .spacing(5)
    .into()
}

fn file_row_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = theme.palette().text;
    let background = match status {
        button::Status::Hovered => Some(ink.scale_alpha(0.08).into()),
        button::Status::Pressed => Some(ink.scale_alpha(0.13).into()),
        _ => None,
    };
    button::Style { background, text_color: ink, ..Default::default() }
}

pub(crate) fn change_card<'a, M: Clone + 'static>(
    app: &MessageViewSnapshot<'a, M>,
    idx: usize,
) -> Option<Element<'a, M>> {
    let (ctx, changes, render_preview) = app.changes.as_ref()?;
    let turn = change_card_turn(app.chat, app.chat_message_ids, idx)?;
    let i18n = I18n::new(app.desktop_locale);
    let message = |action| (app.emit)(Action::ChangeCard(action));
    let summary = match changes.summary(ctx, Some(turn))? {
        Load::Loading => return None,
        Load::Failed => return Some(text(i18n.__("变更加载失败")).size(13).into()),
        Load::Ready(summary) => summary,
    };
    if !show_change_card(summary.coverage, summary.files.len()) {
        return None;
    }
    let theme = app.theme();
    let dark = is_dark_theme(&theme);
    let muted = theme.palette().text.scale_alpha(0.72);
    let mut header = column![].spacing(4);
    let files = &summary.files;
    if change_record_unavailable(summary.coverage, files.len()) {
        header = header.push(text(i18n.__("变更记录不可用")).size(13).color(muted));
    }
    if !files.is_empty() {
        let total = change_total(files.iter().map(|f| f.counts));
        let icon =
            icon_svg(Icon::FileDiff, 20.0).style(move |_, _| svg::Style { color: Some(muted) });
        let badge = container(icon).center_x(40).center_y(40).style(move |theme: &Theme| {
            let tokens = fallback_glass_tokens(theme);
            let bg = if tokens.is_dark {
                Color::WHITE.scale_alpha(0.06)
            } else {
                Color::from_rgb8(15, 23, 42).scale_alpha(0.05)
            };
            container::Style {
                background: Some(Background::Color(bg)),
                border: Border { width: 1.0, color: tokens.hairline, radius: 10.0.into() },
                ..Default::default()
            }
        });
        header = header.push(
            row![
                badge,
                column![text(changed_files(i18n, files.len())).size(14), counts(total, dark)]
                    .spacing(2)
                    .width(Fill),
                button(text(i18n.__("查看变更")).size(13))
                    .padding([5, 10])
                    .style(rounded_action_btn_style)
                    .on_press(message(open_change_card(ctx, turn, None))),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    let header_divider = container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|theme: &Theme| {
            let tokens = fallback_glass_tokens(theme);
            container::Style {
                background: Some(Background::Color(tokens.hairline)),
                ..Default::default()
            }
        });
    let mut card = column![
        container(header).width(Fill).padding([10, 12]).style(|theme: &Theme| {
            container::Style::default().background(theme.palette().text.scale_alpha(0.03))
        }),
        header_divider,
    ];
    let expanded = changes.expanded(ctx, turn);
    for file in files.iter().take(if expanded { files.len() } else { COLLAPSED_FILES }) {
        let id = &file.file_id;
        let path = match &file.old_path {
            Some(old) if old != &file.path => format!("{old} → {}", file.path),
            _ => file.path.clone(),
        };
        let start = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
        let path = rich_text([
            span::<(), _>(path[..start].to_owned()).color(muted),
            span(path[start..].to_owned()),
        ])
        .size(13)
        .wrapping(text::Wrapping::WordOrGlyph)
        .width(Fill);
        let mut body = row![path].spacing(6).align_y(Alignment::Center);
        if !file.detail_available {
            body = body.push(text(i18n.__("变更详情不可用")).size(12));
        }
        let file_button = button(body.push(counts(file.counts, dark)))
            .padding([9, 12])
            .width(Fill)
            .style(file_row_style)
            .on_press(message(open_change_card(ctx, turn, Some(id))));
        // Only the current file owns a preview. Other rows still listen for hover.
        let preview = match changes.preview(ctx, turn, id) {
            Some(Load::Ready(details)) => Some((
                details.files.first().and_then(|d| d.unified_diff.as_deref()),
                "变更详情不可用",
            )),
            Some(Load::Failed) => Some((None, "变更加载失败")),
            Some(Load::Loading) | None => None,
        };
        let hover = ChangePreview {
            identity: (ctx.open_generation, turn.to_owned(), id.clone(), summary.revision),
            request: file.detail_available.then(|| {
                message(CardAction::Preview {
                    context: ctx.clone(),
                    turn: turn.to_owned(),
                    file: id.clone(),
                })
            }),
            content: preview.map(|(diff, fallback)| {
                let body = diff
                    .and_then(|patch| render_preview(&file.path, patch, dark))
                    .unwrap_or_else(|| {
                        let label = match diff {
                            Some("") => "无文本差异",
                            Some(_) => "变更详情不可用",
                            None => fallback,
                        };
                        container(text(i18n.__(label)).size(13)).padding(10).into()
                    });
                let title = container(
                    row![
                        text(file.path.clone())
                            .size(14)
                            .width(Fill)
                            .wrapping(text::Wrapping::WordOrGlyph),
                        counts(file.counts, dark),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([9, 16])
                .width(Fill)
                .style(move |theme: &Theme| {
                    container::Style::default()
                        .background(theme.palette().text.scale_alpha(if dark {
                            0.075
                        } else {
                            0.05
                        }))
                        .border(iced::border::rounded(iced::border::top(12)))
                });
                let lines = scrollable(body).direction(chat_scroll_direction()).width(Fill);
                container(column![title, lines])
                    .width(Fill)
                    .max_height(540)
                    .clip(true)
                    .style(|theme: &Theme| glass_elevated_surface_style(theme, 12.0))
                    .into()
            }),
        };
        let row = stack![file_button, Element::new(hover)];
        let emit = app.emit.clone();
        card = card.push(desktop_chat_tools::card_input::file_menu_area(
            row,
            file.path.clone(),
            move |request| emit(Action::FileMenu(request)),
        ));
    }
    if files.len() > COLLAPSED_FILES {
        let label = if expanded { "收起" } else { "展开全部文件" };
        card = card.push(
            container(
                button(text(i18n.__(label)).size(13))
                    .padding([5, 10])
                    .style(rounded_action_btn_style)
                    .on_press(message(CardAction::Toggle {
                        context: ctx.clone(),
                        turn: turn.to_owned(),
                    })),
            )
            .padding([6, 12]),
        );
    }
    Some(
        container(card)
            .width(Fill)
            .padding(1)
            .style(|theme: &Theme| glass_card_surface_style(theme, 12.0))
            .into(),
    )
}
