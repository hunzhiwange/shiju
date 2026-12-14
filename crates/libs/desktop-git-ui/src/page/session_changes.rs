use desktop_chat_tools::{
    card_style::file_button_style, tools::apply_patch_preview::numbered_preview_lines,
};
use desktop_i18n::{I18n, chat::changed_files};
use desktop_workspace::workspace_state::{ChangeAction, ChangePanel};
use iced::{
    Element, Fill, Theme,
    widget::{Id, button, column, container, row, scrollable, text},
};
use vw_api_session::{GatewaySessionChangeDetails, SessionChangeCoverage};

use super::{header::change_scopes, left_panel::session_counts};

pub fn session_scroll_ids(panel: &ChangePanel) -> (Id, Id) {
    let epoch = panel.epoch;
    (Id::from(format!("changes-{epoch}")), Id::from(format!("changes-header-{epoch}")))
}

pub fn session_view<'a>(
    i18n: I18n,
    panel: &'a ChangePanel,
    git: bool,
    details: Result<&'a GatewaySessionChangeDetails, &'static str>,
) -> Element<'a, ChangeAction> {
    let mut body = column![change_scopes(i18n, panel.session, git)].spacing(8).padding(7);
    let details = match details {
        Ok(details) => details,
        Err(label) => return body.push(text(i18n.__(label))).into(),
    };
    if details.coverage != SessionChangeCoverage::Complete {
        body = body.push(
            text(i18n.__(if details.coverage == SessionChangeCoverage::Partial {
                "仅显示部分变更"
            } else {
                "变更记录不可用"
            }))
            .size(13),
        );
    }
    let files = &details.files;
    if files.is_empty() {
        if details.coverage == SessionChangeCoverage::Complete {
            body = body.push(text(i18n.__("暂无变更")));
        }
        return body.into();
    }
    let total = desktop_chat_view::message_view::contracts::change_total(
        files.iter().map(|d| d.file.counts),
    );
    body = body.push(row![
        text(changed_files(i18n, files.len())).size(14).width(Fill),
        session_counts(total)
    ]);
    let index =
        files.iter().position(|d| Some(&d.file.file_id) == panel.selected.as_ref()).unwrap_or(0);
    let mut list = column![].spacing(5).padding([0, 7]);
    let (scroll_id, header_id) = session_scroll_ids(panel);
    for (i, item) in files.iter().enumerate() {
        let file = &item.file;
        let title = match &file.old_path {
            Some(old) if old != &file.path => format!("{old} → {}", file.path),
            _ => file.path.clone(),
        };
        let header = button(
            row![
                text(if i == index { "▾" } else { "▸" }),
                text(title).size(13).width(Fill),
                session_counts(file.counts)
            ]
            .spacing(5),
        )
        .padding([5, 8])
        .width(Fill)
        .style(file_button_style)
        .on_press(ChangeAction::File(file.file_id.clone()));
        let header = container(header).width(Fill);
        list = list.push(if i == index { header.id(header_id.clone()) } else { header });
        if i != index {
            continue;
        }
        let patch = item.unified_diff.as_deref().filter(|_| file.detail_available);
        let mut lines = numbered_preview_lines(patch.unwrap_or_default()).peekable();
        if lines.peek().is_none() {
            list = list.push(
                text(i18n.__(if patch == Some("") {
                    "无文本差异"
                } else {
                    "变更详情不可用"
                }))
                .size(13),
            );
        }
        for (number, line) in lines {
            let marker = line.as_bytes()[0];
            let content = row![
                text(number.to_string()).size(12).font(iced::Font::MONOSPACE).width(54),
                text(line).size(13).width(Fill),
            ]
            .spacing(6);
            list = list.push(container(content).width(Fill).padding([2, 6]).style(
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
    let scroll =
        scrollable(list).id(scroll_id).height(Fill).direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(7),
        ));
    body.push(scroll).height(Fill).into()
}
