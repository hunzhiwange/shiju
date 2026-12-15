use crate::git_panel::{
    diff_view::{
        file_view::{file_header, file_title_button},
        text_diff::patch_body,
    },
    panel::{GIT_FILE_CARD_GAP, is_dark_theme},
    utils::FileStatus,
};
use desktop_chat_view::message_view::contracts::{change_record_unavailable, change_total};
use desktop_i18n::{I18n, chat::changed_files};
use desktop_workspace::workspace_state::{ChangeAction, ChangePanel};
use iced::{
    Element, Fill, Theme,
    widget::{Id, column, container, row, scrollable, text},
};
use vw_api_session::{GatewaySessionChangeDetails, SessionChangeCoverage, SessionChangeStatus};

use super::{header::change_scopes, left_panel::change_counts};

pub fn session_scroll_ids(panel: &ChangePanel) -> (Id, Id) {
    let epoch = panel.epoch;
    (Id::from(format!("changes-{epoch}")), Id::from(format!("changes-header-{epoch}")))
}

pub fn session_view<'a>(
    i18n: I18n,
    theme: &Theme,
    panel: &'a ChangePanel,
    turns: Vec<(usize, &str)>,
    git: bool,
    details: Result<&'a GatewaySessionChangeDetails, &'static str>,
) -> Element<'a, ChangeAction> {
    let mut body = column![change_scopes(i18n, panel, turns, git)].spacing(10).padding(7);
    let details = match details {
        Ok(details) => details,
        Err(label) => return body.push(text(i18n.__(label))).into(),
    };
    let files = &details.files;
    if change_record_unavailable(details.coverage, files.len()) {
        body = body.push(text(i18n.__("变更记录不可用")).size(13));
    }
    if files.is_empty() {
        if details.coverage == SessionChangeCoverage::Complete {
            body = body.push(text(i18n.__("暂无变更")));
        }
        return body.into();
    }
    let total = change_total(files.iter().map(|d| d.file.counts));
    body = body.push(row![
        text(changed_files(i18n, files.len())).size(14).width(Fill),
        total
            .map(|c| change_counts(c.additions, c.deletions))
            .unwrap_or_else(|| text("—").size(12).into())
    ]);
    let index =
        files.iter().position(|d| Some(&d.file.file_id) == panel.selected.as_ref()).unwrap_or(0);
    let mut list = column![].spacing(GIT_FILE_CARD_GAP).width(Fill);
    let (scroll_id, header_id) = session_scroll_ids(panel);
    for (i, item) in files.iter().enumerate() {
        let file = &item.file;
        let status = match file.status {
            SessionChangeStatus::Added => FileStatus::Added,
            SessionChangeStatus::Deleted => FileStatus::Deleted,
            SessionChangeStatus::Modified => FileStatus::Modified,
            SessionChangeStatus::Renamed => FileStatus::Renamed,
        };
        let expanded = i == index && !panel.selected_collapsed;
        let title = file_title_button(
            &file.path,
            file.old_path.as_deref().filter(|old| *old != file.path.as_str()),
            status,
            file.counts.map(|c| (c.additions, c.deletions)),
            (status == FileStatus::Renamed).then(|| i18n.__("重命名")),
            None,
            Some(ChangeAction::File(file.file_id.clone())),
        );
        let header = file_header::with_actions(
            i18n,
            ChangeAction::FileMenu(file.path.clone()),
            |more| {
                let content = row![title, more].spacing(8).width(Fill).align_y(iced::Alignment::Center);
                file_header::view(content.into(), status, expanded)
            },
        );
        let header = if i == index {
            container(header).width(Fill).id(header_id.clone()).into()
        } else {
            header
        };
        if !expanded {
            list = list.push(header);
            continue;
        }
        let patch = item.unified_diff.as_deref().filter(|_| file.detail_available);
        let content = patch
            .and_then(|diff| patch_body(&file.path, diff, is_dark_theme(theme), false))
            .unwrap_or_else(|| {
                let label =
                    if patch == Some("") { "无文本差异" } else { "变更详情不可用" };
                text(i18n.__(label)).size(13).into()
            });
        list = list.push(column![header, content].width(Fill));
    }
    let scroll =
        scrollable(list).id(scroll_id).height(Fill).direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(7),
        ));
    body.push(scroll).height(Fill).into()
}
