use super::properties::{self, LeadPicker};
use crate::app::components::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_error_banner, settings_modal_card, settings_modal_header, settings_muted_text_style,
};
use crate::app::i18n::I18n;
use crate::app::project_order::ProjectList;
use crate::app::views::task_board::detail::property_rows;
use crate::app::workbench_projects::{Event, NEW_PROJECT_LEAD_INPUT, NewWorkProject};
use crate::app::{App, Message, Screen};
use desktop_assets::assets::Icon;
use desktop_task_board::work_views::WorkProjectProperty;
use desktop_ui_controls::system_settings_common::panels::settings_modal_overlay_with_escape;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};
use vw_api_project::WorkProjectPropertyChange;

pub(in crate::app) fn with_dialog<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(draft) = app
        .workbench_projects
        .new_project
        .as_ref()
        .filter(|_| ProjectList::Page(Screen::TaskBoard).is_visible(app))
    else {
        return base;
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = event(Event::NewProjectCancel);
    let header = settings_modal_header(
        text(i18n.__("新增项目")).size(19),
        (!draft.saving)
            .then(|| settings_close_button(close.clone()))
            .unwrap_or_else(|| iced::widget::Space::new().into()),
    );
    let directory =
        property_rows::value(property_rows::mark(Icon::FolderClosed), &draft.directory, false);
    let priority = editor(
        draft,
        WorkProjectProperty::Priority,
        i18n.__("优先级"),
        properties::priority_value(i18n, draft.properties.priority),
        186.0,
        || {
            properties::priority_options(i18n, draft.properties.priority, |priority| {
                change(WorkProjectPropertyChange::Priority(priority))
            })
        },
    );
    let lead = editor(
        draft,
        WorkProjectProperty::Lead,
        i18n.__("项目负责人"),
        properties::lead_value(app, i18n, draft.properties.lead.as_deref(), draft.member.as_ref()),
        246.0,
        || {
            properties::lead_picker(
                app,
                i18n,
                LeadPicker {
                    current: draft.properties.lead.as_deref(),
                    member: draft.member.as_ref(),
                    candidates: &[],
                    fallback_member: Some(&draft.fallback_member),
                    query: &draft.search,
                    input_id: NEW_PROJECT_LEAD_INPUT,
                },
                |lead| change(WorkProjectPropertyChange::Lead(lead)),
                |query| event(Event::NewProjectLeadSearch(query)),
            )
        },
    );
    let dates = [
        (WorkProjectProperty::StartDate, draft.properties.start_date),
        (WorkProjectProperty::DueDate, draft.properties.due_date),
    ]
    .map(|(field, date)| {
        editor(
            draft,
            field,
            i18n.__(properties::date_field_label(field)),
            properties::date_value(i18n, field, date),
            252.0,
            || {
                properties::date_options(
                    i18n,
                    field,
                    date,
                    draft.calendar_month,
                    change,
                    |offset| event(Event::NewProjectShiftCalendar(offset)),
                )
            },
        )
    });
    let fields = column![priority, lead].extend(dates).spacing(3);
    let footer = row![
        button(text(i18n.__("取消")).size(13))
            .padding([7, 12])
            .style(rounded_action_btn_style)
            .on_press_maybe((!draft.saving).then_some(close.clone())),
        button(text(i18n.__(if draft.saving { "保存中…" } else { "新增项目" })).size(13))
            .padding([7, 12])
            .style(primary_action_btn_style)
            .on_press_maybe((!draft.saving).then(|| event(Event::NewProjectSubmit))),
    ]
    .spacing(7);
    let mut content = column![header, container(directory).padding([2, 7]), fields,].spacing(13);
    if let Some(error) = &draft.error {
        content = content.push(settings_error_banner(i18n.__(error)));
    }
    let card = settings_modal_card(content.push(container(footer).align_right(Length::Fill)))
        .width(Length::Fill)
        .max_width(428);
    let escape = if draft.editor.is_some() { event(Event::NewProjectEdit(None)) } else { close };
    settings_modal_overlay_with_escape(base, escape, card)
}

fn editor<'a>(
    draft: &NewWorkProject,
    field: WorkProjectProperty,
    label: &'a str,
    value: Element<'a, Message>,
    menu_width: f32,
    options: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = draft.editor == Some(field);
    let value = row![
        text(label)
            .size(13)
            .style(settings_muted_text_style)
            .width(Length::FillPortion(2))
            .wrapping(text::Wrapping::WordOrGlyph),
        container(value).width(Length::FillPortion(3)),
        property_rows::mark(Icon::ChevronDown),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let trigger = property_rows::trigger(
        value,
        (!draft.saving).then(|| event(Event::NewProjectEdit((!open).then_some(field)))),
        open,
    );
    if open {
        property_rows::picker_popup(
            trigger,
            options(),
            menu_width,
            event(Event::NewProjectEdit(None)),
            false,
        )
    } else {
        trigger
    }
}

fn event(message: Event) -> Message {
    Message::WorkbenchProjects(Box::new(message))
}

fn change(value: WorkProjectPropertyChange) -> Message {
    event(Event::NewProjectProperty(value))
}
