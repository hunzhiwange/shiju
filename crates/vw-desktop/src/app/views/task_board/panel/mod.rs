use crate::app::{App, Message};
mod create;
mod create_ai;
mod logs_modal;
mod styles;
fn input(app: &App) -> desktop_task_board::panel::PanelView<'_> {
    desktop_task_board::panel::PanelView {
        app_theme: &app.appearance.app_theme,
        desktop_locale: app.general_settings.desktop_locale,
        project_path: app.board_project(),
        task_board_detail_tab: app.task_board.task_board_detail_tab,
        task_board_draft: &app.task_board.task_board_draft,
        task_board_viewing_logs: &app.task_board.task_board_viewing_logs,
        task_board_worktree_snapshot: &app.task_board.task_board_worktree_snapshot,
        task_board_logs_editor_id: &app.task_board.task_board_logs_editor_id,
        task_board_logs_context_menu_pos: app.task_board.task_board_logs_context_menu_pos,
        current_line_height: app.preview_state.current_line_height,
        task_board_logs_scroll_top_line: app.task_board.task_board_logs_scroll_top_line,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
        import: &app.task_board.import,
        catalog: desktop_task_board::import::Catalog::for_board(&app.task_board),
        task_board_import_editor: &app.task_board.task_board_import_editor,
        task_board_prompt_editor: &app.task_board.task_board_prompt_editor,
        task_board_logs_editor: &app.task_board.task_board_logs_editor,
        task_board_clear_prompt_after_create: app.task_board.task_board_clear_prompt_after_create,
        task_board_close_after_create: app.task_board.task_board_close_after_create,
        task_board_close_after_edit: app.task_board.task_board_close_after_edit,
        task_board_create_submit_success: app.task_board.task_board_create_submit_success,
        task_board_edit_submit_success: app.task_board.task_board_edit_submit_success,
        task_board_is_import_mode: app.task_board.task_board_is_import_mode,
        task_board_logs_context_menu_open: app.task_board.task_board_logs_context_menu_open,
    }
}
fn map(message: desktop_task_board::panel::PanelMessage) -> Message {
    match message {
        desktop_task_board::panel::PanelMessage::TaskBoard(m) => Message::TaskBoard(Box::new(m)),
        desktop_task_board::panel::PanelMessage::None => Message::None,
        desktop_task_board::panel::PanelMessage::Copy(s) => Message::CopyCode(s),
        desktop_task_board::panel::PanelMessage::Append(s) => {
            crate::app::components::text_editor_context_menu::text_context_message(
                desktop_ui_controls::text_editor_context_menu::TextContextEffect::Append(s),
            )
        }
        desktop_task_board::panel::PanelMessage::OpenUrl(s) => {
            crate::app::components::text_editor_context_menu::text_context_message(
                desktop_ui_controls::text_editor_context_menu::TextContextEffect::OpenUrl(s),
            )
        }
        desktop_task_board::panel::PanelMessage::Selection {
            session_id,
            message_idx,
            text_idx,
            text,
        } => Message::ChatMarkdownSelectionChanged {
            session_id: Box::new(session_id),
            message_idx,
            text_idx,
            text: text.map(Box::new),
        },
    }
}
pub(super) fn build_create_panel(app: &App) -> iced::Element<'_, Message> {
    if app.task_board.task_board_is_import_mode {
        build_panel(app, false, false)
    } else {
        create::view(app)
    }
}

#[cfg(test)]
pub fn build_task_panel(app: &App, edit: bool) -> iced::Element<'_, Message> {
    build_panel(app, edit, false)
}

pub(super) fn build_panel(app: &App, edit: bool, over_detail: bool) -> iced::Element<'_, Message> {
    use crate::app::components::system_settings_common::rounded_action_btn_style;
    use crate::app::message::TaskBoardMessage;
    use crate::app::state::TaskBoardDetailTab;
    use desktop_task_board::detail::Field;
    use desktop_task_model::TaskVersionField;
    use iced::widget::{button, column, row, text};

    let detail = app
        .task_board
        .task_board_viewing_logs
        .as_ref()
        .filter(|task| edit && app.task_board.task_board_editing_task_id.as_ref() == Some(&task.id))
        .and_then(|task| {
            if app.task_board.task_board_detail_tab == TaskBoardDetailTab::Logs {
                return None;
            }
            let catalogs = [
                Field::Labels,
                Field::Versions(TaskVersionField::Affected),
                Field::Versions(TaskVersionField::Release),
                Field::Modules,
            ]
            .into_iter()
            .map(|field| task_catalog(app, task, field));
            if over_detail {
                return Some(
                    column![task_flags(app, task)]
                        .extend(native_editor(app, task))
                        .extend(catalogs)
                        .extend(super::properties::task_editor(app, task))
                        .spacing(12)
                        .into(),
                );
            }
            let personal = app.board_project()
                .as_ref()
                .and_then(|path| app.task_board.personal_tasks.get(path))
                .is_some_and(|ids| ids.contains(&task.id));
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let actions = row![
                button(text(i18n.__(if personal {
                    "移出我的任务"
                } else {
                    "加入我的任务"
                })))
                .padding([8, 12])
                .style(rounded_action_btn_style)
                .on_press(Message::TaskBoard(Box::new(
                    TaskBoardMessage::TogglePersonalTask(task.id.clone())
                ))),
            ]
            .spacing(8);
            #[cfg(not(target_arch = "wasm32"))]
            let actions = actions.extend(super::modals::quick_actions::entry(app, &task.id));
            Some(
                column![actions.wrap(), task_flags(app, task)]
                    .extend(native_editor(app, task))
                    .extend(catalogs)
                    .extend(super::properties::task_editor(app, task))
                    .spacing(12)
                    .into(),
            )
        });
    let prompt = (if edit {
        app.task_board.task_board_detail_tab != TaskBoardDetailTab::Logs
    } else {
        !app.task_board.task_board_is_import_mode
    })
    .then(|| {
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        super::detail::prompt::form_editor(app, edit, 150.0, i18n.__("使用 Markdown 编写任务需求"))
    });
    desktop_task_board::panel::build_with_content(
        input(app),
        edit,
        move |message| match message {
            desktop_task_board::panel::PanelMessage::TaskBoard(TaskBoardMessage::CloseTaskLogs)
                if over_detail =>
            {
                TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Basic).into()
            }
            other => map(other),
        },
        detail,
        prompt,
    )
}
fn task_flags(app: &App, task: &desktop_task_model::Task) -> iced::Element<'static, Message> {
    use crate::app::components::system_settings_common::settings_field_label;
    use crate::app::message::TaskBoardMessage;
    use desktop_task_board::{detail::Event, work_views::TaskFlag};
    use iced::widget::{column, row};

    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let enabled = !task.deleted && !app.task_board.detail.write_pending();
    row(TaskFlag::ALL.map(|flag| {
        column![
            settings_field_label(i18n.__(flag.scope().label())),
            super::detail::property_rows::task_flag_select(
                i18n,
                flag,
                Some(flag.value(task)),
                enabled,
                move |value| { TaskBoardMessage::Detail(Event::SetTaskFlag(value)).into() },
            )
            .width(118),
        ]
        .spacing(4)
        .into()
    }))
    .spacing(8)
    .wrap()
    .into()
}

fn task_catalog<'a>(
    app: &'a App,
    task: &'a desktop_task_model::Task,
    field: desktop_task_board::detail::Field,
) -> iced::Element<'a, Message> {
    use crate::app::components::system_settings_common::*;
    use crate::app::message::TaskBoardMessage;
    use desktop_task_board::detail::Event;
    use iced::widget::{button, checkbox, column, container, row, scrollable, text};

    let board = &app.task_board;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    if let desktop_task_board::detail::Field::Versions(version) = field {
        let editable = !task.archived && !task.deleted && !board.detail.write_pending();
        let clear = button(text(i18n.__("清空")).size(12))
            .padding([6, 10])
            .style(rounded_action_btn_style)
            .on_press_maybe(
                (editable
                    && !task.version_ids(version).is_empty()
                    && board.task_release_save_in_progress.is_none())
                .then_some(TaskBoardMessage::Detail(Event::ClearReleases(version)).into()),
            );
        return column![
            row![settings_field_label(i18n.__(version.label())), clear]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            super::detail::property_rows::catalog_field(app, i18n, task, editable, field),
        ]
        .spacing(4)
        .into();
    }
    let modules = field == desktop_task_board::detail::Field::Modules;
    let (definitions, ids, pending, heading) = if modules {
        (
            board.task_modules.iter().map(|module| &module.definition).collect::<Vec<_>>(),
            board.task_board_draft.module_ids.as_ref().unwrap_or(&task.module_ids),
            board.task_module_save_in_progress,
            "模块",
        )
    } else {
        (
            board.task_labels.iter().collect(),
            board.task_board_draft.label_ids.as_ref().unwrap_or(&task.label_ids),
            board.task_label_save_in_progress,
            "标签",
        )
    };
    let editable =
        !task.archived && !task.deleted && !board.detail.write_pending() && pending.is_none();
    let choices = definitions
        .into_iter()
        .filter_map(|label| {
            let selected = ids.contains(&label.id);
            if label.archived && !selected {
                return None;
            }
            let id = label.id.clone();
            let label_text = if label.archived {
                format!("{} · {}", label.name, i18n.__("已归档"))
            } else {
                label.name.clone()
            };
            let checkbox = checkbox(selected).label(label_text).style(settings_checkbox_style);
            let checkbox = if editable {
                checkbox.on_toggle(move |selected| {
                    TaskBoardMessage::Detail(if modules {
                        Event::SetModule { id: id.clone(), selected }
                    } else {
                        Event::SetLabel { id: id.clone(), selected }
                    })
                    .into()
                })
            } else {
                checkbox
            };
            let color = crate::app::components::system_settings::task_settings::catalog::color_dot(
                super::detail::property_rows::label_color(label),
                9.0,
            );
            Some(row![color, checkbox].spacing(4).align_y(iced::Alignment::Center).into())
        })
        .collect::<Vec<iced::Element<'_, Message>>>();
    let clear = button(text(i18n.__("清空")).size(12))
        .padding([6, 10])
        .style(rounded_action_btn_style)
        .on_press_maybe(
            (editable && !ids.is_empty()).then_some(
                TaskBoardMessage::Detail(if modules {
                    Event::ClearModules
                } else {
                    Event::ClearLabels
                })
                .into(),
            ),
        );
    let header = row![settings_field_label(i18n.__(heading)), clear]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    column![
        header,
        container(
            scrollable(container(row(choices).spacing(8).wrap()).padding([0, 7]))
                .height(iced::Length::Shrink)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ))
        )
        .max_height(88),
    ]
    .spacing(4)
    .into()
}

#[cfg(test)]
mod tests;

fn native_editor(app: &App, task: &desktop_task_model::Task) -> Option<iced::Element<'static, Message>> {
    use crate::app::message::TaskBoardMessage;
    use desktop_task_board::draft::NativeEditor;
    use iced::widget::{button, row, text};
    let editor = app.task_board.native_editor.as_ref()?;
    if editor.scope.form != task.id { return None; }
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let id = task.id.clone();
    let context = NativeEditor::context(&editor.scope.backend);
    let key = &editor.scope.agent;
    let label = app
        .agents_settings
        .entries
        .iter()
        .find(|entry| &entry.key == key)
        .map_or(key.as_str(), |entry| entry.label.as_str());
    let agents = desktop_chat_input::input_panel::agent_models::Agents::fixed(
        key,
        i18n.__(label).to_owned(),
        Some(&editor.scope.backend),
    );
    let control = editor.picker.view_with_agents(
        context,
        i18n,
        "edit-task-native",
        Some(agents),
        move |action| Message::TaskBoard(Box::new(TaskBoardMessage::EditNative(id.clone(), action))),
    );
    let mut controls = row![control].spacing(8);
    let selected = &app.task_board.task_board_selected_tasks;
    if selected.len() > 1 && selected.contains(&task.id) {
        controls = controls.push(button(text(i18n.__("应用到已选的同执行者任务")))
            .padding([6, 10])
            .style(crate::app::components::system_settings_common::rounded_action_btn_style)
            .on_press_maybe(editor.picker.can_submit(context).then(|| Message::TaskBoard(Box::new(
                TaskBoardMessage::ApplyNativeToSelected(task.id.clone()))))));
    }
    Some(controls.wrap().into())
}
