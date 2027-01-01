use desktop_config::config_cron_jobs::{
    add_cron_job_async, delete_cron_job_async, delete_cron_jobs_async, load_cron_job_runs_async,
    set_cron_job_enabled_async, set_cron_jobs_enabled_async,
    update_cron_job_async,
};
use crate::state::{
    CronAddJobType, CronAddScheduleKind, CronEditorPicker, CronEditorPickerAction, CronEditorTab,
    CronDeleteTarget, CronEditorReference, CronExecutionCatalog, CronFrequency, CronJobDraft, CronSettingsTab, ValidityAction,
    ValidityEndpoint, ValidityPicker, shift_month,
};
use super::messages::Message;
use desktop_config::ConfigAccess;
use desktop_chat_input::input_panel::execution_model_picker::{Action as ModelAction, Agent as ModelAgent};
use gateway_cron::AcpModelSource;
use iced::Task;
use iced::widget::text_editor;
use super::cron_support::*;
pub use super::cron_support::schedule_request;

use super::messages::SettingsMessage;
use crate::message::{HistoryMessage, ListMessage};

fn update_validity(draft: &mut CronJobDraft, action: ValidityAction) {
    use chrono::Datelike;

    let mut schedule = draft.effective_schedule();
    if !schedule.rule.allows_validity() {
        return;
    }
    let open = matches!(draft.editor_picker, Some(CronEditorPicker::Validity(_)));
    if action == ValidityAction::Toggle {
        draft.editor_picker =
            (!open).then(|| CronEditorPicker::Validity(ValidityPicker::new(&schedule)));
        draft.editor_picker_query.clear();
        return;
    }
    let Some(CronEditorPicker::Validity(mut picker)) = draft.editor_picker else {
        return;
    };
    match action {
        ValidityAction::Navigate(months) => {
            if let Some(month) = shift_month(picker.month, months) {
                picker.month = month;
            }
        }
        ValidityAction::Focus(endpoint) => {
            picker.endpoint = endpoint;
            let date = match endpoint {
                ValidityEndpoint::Start => picker.start,
                ValidityEndpoint::End => picker.end,
            };
            if let Some(date) = date {
                picker.month = date.with_day(1).unwrap();
            }
        }
        ValidityAction::Pick(date) => {
            let endpoint = picker.endpoint;
            picker.set_boundary(endpoint, Some(date));
            if endpoint == ValidityEndpoint::Start {
                picker.endpoint = ValidityEndpoint::End;
            }
        }
        ValidityAction::Clear(endpoint) => {
            picker.set_boundary(endpoint, None);
            picker.endpoint = endpoint;
        }
        ValidityAction::NoExpiry | ValidityAction::Confirm => {
            if action == ValidityAction::NoExpiry {
                picker.start = None;
                picker.end = None;
            }
            if !picker.is_ordered() {
                return;
            }
            let start_changed = picker.start != schedule.boundary_date(false);
            let end_changed = picker.end != schedule.boundary_date(true);
            if start_changed {
                schedule.start_date = Some(picker.start);
            }
            if end_changed {
                schedule.end_date = Some(picker.end);
            }
            draft.editor_picker = None;
            if start_changed || end_changed {
                draft.schedule_draft = Some(schedule);
                invalidate_schedule(draft);
            }
            return;
        }
        ValidityAction::Toggle => return,
    }
    draft.editor_picker = Some(CronEditorPicker::Validity(picker));
}

pub fn update(app: &mut Inputs<'_>, message: SettingsMessage) -> Task<Message> {
    if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
        match &message {
            SettingsMessage::CronEditorSaveCompleted { .. }
            | SettingsMessage::CronJobMutationCompleted(_)
            | SettingsMessage::CronJobsLoaded(_)
            | SettingsMessage::CronList(ListMessage::DeleteCompleted(_) | ListMessage::RunAccepted(_, _))
            | SettingsMessage::CronSchedulePreviewLoaded { .. } => {}
            _ => return Task::none(),
        }
    }
    match message {
        SettingsMessage::CronList(action) => update_list(app, action),
        SettingsMessage::CronEditorTabSelected { editing, tab } => {
            let state = &mut app.cron_settings;
            let draft = if editing && state.editing_job_id.is_some() {
                &mut state.edit_draft
            } else if !editing && state.show_add_modal && state.editing_job_id.is_none() {
                &mut state.add_draft
            } else {
                return Task::none();
            };
            if draft.editor_tab == tab {
                return Task::none();
            }
            draft.editor_tab = tab;
            draft.editor_picker = None;
            draft.editor_picker_query.clear();
            state.date_time_picker = None;
            iced::widget::operation::snap_to(
                crate::system_settings_cron::EDITOR_SCROLL_ID,
                iced::widget::operation::RelativeOffset::START,
            )
        }
        SettingsMessage::CronEditorPickerChanged { editing, action } => {
            let state = &mut app.cron_settings;
            let draft = if editing && state.editing_job_id.is_some() {
                &mut state.edit_draft
            } else if !editing && state.show_add_modal && state.editing_job_id.is_none() {
                &mut state.add_draft
            } else {
                return Task::none();
            };
            if draft.submitting || draft.editor_tab != CronEditorTab::Basic {
                return Task::none();
            }
            let previous_picker = draft.editor_picker;
            if let CronEditorPickerAction::Validity(action) = &action {
                state.date_time_picker = None;
                update_validity(draft, *action);
                return Task::none();
            }
            let repeat_open = matches!(draft.editor_picker, Some(CronEditorPicker::Repeat { .. }));
            let schedule_picker_open =
                repeat_open || matches!(draft.editor_picker, Some(CronEditorPicker::Validity(_)));
            let schedule_action = matches!(
                &action,
                CronEditorPickerAction::ToggleRepeat
                    | CronEditorPickerAction::RepeatSelected(_)
                    | CronEditorPickerAction::RepeatFocused(_)
            ) || (schedule_picker_open
                && matches!(&action, CronEditorPickerAction::Close));
            let project_open = draft.editor_picker == Some(CronEditorPicker::Project);
            let project_action = matches!(&action, CronEditorPickerAction::Open(CronEditorPicker::Project))
                || (project_open && matches!(
                    &action,
                    CronEditorPickerAction::Search(_)
                        | CronEditorPickerAction::Close
                        | CronEditorPickerAction::ProjectSelected(_)
                ));
            if !schedule_action && !project_action && draft.job_type != CronAddJobType::Agent {
                return Task::none();
            }
            match action {
                CronEditorPickerAction::Open(picker) if draft.editor_picker != Some(picker) => {
                    state.date_time_picker = None;
                    draft.editor_picker = Some(picker);
                    draft.editor_picker_query.clear();
                }
                CronEditorPickerAction::ToggleRepeat => {
                    state.date_time_picker = None;
                    draft.editor_picker_query.clear();
                    draft.editor_picker =
                        (!repeat_open).then_some(CronEditorPicker::Repeat { keyboard_index: None });
                    return if repeat_open {
                        Task::none()
                    } else {
                        crate::system_settings_cron::repeat_picker::reveal_year(draft)
                    };
                }
                CronEditorPickerAction::Close => draft.editor_picker = None,
                CronEditorPickerAction::Search(query) if draft.editor_picker.is_some() => {
                    draft.editor_picker_query = query;
                    if previous_picker == Some(CronEditorPicker::Model) {
                        return iced::widget::operation::snap_to(
                            desktop_chat_input::input_panel::execution_model_picker::control_id(
                                crate::state::model_picker_id(editing),
                                "agents",
                            ),
                            iced::widget::operation::RelativeOffset::START,
                        );
                    }
                }
                CronEditorPickerAction::ProjectSelected(path) if project_open => {
                    draft.change_project(path);
                    draft.editor_picker = None;
                }
                CronEditorPickerAction::PermissionSelected(full_access)
                    if draft.editor_picker == Some(CronEditorPicker::Permission) =>
                {
                    draft.full_access = full_access;
                    draft.full_access_confirmation = false;
                    draft.editor_picker = None;
                }
                CronEditorPickerAction::Model(action)
                    if previous_picker == Some(CronEditorPicker::Model) || action == ModelAction::Open =>
                {
                    let context = CronExecutionCatalog::model_context(
                        state.execution_catalog.as_ref(),
                        draft.acp_agent.trim(),
                    );
                    if action == ModelAction::Open {
                        draft.editor_picker_query.clear();
                    }
                    let mut picker = draft.model_picker(context);
                    let save_selection = matches!(action,
                        ModelAction::Source(_) | ModelAction::Model { .. }
                        | ModelAction::DefaultModel | ModelAction::Reasoning(_) | ModelAction::Native(_)
                    );
                    let task = picker.update(context, crate::state::model_picker_id(editing), action);
                    if save_selection {
                        draft.model = picker.model.as_ref().and_then(|model| model.model.clone())
                            .unwrap_or_default();
                        draft.model_provider = model_provider_from_model(&draft.model);
                        draft.acp_model_source = match context.agent {
                            ModelAgent::Acp { .. } => picker.model.as_ref().map(|model| model.source),
                            ModelAgent::ShiJu { .. } => None,
                        };
                        draft.acp_native_selection = picker.acp_native_selection().cloned();
                        draft.reasoning_effort = picker.reasoning_effort;
                    }
                    state.date_time_picker = None;
                    draft.editor_picker = picker.open.then_some(CronEditorPicker::Model);
                    draft.model_picker = picker;
                    return task;
                }
                CronEditorPickerAction::AgentSelected { id, backend }
                    if previous_picker == Some(CronEditorPicker::Model)
                        || previous_picker.and_then(CronEditorPicker::reference)
                            == Some(CronEditorReference::Agent) =>
                {
                    let backend = backend.unwrap_or_default();
                    if draft.agent != id || draft.acp_agent != backend {
                        set_model(draft, String::new());
                        draft.reasoning_effort = None;
                        draft.acp_model_source = None;
                        draft.reset_native();
                        draft.tool_ids = None;
                    }
                    draft.agent = id;
                    draft.acp_agent = backend;
                    draft.editor_picker_query.clear();
                    draft.editor_picker =
                        previous_picker.filter(|picker| *picker == CronEditorPicker::Model);
                }
                CronEditorPickerAction::ToggleTool(id)
                    if previous_picker.and_then(CronEditorPicker::reference)
                        == Some(CronEditorReference::Tool) =>
                {
                    if let Some(selected) = draft.tool_ids.as_mut()
                        && let Some(index) = selected.iter().position(|tool| tool == &id)
                    {
                        selected.remove(index);
                    } else if state.execution_catalog.as_ref()
                        .and_then(|result| result.as_ref().ok())
                        .and_then(|catalog| catalog.tools.as_ref())
                        .is_some_and(|tools| tools.contains(&id))
                    {
                        draft.tool_ids.get_or_insert_with(Vec::new).push(id);
                    }
                    return Task::none();
                }
                CronEditorPickerAction::ResetTools
                    if previous_picker.and_then(CronEditorPicker::reference)
                        == Some(CronEditorReference::Tool) =>
                {
                    draft.tool_ids = None;
                    return Task::none();
                }
                CronEditorPickerAction::ClearReferences => {
                    draft.skills.clear();
                    draft.tool_ids = None;
                    return Task::none();
                }
                CronEditorPickerAction::RepeatSelected(rule) if repeat_open => {
                    draft.editor_picker = rule
                        .has_repeat_choices()
                        .then_some(CronEditorPicker::Repeat { keyboard_index: None });
                    let mut schedule = draft.effective_schedule();
                    if schedule.rule != rule {
                        schedule.rule = rule;
                        draft.schedule_draft = Some(schedule);
                        invalidate_schedule(draft);
                    }
                    return crate::system_settings_cron::repeat_picker::reveal_year(draft);
                }
                CronEditorPickerAction::RepeatFocused(index) if repeat_open => {
                    draft.editor_picker =
                        Some(CronEditorPicker::Repeat { keyboard_index: Some(index) });
                    return crate::system_settings_cron::repeat_picker::reveal_rule(index);
                }
                _ => return Task::none(),
            }
            if draft.editor_picker == Some(CronEditorPicker::Project) {
                use desktop_chat_input::input_panel::quick_messages::{workspace_results_id, workspace_search_id};
                if project_open {
                    iced::widget::operation::snap_to(
                        workspace_results_id(),
                        iced::widget::operation::RelativeOffset::START,
                    )
                } else {
                    iced::widget::operation::focus(workspace_search_id())
                }
            } else if draft.editor_picker != previous_picker
                && draft.editor_picker.and_then(CronEditorPicker::reference).is_some()
            {
                iced::widget::operation::focus(crate::system_settings_cron::EDITOR_REFERENCE_SEARCH_ID)
            } else if draft.editor_picker.is_some() {
                iced::widget::operation::snap_to(
                    crate::system_settings_cron::EDITOR_PICKER_SCROLL_ID,
                    iced::widget::operation::RelativeOffset::START,
                )
            } else {
                draft.editor_picker_query.clear();
                Task::none()
            }
        }
        SettingsMessage::CronEditorSkillToggled { editing, id } => {
            let state = &mut app.cron_settings;
            let draft = if editing && state.editing_job_id.is_some() {
                &mut state.edit_draft
            } else if !editing && state.show_add_modal && state.editing_job_id.is_none() {
                &mut state.add_draft
            } else {
                return Task::none();
            };
            if draft.job_type != CronAddJobType::Agent
                || draft.editor_tab != CronEditorTab::Basic
                || draft.editor_picker.and_then(CronEditorPicker::reference)
                    != Some(CronEditorReference::Skill)
            {
                return Task::none();
            }
            if let Some(index) = draft.skills.iter().position(|skill| skill == &id) {
                draft.skills.remove(index);
            } else if crate::state::valid_skill_reference(&id) {
                draft.skills.push(id);
            }
            Task::none()
        }
        SettingsMessage::CronFullAccessConfirm { editing } => {
            let state = &mut app.cron_settings;
            let active = if editing {
                state.editing_job_id.is_some()
            } else {
                state.show_add_modal && state.editing_job_id.is_none()
            };
            let draft = if editing { &mut state.edit_draft } else { &mut state.add_draft };
            if active && !draft.submitting && draft.full_access_confirmation {
                draft.full_access = true;
                draft.full_access_confirmation = false;
            }
            Task::none()
        }
        SettingsMessage::CronFullAccessCancel { editing } => {
            let draft = if editing {
                &mut app.cron_settings.edit_draft
            } else {
                &mut app.cron_settings.add_draft
            };
            draft.full_access_confirmation = false;
            Task::none()
        }
        SettingsMessage::CronPickerOpen { editing } => {
            let state = &mut app.cron_settings;
            if state.date_time_picker.is_some()
                || state.show_help_modal
                || state.runs_modal_job_id.is_some()
                || (editing && state.editing_job_id.is_none())
            {
                return Task::none();
            }
            let draft = if editing { &mut state.edit_draft } else { &mut state.add_draft };
            if draft.submitting {
                return Task::none();
            }
            use crate::state::CronScheduleRule as Rule;
            let current = draft.effective_schedule();
            let timezone = &current.timezone;
            let tz = match timezone.parse::<runtime_time::zones::NamedTimeZone>() {
                Ok(tz) => tz,
                Err(_) => {
                    state.save_error_translation = None;
                    state.save_error = Some("系统设置中的时区无效".into());
                    return Task::none();
                }
            };
            let now = chrono::Utc::now().with_timezone(&tz);
            let time_only = matches!(
                current.rule,
                Rule::Daily { .. }
                    | Rule::Weekly { .. }
                    | Rule::Biweekly { .. }
                    | Rule::Monthly { .. }
                    | Rule::Yearly { .. }
            );
            let time = current
                .rule
                .wall_time()
                .unwrap_or_else(|| chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap());
            let (date, time) = match &current.rule {
                Rule::At { date, time } => (*date, *time),
                Rule::AbsoluteAt(value) => chrono::DateTime::parse_from_rfc3339(value)
                    .map(|value| {
                        let local = value.with_timezone(&tz);
                        (local.date_naive(), local.time())
                    })
                    .unwrap_or((now.date_naive(), time)),
                _ => (now.date_naive(), time),
            };
            let mut picker =
                crate::system_settings_cron::date_time::DateTimePicker::new(
                    editing, date, time,
                );
            picker.revision = draft.schedule_revision;
            picker.time_only = time_only;
            use chrono::Timelike;
            picker.set_time(time.hour(), time.minute());
            draft.editor_picker = None;
            draft.editor_picker_query.clear();
            state.date_time_picker = Some(picker);
            Task::none()
        }
        SettingsMessage::CronPickerNavigate(months) => {
            if let Some(picker) = &mut app.cron_settings.date_time_picker {
                picker.navigate(months);
            }
            Task::none()
        }
        SettingsMessage::CronPickerDate(date) => {
            if let Some(picker) = &mut app.cron_settings.date_time_picker {
                picker.date = date;
            }
            Task::none()
        }
        SettingsMessage::CronPickerTime { hour, minute } => {
            if let Some(picker) = &mut app.cron_settings.date_time_picker {
                picker.set_time(hour, minute);
            }
            Task::none()
        }
        SettingsMessage::CronPickerCancel => {
            app.cron_settings.date_time_picker = None;
            Task::none()
        }
        SettingsMessage::CronPickerConfirm => {
            if let Some(picker) = app.cron_settings.date_time_picker.take() {
                let target = if picker.editing {
                    &mut app.cron_settings.edit_draft
                } else {
                    &mut app.cron_settings.add_draft
                };
                if target.submitting || target.schedule_revision != picker.revision {
                    return Task::none();
                }
                let mut schedule = target.effective_schedule();
                if picker.time_only {
                    schedule.rule.set_wall_time(picker.time);
                } else {
                    schedule.rule =
                        crate::state::CronScheduleRule::At { date: picker.date, time: picker.time };
                    target.schedule_kind = CronAddScheduleKind::At;
                    target.at = format!("{}T{}", picker.date, picker.time.format("%H:%M"));
                }
                target.schedule_draft = Some(schedule);
                invalidate_schedule(target);
            }
            Task::none()
        }
        SettingsMessage::CronScheduleDraftChanged { editing, draft } => {
            let target = if editing {
                &mut app.cron_settings.edit_draft
            } else {
                &mut app.cron_settings.add_draft
            };
            if !target.submitting {
                target.schedule_draft = Some(draft);
                invalidate_schedule(target);
                if matches!(target.editor_picker, Some(CronEditorPicker::Validity(_))) {
                    target.editor_picker = None;
                }
                if app
                    .cron_settings
                    .date_time_picker
                    .as_ref()
                    .is_some_and(|picker| picker.editing == editing)
                {
                    app.cron_settings.date_time_picker = None;
                }
            }
            Task::none()
        }
        SettingsMessage::CronSchedulePreview { editing } => {
            let draft = if editing {
                &mut app.cron_settings.edit_draft
            } else {
                &mut app.cron_settings.add_draft
            };
            let revision = draft.schedule_revision;
            match schedule_request(draft) {
                Ok(request) => {
                    draft.preview = None;
                    draft.preview_loading = true;
                    Task::perform(
                        desktop_config::config_cron_jobs::preview_cron_schedule_async(app.client.clone(), request),
                        move |result| {
                            Message::Settings(SettingsMessage::CronSchedulePreviewLoaded {
                                editing,
                                revision,
                                result,
                            })
                        },
                    )
                }
                Err(err) => {
                    draft.preview_loading = false;
                    draft.preview = Some(Err(err));
                    Task::none()
                }
            }
        }
        SettingsMessage::CronSchedulePreviewLoaded { editing, revision, result } => {
            let draft = if editing {
                &mut app.cron_settings.edit_draft
            } else {
                &mut app.cron_settings.add_draft
            };
            if revision == draft.schedule_revision {
                draft.preview_loading = false;
                draft.preview = Some(result);
            }
            Task::none()
        }

        SettingsMessage::CronEnabledToggled(v) => {
            app.cron_settings.enabled = v;
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            persist_cron_settings(app)
        }
        SettingsMessage::CronMaxRunHistoryChanged(v) => {
            app.cron_settings.max_run_history = v.clamp(1, 10_000);
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            persist_cron_settings(app)
        }
        SettingsMessage::CronTemplatesToggled(open) => {
            if !app.cron_settings.add_draft.submitting && !app.cron_settings.edit_draft.submitting {
                app.cron_settings.list_menu = None;
                app.cron_settings.show_cron_templates = open;
            }
            Task::none()
        }
        SettingsMessage::CronTemplateSelected(id) => {
            if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            let Some(template) =
                crate::state::CRON_TEMPLATES.iter().find(|template| template.id == id)
            else {
                return app.show_error_toast("未找到常用任务模板");
            };
            let now = chrono::Utc::now().with_timezone(&app.system_timezone);
            let mut draft = match template.draft(now) {
                Ok(draft) => draft,
                Err(error) => return app.show_error_toast(error),
            };
            let i18n = desktop_i18n::I18n::new(app.desktop_locale);
            draft.name = i18n.__(template.title).to_owned();
            draft.prompt = i18n.__(template.prompt).to_owned();
            draft.prompt_editor = text_editor::Content::with_text(&draft.prompt);
            draft.schedule_draft = match schedule_request(&draft)
                .and_then(|request| crate::state::CronScheduleDraft::from_request(&request))
            {
                Ok(mut schedule) => {
                    schedule.timezone = app.system_timezone.name().to_owned();
                    Some(schedule)
                }
                Err(error) => return app.show_error_toast(error),
            };
            draft.schedule_revision = app.cron_settings.add_draft.schedule_revision + 1;
            app.cron_settings.add_draft = draft;
            app.cron_settings.show_add_modal = true;
            app.cron_settings.editing_job_id = None;
            app.cron_settings.date_time_picker = None;
            app.cron_settings.active_tab = CronSettingsTab::Jobs;
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            app.cron_settings.action_status = None;
            app.cron_settings.show_cron_templates = false;
            Task::none()
        }
        SettingsMessage::CronTabSelected(tab) => {
            app.cron_settings.date_time_picker = None;
            app.cron_settings.list_menu = None;
            app.cron_settings.hovered_job_id = None;
            if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            if tab == CronSettingsTab::Add {
                app.cron_settings.show_add_modal = true;
                app.cron_settings.editing_job_id = None;
                app.cron_settings.active_tab = CronSettingsTab::Jobs;
                let revision = app.cron_settings.add_draft.schedule_revision + 1;
                app.cron_settings.add_draft = Default::default();
                app.cron_settings.add_draft.full_access = true;
                app.cron_settings.add_draft.schedule_revision = revision;
                app.cron_settings.add_draft.schedule_draft = Some(crate::state::CronScheduleDraft {
                    timezone: app.system_timezone.name().to_owned(),
                    ..Default::default()
                });
            } else {
                app.cron_settings.active_tab = tab;
                app.cron_settings.show_add_modal = false;
            }
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            app.cron_settings.action_status = None;
            if tab == CronSettingsTab::Jobs {
                app.cron_settings.jobs_loading = true;
                refresh_cron_jobs_task(app)
            } else {
                Task::none()
            }
        }
        SettingsMessage::CronListFilterChanged(filter) => {
            if app.cron_settings.list_filter != filter {
                app.cron_settings.list_filter = filter;
                app.cron_settings.selected_job_ids.clear();
            }
            Task::none()
        }
        SettingsMessage::CronBatchModeToggled(enabled) => {
            app.cron_settings.list_menu = None;
            app.cron_settings.hovered_job_id = None;
            app.cron_settings.batch_mode = enabled;
            if !enabled {
                app.cron_settings.selected_job_ids.clear();
            }
            Task::none()
        }
        SettingsMessage::CronJobsRefresh => {
            app.cron_settings.jobs_loading = true;
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            app.cron_settings.action_status = None;
            refresh_cron_jobs_task(app)
        }
        SettingsMessage::CronJobsLoaded(result) => {
            app.cron_settings.jobs_loading = false;
            match result {
                Ok(jobs) => {
                    app.cron_settings.jobs = jobs;
                    app.cron_settings.save_error = None;
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.prune_selected_jobs();
                    let state = &mut app.cron_settings;
                    if state.open_job_id.as_ref().is_some_and(|id| !state.jobs.iter().any(|job| &job.id == id)) {
                        state.open_job_id = None;
                    }
                }
                Err(err) => {
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.save_error = Some(err);
                }
            }
            Task::none()
        }
        SettingsMessage::CronJobSelectionToggled(job_id, selected) => {
            if selected {
                if app.cron_settings.visible_jobs().any(|job| job.id == job_id)
                    && !app.cron_settings.selected_job_ids.iter().any(|id| id == &job_id)
                {
                    app.cron_settings.selected_job_ids.push(job_id);
                }
            } else {
                app.cron_settings.selected_job_ids.retain(|id| id != &job_id);
            }
            Task::none()
        }
        SettingsMessage::CronJobsSelectAllToggled(selected) => {
            app.cron_settings.selected_job_ids = if selected {
                let mut ids =
                    Vec::with_capacity(app.cron_settings.job_count(app.cron_settings.list_filter));
                ids.extend(app.cron_settings.visible_jobs().map(|job| job.id.clone()));
                ids
            } else {
                Vec::new()
            };
            Task::none()
        }
        SettingsMessage::CronJobRunsOpen(job_id) => {
            app.cron_settings.runs_modal_job_id = Some(job_id.clone());
            app.cron_settings.runs_modal_loading = true;
            app.cron_settings.runs_modal_error = None;
            app.cron_settings.runs_modal.clear();
            app.cron_settings.runs_modal_editor = text_editor::Content::new();
            Task::perform(load_cron_job_runs_async(app.client.clone(), job_id.clone()), move |result| {
                Message::Settings(SettingsMessage::CronJobRunsLoaded(job_id, result))
            })
        }
        SettingsMessage::CronJobRunsLoaded(job_id, result) => {
            if app.cron_settings.runs_modal_job_id.as_deref() != Some(job_id.as_str()) {
                return Task::none();
            }
            app.cron_settings.runs_modal_loading = false;
            match result {
                Ok(runs) => {
                    let history_text = format_run_history_text(app.desktop_locale, app.system_timezone, &runs);
                    app.cron_settings.runs_modal = runs;
                    app.cron_settings.runs_modal_editor =
                        text_editor::Content::with_text(&history_text);
                    app.cron_settings.runs_modal_error = None;
                }
                Err(err) => {
                    app.cron_settings.runs_modal.clear();
                    app.cron_settings.runs_modal_editor = text_editor::Content::new();
                    app.cron_settings.runs_modal_error = Some(err);
                }
            }
            Task::none()
        }
        SettingsMessage::CronJobRunsEditorAction(action) => {
            match action {
                text_editor::Action::Edit(_) => {}
                action => app.cron_settings.runs_modal_editor.perform(action),
            }
            Task::none()
        }
        SettingsMessage::CronJobRunsClose => {
            app.cron_settings.runs_modal_job_id = None;
            app.cron_settings.runs_modal_loading = false;
            app.cron_settings.runs_modal_error = None;
            app.cron_settings.runs_modal.clear();
            app.cron_settings.runs_modal_editor = text_editor::Content::new();
            Task::none()
        }
        SettingsMessage::CronJobEditStarted(job_id) => {
            app.cron_settings.list_menu = None;
            app.cron_settings.open_job_id = None;
            if let Some(job) = app.cron_settings.jobs.iter().find(|job| job.id == job_id) {
                match crate::state::CronScheduleDraft::from_job(job) {
                    Ok(mut rule) => {
                        rule.timezone = app.system_timezone.name().to_owned();
                        app.cron_settings.edit_draft.schedule_draft = Some(rule);
                    }
                    Err(err) => {
                        app.cron_settings.save_error = Some(err);
                        return Task::none();
                    }
                }
                app.cron_settings.show_add_modal = false;
                app.cron_settings.editing_job_id = Some(job.id.clone());
                invalidate_schedule(&mut app.cron_settings.edit_draft);
                app.cron_settings.edit_draft.name = job.name.clone().unwrap_or_default();
                app.cron_settings.edit_draft.job_type = job_type_from_api(job);
                app.cron_settings.edit_draft.schedule_kind = schedule_kind_from_api(
                    &job.schedule_kind,
                    &job.expression,
                    job.at.as_deref(),
                    job.every_ms,
                );
                app.cron_settings.edit_draft.schedule = job.expression.clone();
                app.cron_settings.edit_draft.frequency = if matches!(
                    app.cron_settings.edit_draft.schedule_draft.as_ref().map(|d| &d.rule),
                    Some(crate::state::CronScheduleRule::Advanced(_))
                ) {
                    CronFrequency::Advanced
                } else {
                    CronFrequency::from_expression(&job.expression)
                };
                app.cron_settings.edit_draft.at = job.at.clone().unwrap_or_default();
                app.cron_settings.edit_draft.every_ms =
                    job.every_ms.map(|value| value.to_string()).unwrap_or_default();
                app.cron_settings.edit_draft.command = job.command.clone();
                app.cron_settings.edit_draft.command_editor =
                    text_editor::Content::with_text(&app.cron_settings.edit_draft.command);
                app.cron_settings.edit_draft.load_prompt(job.prompt.as_deref().unwrap_or_default());
                app.cron_settings.edit_draft.editor_tab = CronEditorTab::Basic;
                app.cron_settings.edit_draft.editor_picker = None;
                app.cron_settings.edit_draft.editor_picker_query.clear();
                app.cron_settings.edit_draft.session_target = "isolated".to_string();
                app.cron_settings.edit_draft.acp_agent = job.acp_agent.clone().unwrap_or_default();
                app.cron_settings.edit_draft.agent = job.agent.clone().unwrap_or_else(|| {
                    if app.cron_settings.edit_draft.acp_agent.trim().is_empty() {
                        "main".to_owned()
                    } else {
                        String::new()
                    }
                });
                app.cron_settings.edit_draft.project_path =
                    job.project_path.clone().unwrap_or_default();
                app.cron_settings.edit_draft.model = job.model.clone().unwrap_or_default();
                app.cron_settings.edit_draft.reasoning_effort = job.reasoning_effort;
                app.cron_settings.edit_draft.acp_model_source = job.acp_model_source;
                app.cron_settings.edit_draft.acp_native_selection = job.acp_native_selection.clone();
                app.cron_settings.edit_draft.tool_ids = job.tool_ids.clone();
                app.cron_settings.edit_draft.model_picker = Default::default();
                if job.acp_model_source == Some(AcpModelSource::CliLocal) {
                    app.cron_settings.edit_draft.model.clear();
                    app.cron_settings.edit_draft.reasoning_effort = None;
                }
                app.cron_settings.edit_draft.model_provider =
                    model_provider_from_model(&app.cron_settings.edit_draft.model);
                app.cron_settings.edit_draft.wake = job.wake;
                app.cron_settings.edit_draft.fallbacks = job.fallbacks.join("\n");
                app.cron_settings.edit_draft.full_access = job.full_access;
                app.cron_settings.edit_draft.full_access_confirmation = false;
                app.cron_settings.edit_draft.delivery_webhook_configured =
                    job.delivery_channel.as_deref() == Some("wecom_webhook")
                        && job.delivery_to.as_deref() == Some("configured");
                app.cron_settings.edit_draft.delivery_webhook = Default::default();
                app.cron_settings.edit_draft.delivery_enabled = job.delivery_mode == "announce";
                app.cron_settings.edit_draft.delivery_via_wecom =
                    job.delivery_channel.as_deref() == Some("wecom_cron");
                app.cron_settings.edit_draft.delivery_wecom_instance =
                    if app.cron_settings.edit_draft.delivery_via_wecom {
                        job.delivery_to.as_deref()
                            .filter(|id| !id.is_empty() && !id.contains(','))
                            .map(str::to_owned)
                    } else {
                        None
                    };
                app.cron_settings.edit_draft.delivery_best_effort = job.delivery_best_effort;
                app.cron_settings.edit_draft.delete_after_run = job.delete_after_run;
                app.cron_settings.save_error = None;
                app.cron_settings.save_error_translation = None;
                app.cron_settings.action_status = None;
            }
            Task::none()
        }
        SettingsMessage::CronJobEditCanceled => {
            if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            app.cron_settings.show_add_modal = false;
            let add_revision = app.cron_settings.add_draft.schedule_revision + 1;
            app.cron_settings.add_draft = Default::default();
            app.cron_settings.add_draft.schedule_revision = add_revision;
            app.cron_settings.date_time_picker = None;
            app.cron_settings.editing_job_id = None;
            let revision = app.cron_settings.edit_draft.schedule_revision + 1;
            app.cron_settings.edit_draft = Default::default();
            app.cron_settings.edit_draft.schedule_revision = revision;
            Task::none()
        }
        SettingsMessage::CronJobEditNameChanged(value) => {
            app.cron_settings.edit_draft.name = value;
            Task::none()
        }
        SettingsMessage::CronJobEditJobTypeChanged(value) => {
            if value == CronAddJobType::Shell {
                let draft = &mut app.cron_settings.edit_draft;
                draft.reset_native();
                draft.acp_model_source = None;
                draft.editor_picker = None;
            }
            app.cron_settings.edit_draft.job_type = value;
            Task::none()
        }
        SettingsMessage::CronJobEditScheduleKindChanged(value) => {
            if app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.edit_draft);
            let previous_schedule = app.cron_settings.edit_draft.schedule_draft.take();
            app.cron_settings.edit_draft.schedule_kind = value;
            match value {
                CronAddScheduleKind::Cron => {
                    if app.cron_settings.edit_draft.schedule.is_empty() {
                        app.cron_settings.edit_draft.frequency = CronFrequency::Daily;
                        app.cron_settings.edit_draft.schedule =
                            CronFrequency::Daily.default_expression().to_string();
                    }
                    app.cron_settings.edit_draft.at.clear();
                    app.cron_settings.edit_draft.every_ms.clear();
                }
                CronAddScheduleKind::At => {
                    app.cron_settings.edit_draft.schedule.clear();
                    app.cron_settings.edit_draft.every_ms.clear();
                }
                CronAddScheduleKind::Every => {
                    app.cron_settings.edit_draft.schedule.clear();
                    app.cron_settings.edit_draft.at.clear();
                }
            }
            restore_schedule_metadata(&mut app.cron_settings.edit_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronJobEditFrequencyChanged(value) => {
            if app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.edit_draft);
            let previous_schedule = app.cron_settings.edit_draft.schedule_draft.take();
            let draft = &mut app.cron_settings.edit_draft;
            draft.frequency = value;
            if value != CronFrequency::Advanced {
                draft.schedule = value.default_expression().to_string();
            }
            restore_schedule_metadata(&mut app.cron_settings.edit_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronJobEditScheduleChanged(value) => {
            if app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.edit_draft);
            let previous_schedule = app.cron_settings.edit_draft.schedule_draft.take();
            app.cron_settings.edit_draft.schedule = value;
            restore_schedule_metadata(&mut app.cron_settings.edit_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronJobEditAtChanged(value) => {
            if app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.edit_draft);
            let previous_schedule = app.cron_settings.edit_draft.schedule_draft.take();
            app.cron_settings.edit_draft.at = value;
            restore_schedule_metadata(&mut app.cron_settings.edit_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronJobEditEveryMsChanged(value) => {
            if app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.edit_draft);
            let previous_schedule = app.cron_settings.edit_draft.schedule_draft.take();
            app.cron_settings.edit_draft.every_ms = value;
            restore_schedule_metadata(&mut app.cron_settings.edit_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronJobEditCommandChanged(value) => {
            app.cron_settings.edit_draft.command = value.clone();
            app.cron_settings.edit_draft.command_editor = text_editor::Content::with_text(&value);
            Task::none()
        }
        SettingsMessage::CronJobEditCommandEditorAction(action) => {
            app.cron_settings.edit_draft.command_editor.perform(action);
            app.cron_settings.edit_draft.command =
                app.cron_settings.edit_draft.command_editor.text();
            Task::none()
        }
        SettingsMessage::CronJobEditPromptChanged(value) => {
            app.cron_settings.edit_draft.prompt = value.clone();
            app.cron_settings.edit_draft.prompt_editor = text_editor::Content::with_text(&value);
            Task::none()
        }
        SettingsMessage::CronJobEditPromptEditorAction(action) => {
            app.cron_settings.edit_draft.prompt_editor.perform(action);
            app.cron_settings.edit_draft.prompt = app.cron_settings.edit_draft.prompt_editor.text();
            Task::none()
        }
        SettingsMessage::CronJobEditAgentChanged(value) => {
            let draft = &mut app.cron_settings.edit_draft;
            if draft.agent != value {
                draft.reasoning_effort = None;
                draft.acp_model_source = None;
                draft.reset_native();
                draft.tool_ids = None;
                draft.acp_agent.clear();
                draft.agent = value;
            }
            Task::none()
        }
        SettingsMessage::CronJobEditProjectPathChanged(value) => {
            app.cron_settings.edit_draft.change_project(value);
            Task::none()
        }
        SettingsMessage::CronJobEditModelProviderChanged(value) => {
            let draft = &mut app.cron_settings.edit_draft;
            if draft.model_provider != value {
                draft.model.clear();
                draft.reasoning_effort = None;
                draft.acp_model_source = None;
                draft.reset_native();
                draft.model_provider = value;
            }
            Task::none()
        }
        SettingsMessage::CronJobEditModelChanged(value) => {
            set_model(&mut app.cron_settings.edit_draft, value);
            Task::none()
        }
        SettingsMessage::CronJobEditWakeToggled(value) => {
            app.cron_settings.edit_draft.wake = value;
            Task::none()
        }
        SettingsMessage::CronJobEditFullAccessToggled(value) => {
            let draft = &mut app.cron_settings.edit_draft;
            if !draft.submitting {
                draft.full_access_confirmation = value && !draft.full_access;
                if !value {
                    draft.full_access = false;
                }
            }
            Task::none()
        }
        SettingsMessage::CronJobEditDeliveryEnabledToggled(value) => {
            app.cron_settings.edit_draft.delivery_enabled = value;
            Task::none()
        }
        SettingsMessage::CronJobEditDeliveryWeComInstanceSelected(id) => {
            app.cron_settings.edit_draft.delivery_wecom_instance = Some(id);
            Task::none()
        }
        SettingsMessage::CronJobEditDeliveryWeComSelected(value) => {
            app.cron_settings.edit_draft.delivery_via_wecom = value;
            Task::none()
        }
        SettingsMessage::CronJobEditDeliveryWebhookChanged(value) => {
            app.cron_settings.edit_draft.delivery_webhook = value;
            Task::none()
        }
        SettingsMessage::CronJobEditDeliveryBestEffortToggled(value) => {
            app.cron_settings.edit_draft.delivery_best_effort = value;
            Task::none()
        }
        SettingsMessage::CronJobEditDeleteAfterRunToggled(value) => {
            app.cron_settings.edit_draft.delete_after_run = value;
            Task::none()
        }
        SettingsMessage::CronJobEditSave => {
            if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            let request = match schedule_request(&app.cron_settings.edit_draft) {
                Ok(request) => request,
                Err(err) => {
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.save_error = Some(err.clone());
                    return app.show_error_toast(err);
                }
            };

            let Some(job_id) = app.cron_settings.editing_job_id.clone() else {
                app.cron_settings.save_error_translation =
                    Some(desktop_i18n::format::Message::new("没有正在编辑的定时任务", vec![]));
                app.cron_settings.save_error = Some("没有正在编辑的定时任务".to_string());
                return Task::none();
            };
            if let Err(error) = crate::delivery::validate(&app.cron_settings.edit_draft)
                .and_then(|()| validate_modal_payload(&app.cron_settings.edit_draft, app.cron_settings.execution_catalog.as_ref()))
            {
                app.cron_settings.save_error = Some(error.clone());
                app.cron_settings.save_error_translation = None;
                return app.show_error_toast(error);
            }
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            let native = &app.cron_settings.edit_draft.acp_native_selection;
            let previous = app.cron_settings.jobs.iter().find(|job| job.id == job_id)
                .and_then(|job| job.acp_native_selection.as_ref());
            let native_patch = (previous != native.as_ref()).then(|| native.clone());
            app.cron_settings.edit_draft.submitting = true;
            cron_editor_save_task(
                true,
                "定时任务已更新",
                update_cron_job_async(app.client.clone(),
                    job_id,
                    app.cron_settings.edit_draft.name.clone(),
                    app.cron_settings.edit_draft.job_type.as_api_value().to_string(),
                    app.cron_settings.edit_draft.schedule_kind.as_api_value().to_string(),
                    app.cron_settings.edit_draft.schedule.clone(),
                    app.cron_settings.edit_draft.at.clone(),
                    app.cron_settings.edit_draft.every_ms.clone(),
                    app.cron_settings.edit_draft.command.clone(),
                    app.cron_settings.edit_draft.prompt_for_gateway(),
                    "isolated".to_string(),
                    app.cron_settings.edit_draft.agent.clone(),
                    app.cron_settings.edit_draft.acp_agent.clone(),
                    app.cron_settings.edit_draft.project_path.clone(),
                    app.cron_settings.edit_draft.wake,
                    app.cron_settings.edit_draft.model.clone(),
                    app.cron_settings.edit_draft.reasoning_effort,
                    app.cron_settings.edit_draft.acp_model_source,
                    native_patch,
                    app.cron_settings.edit_draft.tool_ids.clone(),
                    app.cron_settings.edit_draft.fallbacks.clone(),
                    app.cron_settings.edit_draft.full_access,
                    app.cron_settings.edit_draft.delivery_enabled,
                    app.cron_settings.edit_draft.wecom_selection(),
                    app.cron_settings.edit_draft.delivery_webhook_configured,
                    app.cron_settings.edit_draft.webhook_replacement(),
                    app.cron_settings.edit_draft.delivery_best_effort,
                    app.cron_settings.edit_draft.delete_after_run,
                    Some(request),
                ),
            )
        }
        SettingsMessage::CronJobEnabledChanged(job_id, enabled) => {
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            cron_mutation_task(
                if enabled { "定时任务已启用" } else { "定时任务已禁用" },
                set_cron_job_enabled_async(app.client.clone(), job_id, enabled),
            )
        }
        SettingsMessage::CronJobDelete(job_id) => {
            let state = &mut app.cron_settings;
            state.list_menu = None;
            if !state.deleting_jobs && state.jobs.iter().any(|job| job.id == job_id) {
                state.delete_target = Some(CronDeleteTarget::Job(job_id));
            }
            Task::none()
        }
        SettingsMessage::CronSelectedJobsEnable => {
            app.cron_settings.list_menu = None;
            app.cron_settings.prune_selected_jobs();
            let job_ids = app.cron_settings.selected_job_ids.clone();
            if job_ids.is_empty() {
                app.cron_settings.save_error_translation = Some(
                    desktop_i18n::format::Message::new("请先选择要启用的定时任务", vec![]),
                );
                app.cron_settings.save_error = Some("请先选择要启用的定时任务".to_string());
                return Task::none();
            }
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            cron_mutation_task("选中的定时任务已启用", set_cron_jobs_enabled_async(app.client.clone(), job_ids, true))
        }
        SettingsMessage::CronSelectedJobsDisable => {
            app.cron_settings.list_menu = None;
            app.cron_settings.prune_selected_jobs();
            let job_ids = app.cron_settings.selected_job_ids.clone();
            if job_ids.is_empty() {
                app.cron_settings.save_error_translation = Some(
                    desktop_i18n::format::Message::new("请先选择要禁用的定时任务", vec![]),
                );
                app.cron_settings.save_error = Some("请先选择要禁用的定时任务".to_string());
                return Task::none();
            }
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            cron_mutation_task("选中的定时任务已禁用", set_cron_jobs_enabled_async(app.client.clone(), job_ids, false))
        }
        SettingsMessage::CronSelectedJobsDelete => {
            app.cron_settings.list_menu = None;
            app.cron_settings.prune_selected_jobs();
            let job_ids = app.cron_settings.selected_job_ids.clone();
            if job_ids.is_empty() {
                app.cron_settings.save_error_translation = Some(
                    desktop_i18n::format::Message::new("请先选择要删除的定时任务", vec![]),
                );
                app.cron_settings.save_error = Some("请先选择要删除的定时任务".to_string());
                return Task::none();
            }
            if !app.cron_settings.deleting_jobs {
                app.cron_settings.delete_target = Some(CronDeleteTarget::Batch(job_ids));
            }
            Task::none()
        }
        SettingsMessage::CronAddNameChanged(value) => {
            app.cron_settings.add_draft.name = value;
            Task::none()
        }
        SettingsMessage::CronAddJobTypeChanged(value) => {
            if value == CronAddJobType::Shell {
                let draft = &mut app.cron_settings.add_draft;
                draft.reset_native();
                draft.acp_model_source = None;
                draft.editor_picker = None;
            }
            app.cron_settings.add_draft.job_type = value;
            Task::none()
        }
        SettingsMessage::CronAddScheduleKindChanged(value) => {
            if app.cron_settings.add_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.add_draft);
            let previous_schedule = app.cron_settings.add_draft.schedule_draft.take();
            app.cron_settings.add_draft.schedule_kind = value;
            match value {
                CronAddScheduleKind::Cron => {
                    if app.cron_settings.add_draft.schedule.is_empty() {
                        app.cron_settings.add_draft.frequency = CronFrequency::Daily;
                        app.cron_settings.add_draft.schedule =
                            CronFrequency::Daily.default_expression().to_string();
                    }
                    app.cron_settings.add_draft.at.clear();
                    app.cron_settings.add_draft.every_ms.clear();
                }
                CronAddScheduleKind::At => {
                    app.cron_settings.add_draft.schedule.clear();
                    app.cron_settings.add_draft.every_ms.clear();
                }
                CronAddScheduleKind::Every => {
                    app.cron_settings.add_draft.schedule.clear();
                    app.cron_settings.add_draft.at.clear();
                }
            }
            restore_schedule_metadata(&mut app.cron_settings.add_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronAddFrequencyChanged(value) => {
            if app.cron_settings.add_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.add_draft);
            let previous_schedule = app.cron_settings.add_draft.schedule_draft.take();
            let draft = &mut app.cron_settings.add_draft;
            draft.frequency = value;
            if value != CronFrequency::Advanced {
                draft.schedule = value.default_expression().to_string();
            }
            restore_schedule_metadata(&mut app.cron_settings.add_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronAddScheduleChanged(value) => {
            if app.cron_settings.add_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.add_draft);
            let previous_schedule = app.cron_settings.add_draft.schedule_draft.take();
            app.cron_settings.add_draft.schedule = value;
            restore_schedule_metadata(&mut app.cron_settings.add_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronAddAtChanged(value) => {
            if app.cron_settings.add_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.add_draft);
            let previous_schedule = app.cron_settings.add_draft.schedule_draft.take();
            app.cron_settings.add_draft.at = value;
            restore_schedule_metadata(&mut app.cron_settings.add_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronAddEveryMsChanged(value) => {
            if app.cron_settings.add_draft.submitting {
                return Task::none();
            }
            invalidate_schedule(&mut app.cron_settings.add_draft);
            let previous_schedule = app.cron_settings.add_draft.schedule_draft.take();
            app.cron_settings.add_draft.every_ms = value;
            restore_schedule_metadata(&mut app.cron_settings.add_draft, previous_schedule);
            Task::none()
        }
        SettingsMessage::CronAddCommandChanged(value) => {
            app.cron_settings.add_draft.command = value.clone();
            app.cron_settings.add_draft.command_editor = text_editor::Content::with_text(&value);
            Task::none()
        }
        SettingsMessage::CronAddCommandEditorAction(action) => {
            app.cron_settings.add_draft.command_editor.perform(action);
            app.cron_settings.add_draft.command = app.cron_settings.add_draft.command_editor.text();
            Task::none()
        }
        SettingsMessage::CronAddPromptChanged(value) => {
            app.cron_settings.add_draft.prompt = value.clone();
            app.cron_settings.add_draft.prompt_editor = text_editor::Content::with_text(&value);
            Task::none()
        }
        SettingsMessage::CronAddPromptEditorAction(action) => {
            app.cron_settings.add_draft.prompt_editor.perform(action);
            app.cron_settings.add_draft.prompt = app.cron_settings.add_draft.prompt_editor.text();
            Task::none()
        }
        SettingsMessage::CronAddSessionTargetChanged(value) => {
            app.cron_settings.add_draft.session_target = value;
            Task::none()
        }
        SettingsMessage::CronAddAgentChanged(value) => {
            let draft = &mut app.cron_settings.add_draft;
            if draft.agent != value {
                draft.reasoning_effort = None;
                draft.acp_model_source = None;
                draft.reset_native();
                draft.tool_ids = None;
                draft.acp_agent.clear();
                draft.agent = value;
            }
            Task::none()
        }
        SettingsMessage::CronAddProjectPathChanged(value) => {
            app.cron_settings.add_draft.change_project(value);
            Task::none()
        }
        SettingsMessage::CronAddModelProviderChanged(value) => {
            let draft = &mut app.cron_settings.add_draft;
            if draft.model_provider != value {
                draft.model.clear();
                draft.reasoning_effort = None;
                draft.acp_model_source = None;
                draft.reset_native();
                draft.model_provider = value;
            }
            Task::none()
        }
        SettingsMessage::CronAddModelChanged(value) => {
            set_model(&mut app.cron_settings.add_draft, value);
            Task::none()
        }
        SettingsMessage::CronAddWakeToggled(value) => {
            app.cron_settings.add_draft.wake = value;
            Task::none()
        }
        SettingsMessage::CronAddFullAccessToggled(value) => {
            let draft = &mut app.cron_settings.add_draft;
            if !draft.submitting {
                draft.full_access_confirmation = value && !draft.full_access;
                if !value {
                    draft.full_access = false;
                }
            }
            Task::none()
        }
        SettingsMessage::CronAddDeliveryEnabledToggled(value) => {
            app.cron_settings.add_draft.delivery_enabled = value;
            Task::none()
        }
        SettingsMessage::CronAddDeliveryWeComInstanceSelected(id) => {
            app.cron_settings.add_draft.delivery_wecom_instance = Some(id);
            Task::none()
        }
        SettingsMessage::CronAddDeliveryWeComSelected(value) => {
            app.cron_settings.add_draft.delivery_via_wecom = value;
            Task::none()
        }
        SettingsMessage::CronAddDeliveryWebhookChanged(value) => {
            app.cron_settings.add_draft.delivery_webhook = value;
            Task::none()
        }
        SettingsMessage::CronAddDeliveryBestEffortToggled(value) => {
            app.cron_settings.add_draft.delivery_best_effort = value;
            Task::none()
        }
        SettingsMessage::CronAddDeleteAfterRunToggled(value) => {
            app.cron_settings.add_draft.delete_after_run = value;
            Task::none()
        }
        SettingsMessage::CronAddSubmit => {
            if app.cron_settings.add_draft.submitting || app.cron_settings.edit_draft.submitting {
                return Task::none();
            }
            let request = match schedule_request(&app.cron_settings.add_draft) {
                Ok(request) => request,
                Err(err) => {
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.save_error = Some(err.clone());
                    return app.show_error_toast(err);
                }
            };

            if let Err(error) = crate::delivery::validate(&app.cron_settings.add_draft)
                .and_then(|()| validate_modal_payload(&app.cron_settings.add_draft, app.cron_settings.execution_catalog.as_ref()))
            {
                app.cron_settings.save_error = Some(error.clone());
                app.cron_settings.save_error_translation = None;
                return app.show_error_toast(error);
            }
            app.cron_settings.save_error = None;
            app.cron_settings.save_error_translation = None;
            app.cron_settings.add_draft.submitting = true;
            cron_editor_save_task(
                false,
                "定时任务已新增",
                add_cron_job_async(app.client.clone(),
                    app.cron_settings.add_draft.name.clone(),
                    app.cron_settings.add_draft.job_type.as_api_value().to_string(),
                    app.cron_settings.add_draft.schedule_kind.as_api_value().to_string(),
                    app.cron_settings.add_draft.schedule.clone(),
                    app.cron_settings.add_draft.at.clone(),
                    app.cron_settings.add_draft.every_ms.clone(),
                    app.cron_settings.add_draft.command.clone(),
                    app.cron_settings.add_draft.prompt_for_gateway(),
                    "isolated".to_string(),
                    app.cron_settings.add_draft.agent.clone(),
                    app.cron_settings.add_draft.acp_agent.clone(),
                    app.cron_settings.add_draft.project_path.clone(),
                    app.cron_settings.add_draft.wake,
                    app.cron_settings.add_draft.model.clone(),
                    app.cron_settings.add_draft.reasoning_effort,
                    app.cron_settings.add_draft.acp_model_source,
                    app.cron_settings.add_draft.acp_native_selection.clone(),
                    app.cron_settings.add_draft.tool_ids.clone(),
                    app.cron_settings.add_draft.fallbacks.clone(),
                    app.cron_settings.add_draft.full_access,
                    app.cron_settings.add_draft.delivery_enabled,
                    app.cron_settings.add_draft.wecom_selection(),
                    app.cron_settings.add_draft.webhook_replacement(),
                    app.cron_settings.add_draft.delivery_best_effort,
                    app.cron_settings.add_draft.delete_after_run,
                    Some(request),
                ),
            )
        }
        SettingsMessage::CronEditorSaveCompleted { editing, result } => {
            let draft = if editing {
                &mut app.cron_settings.edit_draft
            } else {
                &mut app.cron_settings.add_draft
            };
            if !draft.submitting {
                return Task::none();
            }
            draft.submitting = false;
            match result {
                Ok(message) => {
                    let toast = app.show_success_toast(message.clone());
                    app.cron_settings.show_add_modal = false;
                    app.cron_settings.action_status = Some(message);
                    app.cron_settings.save_error = None;
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.editing_job_id = None;
                    let edit_revision = app.cron_settings.edit_draft.schedule_revision + 1;
                    let add_revision = app.cron_settings.add_draft.schedule_revision + 1;
                    app.cron_settings.edit_draft = Default::default();
                    app.cron_settings.add_draft = Default::default();
                    app.cron_settings.edit_draft.schedule_revision = edit_revision;
                    app.cron_settings.add_draft.schedule_revision = add_revision;
                    app.cron_settings.jobs_loading = true;
                    Task::batch([refresh_cron_jobs_task(app), toast])
                }
                Err(err) => {
                    app.cron_settings.save_error_translation = None;
                    app.cron_settings.save_error = Some(err.clone());
                    app.show_error_toast(err)
                }
            }
        }
        SettingsMessage::CronJobMutationCompleted(result) => match result {
            Ok(message) => {
                app.cron_settings.action_status = Some(message.clone());
                app.cron_settings.jobs_loading = true;
                Task::batch([refresh_cron_jobs_task(app), app.show_success_toast(message)])
            }
            Err(error) => app.show_error_toast(error),
        },
        SettingsMessage::CronSave => persist_cron_settings(app),
        SettingsMessage::CronHelpOpen => {
            app.cron_settings.list_menu = None;
            app.cron_settings.show_help_modal = true;
            Task::none()
        }
        SettingsMessage::CronHelpClose => {
            app.cron_settings.show_help_modal = false;
            Task::none()
        }
        _ => Task::none(),
    }
}

fn update_list(app: &mut Inputs<'_>, action: ListMessage) -> Task<Message> {
    let state = &mut app.cron_settings;
    match action {
        ListMessage::SearchToggled => {
            state.show_job_search = !state.show_job_search;
            if state.show_job_search {
                return iced::widget::operation::focus("cron-jobs-search");
            }
            state.job_search.clear();
            state.prune_selected_jobs();
        }
        ListMessage::SearchChanged(query) => {
            state.job_search = query;
            state.prune_selected_jobs();
        }
        ListMessage::KindChanged(kind) => {
            state.kind_filter = kind;
            state.list_menu = None;
            state.prune_selected_jobs();
        }
        ListMessage::MenuChanged(menu) => {
            state.list_menu = menu;
            if state.list_menu.is_some() {
                return iced::advanced::widget::operate(
                    iced::advanced::widget::operation::focusable::unfocus(),
                );
            }
        }
        ListMessage::HoverChanged(id, entered) => {
            if entered {
                state.hovered_job_id = Some(id);
            } else if state.hovered_job_id.as_ref() == Some(&id) {
                state.hovered_job_id = None;
            }
        }
        ListMessage::OpenHistory(id) => {
            state.list_menu = None;
            state.open_job_id = None;
            state.active_tab = CronSettingsTab::History;
            state.save_error = None;
            state.save_error_translation = None;
            state.action_status = None;
            return Task::done(Message::Settings(SettingsMessage::CronHistory(HistoryMessage::ForJob(id))));
        }
        ListMessage::Duplicate(id) => {
            if state.show_add_modal || state.editing_job_id.is_some() {
                return Task::none();
            }
            let task = update(app, SettingsMessage::CronJobEditStarted(id.clone()));
            let state = &mut app.cron_settings;
            if state.editing_job_id.as_ref() == Some(&id) {
                let mut copy = std::mem::take(&mut state.edit_draft);
                state.edit_draft.schedule_revision = copy.schedule_revision + 1;
                copy.schedule_revision = state.add_draft.schedule_revision + 1;
                // A configured webhook belongs to the original job only.
                copy.delivery_webhook_configured = false;
                state.add_draft = copy;
                state.editing_job_id = None;
                state.show_add_modal = true;
                state.date_time_picker = None;
            }
            return task;
        }
        ListMessage::OpenTask(id) => {
            state.list_menu = None;
            if state.jobs.iter().any(|job| job.id == id) {
                state.open_job_id = Some(id);
            }
        }
        ListMessage::CloseTask => state.open_job_id = None,
        ListMessage::CancelDelete => state.delete_target = None,
        ListMessage::ConfirmDelete => {
            let Some(target) = state.delete_target.take() else {
                return Task::none();
            };
            if state.deleting_jobs {
                return Task::none();
            }
            state.deleting_jobs = true;
            state.save_error = None;
            state.save_error_translation = None;
            state.action_status = None;
            let client = app.client.clone();
            return Task::perform(async move {
                match target {
                    CronDeleteTarget::Job(id) => delete_cron_job_async(client, id)
                        .await.map(|()| "定时任务已删除".to_owned()),
                    CronDeleteTarget::Batch(ids) => delete_cron_jobs_async(client, ids)
                        .await.map(|()| "选中的定时任务已删除".to_owned()),
                }
            }, |result| Message::Settings(SettingsMessage::CronList(ListMessage::DeleteCompleted(result))));
        }
        ListMessage::DeleteCompleted(result) => {
            state.deleting_jobs = false;
            state.jobs_loading = true;
            let refresh = refresh_cron_jobs_task(app);
            let feedback = match result {
                Ok(message) => app.show_success_toast(message),
                Err(error) => app.show_error_toast(error),
            };
            return Task::batch([refresh, feedback]);
        }
        ListMessage::RunNow(id) => {
            if state.run_requests.contains(&id) || !state.jobs.iter().any(|job| job.id == id) {
                return Task::none();
            }
            state.run_requests.push(id.clone());
            let client = app.client.clone();
            let job_id = id.clone();
            return Task::perform(async move {
                gateway_cron::GatewayCronClient::new(client?.transport().clone())
                    .cron_job_run(&job_id).await
            }, move |result| Message::Settings(SettingsMessage::CronList(ListMessage::RunAccepted(id, result))));
        }
        ListMessage::RunAccepted(id, result) => {
            state.run_requests.retain(|job_id| job_id != &id);
            return match result {
                Ok(()) => app.show_success_toast("已提交定时任务运行"),
                Err(error) => app.show_error_toast(error),
            };
        }
    }
    Task::none()
}

pub fn refresh_run_history_locale(
    state: &mut crate::state::CronSettingsState,
    locale: config_ui::DesktopLocale,
    timezone: runtime_time::zones::NamedTimeZone,
) {
    let text = format_run_history_text(locale, timezone, &state.runs_modal);
    state.runs_modal_editor = text_editor::Content::with_text(&text);
}

pub fn refresh_system_timezone(
    state: &mut crate::state::CronSettingsState,
    locale: config_ui::DesktopLocale,
    timezone: runtime_time::zones::NamedTimeZone,
) {
    if state.runs_modal_job_id.is_some() {
        refresh_run_history_locale(state, locale, timezone);
    }
    let timezone = timezone.name();
    let draft = if state.editing_job_id.is_some() {
        &mut state.edit_draft
    } else if state.show_add_modal {
        &mut state.add_draft
    } else {
        return;
    };
    let Some(schedule) = &mut draft.schedule_draft else { return };
    if schedule.timezone == timezone {
        return;
    }
    schedule.timezone = timezone.to_owned();
    let schedule_error = draft.schedule_error.take();
    invalidate_schedule(draft);
    draft.schedule_error = schedule_error;
    draft.editor_picker = None;
    state.date_time_picker = None;
}

fn validate_modal_payload(
    draft: &CronJobDraft,
    catalog: Option<&Result<CronExecutionCatalog, String>>,
) -> Result<(), String> {
    if draft.job_type == CronAddJobType::Agent && draft.acp_native_selection.is_some() {
        let context = CronExecutionCatalog::model_context(catalog, draft.acp_agent.trim());
        let picker = &draft.model_picker;
        if draft.acp_model_source != Some(AcpModelSource::CliLocal)
            || picker.acp_native_selection() != draft.acp_native_selection.as_ref()
            || !picker.can_submit(context)
        {
            return Err("原生选项待确认".into());
        }
    }
    if draft.full_access_confirmation {
        return Err("请先确认或取消完全访问授权".into());
    }
    match draft.job_type {
        CronAddJobType::Agent
            if draft.acp_model_source == Some(AcpModelSource::SessionModel)
                && draft.model.trim().is_empty() =>
        {
            return Err("请选择模型".into());
        }
        CronAddJobType::Shell if draft.command.trim().is_empty() => {
            return Err("请输入执行命令".into());
        }
        CronAddJobType::Agent if draft.prompt.trim().is_empty() => {
            return Err("请输入 Agent 提示词".into());
        }
        _ => {}
    }
    Ok(())
}

pub struct Inputs<'a> {
pub cron_settings: &'a mut crate::state::CronSettingsState,
 pub desktop_locale: config_ui::DesktopLocale,
 pub system_timezone: runtime_time::zones::NamedTimeZone,
 pub client: Result<vw_gateway_client::GatewayClient, String>,
 pub notices: &'a mut Vec<Notice>,
 pub config: &'a ConfigAccess,
}
pub enum Notice { Error(String), Success(String) }
impl Inputs<'_> {
 pub(super) fn show_error_toast(&mut self, text: impl Into<String>) -> Task<Message> {
     let text = text.into();
     self.notices.push(Notice::Error(desktop_i18n::settings::message(desktop_i18n::I18n::new(self.desktop_locale), &text)));
     Task::none()
 }
 fn show_success_toast(&mut self, text: impl Into<String>) -> Task<Message> {
     let text = text.into();
     self.notices.push(Notice::Success(desktop_i18n::settings::message(desktop_i18n::I18n::new(self.desktop_locale), &text)));
     Task::none()
 }
}
