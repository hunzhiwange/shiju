use super::request;
use crate::app::{App, Message};
use desktop_settings_cron::system_settings_cron::date_time::PickerEvent;
use desktop_task_board::detail::Operation;
use desktop_task_board::detail::time_tracking::{Draft, Editor, Event, FIRST_INPUT_ID, Overlay};
use iced::Task;

pub(super) fn update(app: &mut App, event: Event, editable: bool) -> Task<Message> {
    let state = &mut app.task_board.detail;
    let dismiss_overlay =
        matches!(event, Event::LogHelp(false) | Event::DatePicker(PickerEvent::Cancel));
    if state.write_pending() && !dismiss_overlay {
        return Task::none();
    }
    if matches!(event, Event::Close) {
        state.time_tracking_editor = None;
        return Task::none();
    }
    let Some(data) = state.data.as_ref().filter(|_| editable || dismiss_overlay) else {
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
                Event::LogHelp(open) => {
                    if matches!(editor.draft, Draft::Log(_)) {
                        editor.overlay = open.then_some(Overlay::LogHelp);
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
        state.hovered_work_log = None;
        state.time_tracking_editor = Some(editor);
        return iced::widget::operation::focus(FIRST_INPUT_ID);
    }
    Task::none()
}
