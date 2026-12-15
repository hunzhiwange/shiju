use iced::widget::row;
use iced::{Element, Length};

use super::file_view::{file_header, file_title_button};
use crate::git_panel::utils::FileStatus;

pub(super) fn text_diff_status(before: &str, after: &str) -> FileStatus {
    match (before.is_empty(), after.is_empty()) {
        (true, false) => FileStatus::Added,
        (false, true) => FileStatus::Deleted,
        _ => FileStatus::Modified,
    }
}

pub(super) fn clean_diff_header_title(
    title: &str,
    plus_token: &str,
    minus_token: &str,
    insertions: usize,
    deletions: usize,
) -> String {
    let parts = title.split_whitespace();
    if insertions == 0 && deletions == 0 {
        return parts.collect::<Vec<_>>().join(" ");
    }

    let compact_stats = format!("{plus_token}{minus_token}");
    parts
        .filter(|part| {
            let token = part.trim_matches(['(', ')', '（', '）']);
            token != plus_token && token != minus_token && token != compact_stats
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn build_diff_header<Message: Clone + 'static>(
    title: String,
    status: FileStatus,
    insertions: usize,
    deletions: usize,
    close_control: Option<Element<'static, Message>>,
    fullscreen_button: Option<Element<'static, Message>>,
    expanded: bool,
    toggle: Option<Message>,
) -> Element<'static, Message> {
    let title = clean_diff_header_title(
        &title,
        &format!("+{insertions}"),
        &format!("-{deletions}"),
        insertions,
        deletions,
    );
    let counts = (insertions > 0 || deletions > 0).then_some((insertions as u64, deletions as u64));
    let title = file_title_button::<Message>(&title, None, status, counts, None, None, toggle);
    let content = row![title, fullscreen_button, close_control]
        .spacing(8)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center);
    file_header::view(content.into(), status, expanded)
}
