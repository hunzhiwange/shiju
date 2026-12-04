use crate::board::{BoardView, ListCellEditor, task_selection_checkbox_style};
use crate::message::TaskBoardMessage;
use desktop_i18n::I18n;
use desktop_task_model::Task;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{checkbox, column, container, text, tooltip};
use iced::{Element, Font, Length};
use std::rc::Rc;

const SELECTION_COLUMN_WIDTH: u32 = 32;

pub(super) fn cell_editor<'a, 'view, M>(
    app: &'view BoardView<'a, M>,
) -> Option<&'view Rc<ListCellEditor<'a, M>>> {
    app.slots.list_cell_editor.as_ref().filter(|_| app.foreign_project_path.is_none())
}

pub(in crate::board) fn with_toolbar<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    body: impl Into<Element<'a, M>>,
    tasks: &[&'a Task],
    pending: bool,
) -> Element<'a, M> {
    let mut content = column![container(body).height(Length::Fill)]
        .width(Length::Fill)
        .height(Length::Fill)
        .spacing(6);
    if !tasks.is_empty() || pending {
        content = content.push((app.slots.list_bulk_toolbar)(tasks));
    }
    content.into()
}

pub(in crate::board) fn group_checkbox<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    tasks: &[&'a Task],
    selected: &mut Vec<&'a Task>,
    pending: bool,
) -> Element<'a, M> {
    if app.foreign_project_path.is_some() {
        return iced::widget::Space::new().into();
    }
    let mut ids = Vec::new();
    let before = selected.len();
    for &task in tasks.iter().filter(|task| app.task_selectable(task)) {
        ids.push(task.id.clone());
        if app.task_board_selected_tasks.contains(&task.id) {
            selected.push(task);
        }
    }
    selection_checkbox(I18n::new(app.desktop_locale), ids, selected.len() - before, pending, true)
}

pub(super) fn selection_control<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    i18n: I18n,
    task_ids: Vec<String>,
    selected_count: usize,
    pending: bool,
    is_group: bool,
) -> Element<'a, M> {
    container(selection_checkbox(i18n, task_ids, selected_count, pending, is_group))
        .center_x(SELECTION_COLUMN_WIDTH)
        .into()
}

pub(in crate::board) fn selection_checkbox<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    i18n: I18n,
    task_ids: Vec<String>,
    selected_count: usize,
    pending: bool,
    is_group: bool,
) -> Element<'a, M> {
    let enabled = !task_ids.is_empty() && !pending;
    let select = selected_count < task_ids.len();
    let mixed = selected_count > 0 && select;
    let mut control = checkbox(selected_count > 0)
        .size(16)
        .style(task_selection_checkbox_style)
        .on_toggle_maybe(enabled.then_some(move |_| {
            M::from(TaskBoardMessage::SetListTaskSelection {
                task_ids: task_ids.clone(),
                selected: select,
            })
        }));
    if mixed {
        control = control.icon(checkbox::Icon {
            font: Font::DEFAULT,
            code_point: '−',
            size: Some(14.0.into()),
            line_height: text::LineHeight::default(),
            shaping: text::Shaping::Basic,
        });
    }
    if enabled {
        let label = match (select, is_group) {
            (true, true) => i18n.__("全选"),
            (true, false) => i18n.__("选择"),
            (false, _) => i18n.__("取消选择"),
        };
        tooltip(control, text(label).size(12), tooltip::Position::Top)
            .gap(5)
            .padding(7)
            .style(tooltip_dark_style)
            .into()
    } else {
        control.into()
    }
}
