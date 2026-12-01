use crate::git_panel::messages::UiMessage;
use crate::git_panel::repository as domain;
use crate::page::Message;
use crate::page::ViewContext;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element};

fn input<'a>(app: &ViewContext<'a>) -> domain::Input<'a, Message> {
    domain::Input {
        i18n: desktop_i18n::I18n::new(app.desktop_locale),
        git_repository: &app.git.git_repository,
        repo_available: super::git_repo_path_for_app(app).is_some(),
        context_path: app.context_path.clone(),
        git_commit_in_progress: app.git.git_commit_in_progress,
        history_file: {
            let app = (*app).clone();
            Box::new(move |index, file| {
                super::diff_view::view_history_diff(&app, index, file).map(UiMessage::External)
            })
        },
    }
}
pub(super) fn toolbar<'a>(app: &ViewContext<'a>) -> Element<'a, Message> {
    let input = input(app);
    let controls = domain::toolbar(&input).map(super::view_messages::map);
    if input.git_repository.history || !input.repo_available {
        return controls;
    }

    let i18n = input.i18n;
    let summary: Element<'_, Message> = if app.git.git_diff_file_metas_loading
        || app.git.git_diff_file_metas_repo_path != app.repo_path
    {
        text(i18n.__("加载中")).size(12).style(settings_muted_text_style).into()
    } else {
        let files = &app.git.git_diff_file_metas;
        let (insertions, deletions) = files.iter().fold((0, 0), |(insertions, deletions), file| {
            (insertions + file.insertions, deletions + file.deletions)
        });
        let file_count = i18n
            .format("%u 个变更文件", &[files.len().into()])
            .expect("valid repository file count");
        row![
            text(file_count).size(12).style(settings_muted_text_style),
            text(format!("+{insertions}")).size(12).style(text::success),
            text(format!("-{deletions}")).size(12).style(text::danger),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    };

    column![container(summary).padding([0, 7]), controls].into()
}
pub(super) fn view<'a>(app: &ViewContext<'a>) -> iced::Element<'a, Message> {
    domain::view(input(app)).map(super::view_messages::map)
}
