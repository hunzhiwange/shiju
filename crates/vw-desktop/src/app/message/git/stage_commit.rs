use super::{GitMessage, Source, shared};
use crate::app::{App, Message};
use desktop_git_ui::message_git::stage_commit::Effect;
use iced::Task;
pub(super) fn apply(app: &mut App, source: Source, effect: Effect) -> Task<Message> {
    match effect {
        Effect::StageAll(path) => {
            let client = source.client(app);
            Task::perform(async move {
                let client = client?;
                desktop_git_ui::message_git::shared::execute_stage_all_via_gateway(
                    &client, client.endpoint().tenant_scope(), path,
                ).await
            }, move |result| source.message(GitMessage::StageAllFinished(result)))
        }
        Effect::Commit { path, request, animate } => {
            let client = source.client(app);
            let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
            let task = Task::perform(async move {
                let client = client?;
                desktop_git_ui::message_git::shared::execute_selected_commit_via_gateway(
                    &client, client.endpoint().tenant_scope(), path, request,
                ).await.map_err(|error| i18n.__(&error).to_owned())
            }, move |result| source.message(GitMessage::CommitSelectedFinished(result)));
            if animate {
                Task::batch([task, shared::schedule_commit_button_animation_tick()])
            } else {
                task
            }
        }
        Effect::NotifyRaw(message) => {
            app.push_notification(message);
            Task::none()
        }
        Effect::InputError(message) => {
            app.set_localized_input_error(
                crate::app::i18n::input::ErrorField::General,
                message,
                vec![],
            );
            Task::none()
        }
        Effect::Error(error) => {
            app.input_feedback.error_message = Some(error);
            Task::none()
        }
        Effect::Notify { message, error } => {
            app.push_localized_notification(message, error.into_iter().map(Into::into).collect());
            Task::none()
        }
        Effect::Toast { success, message, error } => app.show_localized_toast(
            if success {
                crate::app::state::ToastKind::Success
            } else {
                crate::app::state::ToastKind::Error
            },
            message,
            error.into_iter().map(Into::into).collect(),
        ),
        Effect::RefreshAfterMutation => {
            source.after_mutation(app)
        }
        Effect::RefreshBranches => {
            if source.is_inline() {
                app.refresh_branches();
                #[cfg(not(target_arch = "wasm32"))]
                return crate::app::message::project::helpers::load_missing_project_time(app);
            }
            Task::none()
        }
    }
}
