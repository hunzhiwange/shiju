use crate::git_panel::left_panel as domain;
use crate::git_panel::messages::UiMessage;
use crate::page::Message;
use crate::page::ViewContext;
use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::selectable_readonly_text;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::alignment::Horizontal;
use iced::widget::{column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Font, Length, font};

#[cfg(test)]
pub(super) use domain::{CommitButtonState, CommitPanelState};
fn input<'a>(app: &ViewContext<'a>) -> domain::Input<'a> {
    domain::Input {
        desktop_locale: app.desktop_locale,
        show_git_diff_summary: app.git.show_git_diff_summary,
        git_commit_type: app.git.git_commit_type,
        git_commit_scope: &app.git.git_commit_scope,
        git_commit_message: &app.git.git_commit_message,
        git_commit_description_editor: &app.git.git_commit_description_editor,
        show_git_commit_description: app.git.show_git_commit_description,
        git_commit_in_progress: app.git.git_commit_in_progress,
        file_manager_refresh_frame: app.refresh_frame,
        any_selected: has_selected_changes(app),
    }
}
pub(super) fn has_selected_changes(app: &ViewContext) -> bool {
    !app.git.staged_files_selected.is_empty()
        || !app.git.staged_hunks_selected.is_empty()
        || !app.git.staged_lines_selected.is_empty()
        || !app.git.staged_old_lines_selected.is_empty()
}
#[cfg(test)]
pub(super) fn commit_panel_state(app: &ViewContext) -> CommitPanelState {
    domain::commit_panel_state(&input(app))
}
pub fn view<'a>(app: &ViewContext<'a>) -> Element<'a, Message> {
    const INLINE_HEADER_WIDTH: f32 = 360.0;

    let header = responsive({
        let app = (*app).clone();
        move |size| commit_header(&app, size.width < INLINE_HEADER_WIDTH).map(UiMessage::External)
    })
    .height(Length::Shrink);
    domain::view(&input(app), header.into()).map(super::view_messages::map)
}

fn commit_header<'a>(app: &ViewContext<'a>, narrow: bool) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let explanation = domain::mode_description(app.git.show_git_diff_summary);
    let title = i18n.__("提交所选变更");
    let guide_title = text(i18n.__(domain::COMMIT_HELP_TITLE))
        .size(14)
        .font(Font { weight: font::Weight::Bold, ..Font::DEFAULT });
    let guide_text = selectable_readonly_text(
        i18n.__(domain::COMMIT_HELP_TEXT),
        Length::Fill,
        Font::DEFAULT,
        &[],
        i18n,
    );
    let guide_body = scrollable(guide_text).height(200).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(7),
    ));
    let details = column![guide_title, guide_body].spacing(3);
    let title_controls = crate::page::help::settings_hover_help_label(
        i18n,
        title,
        text(title).size(14).wrapping(text::Wrapping::WordOrGlyph),
        i18n.__(explanation),
        details.into(),
    )
    .wrap()
    .vertical_spacing(2);
    let title_width = if narrow { Length::Shrink } else { Length::Fill };
    let header = row![container(title_controls).width(title_width), changes_summary(app, i18n)]
        .spacing(8)
        .align_y(Alignment::Center);
    if narrow {
        header.wrap().vertical_spacing(4).into()
    } else {
        header.into()
    }
}

fn changes_summary(app: &ViewContext<'_>, i18n: I18n) -> Option<Element<'static, Message>> {
    let repo_path = super::git_repo_path_for_app(app)?;
    if app.git.git_diff_file_metas_loading
        || app.git.git_diff_file_metas_repo_path.as_ref() != Some(&repo_path)
    {
        return Some(text(i18n.__("加载中")).size(12).style(settings_muted_text_style).into());
    }

    let files = &app.git.git_diff_file_metas;
    let (insertions, deletions) = files.iter().fold((0, 0), |(insertions, deletions), file| {
        (insertions + file.insertions, deletions + file.deletions)
    });
    let file_count =
        i18n.format("%u 个变更文件", &[files.len().into()]).expect("valid repository file count");
    let line_counts = row![
        text(format!("+{insertions}")).size(12).style(text::success),
        text(format!("-{deletions}")).size(12).style(text::danger),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    Some(
        row![text(file_count).size(12).style(settings_muted_text_style), line_counts]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(2)
            .align_x(Horizontal::Right)
            .into(),
    )
}

#[cfg(test)]
pub(crate) use domain::traverse_commit_focus;

pub(super) fn session_counts(
    counts: Option<vw_api_session::SessionChangeCounts>,
) -> Element<'static, desktop_workspace::workspace_state::ChangeAction> {
    if let Some(c) = counts
        && let (Ok(adds), Ok(dels)) = (c.additions.try_into(), c.deletions.try_into())
    {
        return desktop_chat_tools::card_style::change_pills(adds, dels);
    }
    text("—").size(13).into()
}
