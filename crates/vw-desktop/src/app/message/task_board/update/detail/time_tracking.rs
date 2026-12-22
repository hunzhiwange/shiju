use super::request;
use crate::app::{App, Message};
use desktop_settings_cron::system_settings_cron::date_time::PickerEvent;
use desktop_task_board::board::task_title;
use desktop_task_board::detail::Operation;
use desktop_task_board::detail::time_tracking::{Draft, Editor, Event, FIRST_INPUT_ID};
use desktop_task_board::work_log::Deletion;
use iced::Task;

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let dismiss_overlay = matches!(event, Event::DatePicker(PickerEvent::Cancel));
    if state.write_pending() && !dismiss_overlay {
        return Task::none();
    }
    if matches!(event, Event::Close) {
        state.time_tracking_editor = None;
        return Task::none();
    }
    if matches!(event, Event::CancelDelete) {
        state.deleting_work_log = None;
        return Task::none();
    }
    let Some(task) = &app.task_board.task_board_viewing_logs else {
        return Task::none();
    };
    let deleting = matches!(event, Event::RequestDelete(_) | Event::ConfirmDelete);
    let available = !task.deleted && (!task.archived || deleting);
    let Some(data) = state.data.as_ref().filter(|_| available || dismiss_overlay) else {
        return Task::none();
    };
    let tracking = &data.collaboration.time_tracking;
    let open = match event {
        Event::EditTracking => Some(Editor::tracking(tracking)),
        Event::AddLog => {
            let id = match ordered_id::ascending(ordered_id::Prefix::Message, None) {
                Ok(id) => id,
                Err(error) => return app.show_error_toast(error.to_string()),
            };
            Some(Editor::new_log(id))
        }
        Event::EditLog(id) => tracking
            .work_logs
            .iter()
            .find(|log| log.id == id && log.can_manage)
            .map(Editor::edit_log),
        Event::RequestDelete(id) => {
            if !state.has_time_tracking_dialog()
                && let Some(log) =
                    tracking.work_logs.iter().find(|log| log.id == id && log.can_manage)
            {
                state.toolbar = None;
                state.deleting_work_log =
                    Some(Deletion::new(task.id.clone(), task_title(task), log));
            }
            return Task::none();
        }
        Event::ConfirmDelete => {
            let Some(deletion) = &mut state.deleting_work_log else {
                return Task::none();
            };
            deletion.pending = true;
            let change = deletion.change();
            return request(app, Operation::DeleteWorkLog, Some(change));
        }
        edit => {
            let Some(editor) = state.time_tracking_editor.as_mut() else {
                return Task::none();
            };
            if matches!(
                edit,
                Event::Input(..) | Event::Description(_) | Event::RemainingMode(_) | Event::Save
            ) {
                editor.error = None;
            }
            match edit {
                Event::Input(field, value) => editor.draft.input(field, value),
                Event::Description(action) => {
                    if let Draft::Log(draft) = &mut editor.draft {
                        draft.description.perform(action);
                    }
                }
                Event::RemainingMode(mode) => {
                    if let Draft::Log(draft) = &mut editor.draft {
                        draft.remaining_mode = mode;
                    }
                }
                Event::OpenDatePicker(field) => editor.open_date_picker(field),
                Event::DatePicker(event) => editor.update_date_picker(event),
                Event::Save => {
                    let operation = match &editor.draft {
                        Draft::Tracking(_) => Operation::SaveTimeTracking,
                        Draft::Log(_) => Operation::SaveWorkLog,
                    };
                    match editor.draft.change() {
                        Ok(change) => return request(app, operation, Some(change)),
                        Err(error) => editor.error = Some(error),
                    }
                }
                _ => {}
            }
            return Task::none();
        }
    };

    if let Some(editor) = open {
        state.toolbar = None;
        state.time_tracking_editor = Some(editor);
        return iced::widget::operation::focus(FIRST_INPUT_ID);
    }
    Task::none()
}
