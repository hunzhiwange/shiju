use crate::message_measure::ChangePreview;
use crate::message_view::{
    assistant_body::change_card_turn,
    contracts::{change_total, open_change_card, show_change_card},
    render_snapshot::{Action, MessageViewSnapshot},
};
use desktop_chat_tools::{
    card_style::{change_pills, file_button_style, simplified_code_block_style},
    tools::apply_patch_preview::numbered_preview_lines,
};
use desktop_i18n::{I18n, chat::changed_files};
use desktop_session::session_gateway::changes::{
    CardAction, Load, SessionChangeCounts, SessionChangeCoverage,
};
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
use iced::{
    Alignment, Element, Fill, Theme,
    widget::{button, column, container, row, stack, text},
};

use crate::message_view::contracts::COLLAPSED_FILES;

fn counts<'a, M: 'static>(value: Option<SessionChangeCounts>) -> Element<'a, M> {
    if let Some(value) = value
        && let (Ok(adds), Ok(dels)) = (value.additions.try_into(), value.deletions.try_into())
    {
        return change_pills(adds, dels);
    }
    text("—").size(13).into()
}

fn preview<'a, M: 'static>(
    diff: Option<&str>,
    fallback: &'static str,
    i18n: I18n,
) -> Element<'a, M> {
    let mut lines = column![].spacing(1);
    let mut visible = 0;
    if let Some(diff) = diff {
        for (number, line) in numbered_preview_lines(diff).take(15) {
            if visible == 14 {
                lines = lines.push(text("…").size(12));
                break;
            }
            visible += 1;
            let marker = line.as_bytes()[0];
            let code = line.chars().take(180).collect::<String>();
            let body = row![
                text(number.to_string()).size(12).font(iced::Font::MONOSPACE).width(54),
                text(code).size(12).wrapping(text::Wrapping::None),
            ]
            .spacing(6);
            lines = lines.push(container(body).width(Fill).clip(true).padding([2, 6]).style(
                move |theme: &Theme| {
                    let palette = theme.extended_palette();
                    let color = match marker {
                        b'+' => palette.success.base.color,
                        b'-' => palette.danger.base.color,
                        _ => return container::Style::default(),
                    };
                    container::Style::default().background(color.scale_alpha(0.16))
                },
            ));
        }
    }
    if visible == 0 {
        let label = match diff {
            Some("") => "无文本差异",
            Some(_) => "变更详情不可用",
            None => fallback,
        };
        lines = lines.push(text(i18n.__(label)).size(13));
    }
    container(lines)
        .padding(10)
        .clip(true)
        .style(|theme: &Theme| {
            simplified_code_block_style(theme).background(theme.palette().background)
        })
        .into()
}

pub(crate) fn change_card<'a, M: Clone + 'static>(
    app: &MessageViewSnapshot<'a, M>,
    idx: usize,
) -> Option<Element<'a, M>> {
    let (ctx, changes) = app.changes.as_ref()?;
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
    let mut card = column![].spacing(6);
    if summary.coverage != SessionChangeCoverage::Complete {
        let label = match summary.coverage {
            SessionChangeCoverage::Unavailable => "变更记录不可用",
            _ => "仅显示部分变更",
        };
        card = card.push(text(i18n.__(label)).size(13));
    }
    let files = &summary.files;
    if !files.is_empty() {
        let total = change_total(files.iter().map(|f| f.counts));
        card = card.push(
            row![
                text(changed_files(i18n, files.len())).size(14).width(Fill),
                counts(total),
                button(text(i18n.__("查看变更")).size(13))
                    .padding([5, 10])
                    .style(rounded_action_btn_style)
                    .on_press(message(open_change_card(ctx, turn, None))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let expanded = changes.expanded(ctx, turn);
    for file in files.iter().take(if expanded { files.len() } else { COLLAPSED_FILES }) {
        let id = &file.file_id;
        let path = match &file.old_path {
            Some(old) if old != &file.path => format!("{old} → {}", file.path),
            _ => file.path.clone(),
        };
        let mut body = row![text(path).size(13).width(Fill)].spacing(6).align_y(Alignment::Center);
        if !file.detail_available {
            body = body.push(text(i18n.__("变更详情不可用")).size(12));
        }
        let file_button = button(body.push(counts(file.counts)))
            .padding([5, 8])
            .width(Fill)
            .style(file_button_style)
            .on_press(message(open_change_card(ctx, turn, Some(id))));
        let (diff, fallback) = match changes.preview(ctx, turn, id) {
            Some(Load::Ready(details)) => {
                (details.files.first().and_then(|d| d.unified_diff.as_deref()), "变更详情不可用")
            }
            Some(Load::Failed) => (None, "变更加载失败"),
            _ if !file.detail_available => (None, "变更详情不可用"),
            _ => (None, "正在加载变更"),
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
            content: preview(diff, fallback, i18n),
        };
        card = card.push(stack![file_button, Element::new(hover)]);
    }
    if files.len() > COLLAPSED_FILES {
        let label = if expanded { "收起" } else { "展开全部文件" };
        card = card.push(
            button(text(i18n.__(label)).size(13))
                .padding([5, 10])
                .style(rounded_action_btn_style)
                .on_press(message(CardAction::Toggle {
                    context: ctx.clone(),
                    turn: turn.to_owned(),
                })),
        );
    }
    Some(container(card).width(Fill).padding(10).style(simplified_code_block_style).into())
}
