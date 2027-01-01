use super::*;
use crate::message::SettingsMessage as S;
use crate::state::{CronEditorPicker as Picker, CronEditorPickerAction as Action, CronJobDraft};
use desktop_chat_input::input_panel::{
    composer::{Composer, ComposerAppearance},
    layout::composer_surface,
    panel::{selected_context_card, selected_context_summary},
    quick_messages::{WorkspacePicker, workspace_picker},
    send_controls::permission_mode,
    surface_styles::chat_editor_style,
};
use iced::Padding;

pub(super) fn view<'a>(
    app: &ViewData<'a>,
    draft: &'a CronJobDraft,
    editing: bool,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let action = move |action| Message::Settings(S::CronEditorPickerChanged { editing, action });
    let close = action(Action::Close);
    let project = draft.project_path.trim();
    let project_open = draft.editor_picker == Some(Picker::Project);
    let workspace = workspace_picker(
        WorkspacePicker {
            i18n,
            projects: app.recent_projects,
            project_labels: app.recent_project_labels,
            project_style: app.workspace_project_style.clone(),
            selected: (!project.is_empty()).then_some(project),
            current: app.project_path,
            query: &draft.editor_picker_query,
            open: project_open,
            within_window: true,
        },
        if project_open { close.clone() } else { action(Action::Open(Picker::Project)) },
        close.clone(),
        move |query| action(Action::Search(query)),
        |path| action(Action::ProjectSelected(path)),
        (!project.is_empty()).then(|| action(Action::ProjectSelected(String::new()))),
        (!cfg!(target_arch = "wasm32")).then(|| action(Action::BrowseProject)),
    );
    let shell = draft.job_type == CronAddJobType::Shell;
    let editor = if shell {
        settings_text_editor(&draft.command_editor)
            .placeholder(i18n.__("Shell 命令"))
            .on_action(|action| Message::Settings(S::CronJobEditCommandEditorAction(action)))
    } else {
        settings_text_editor(&draft.prompt_editor)
            .placeholder(i18n.__("添加提示词"))
            .on_action(|action| Message::Settings(S::CronJobEditPromptEditorAction(action)))
    };
    let editor = container(
        desktop_ui_controls::selectable_text::with_text_area_menu(
            i18n,
            if shell { &draft.command_editor } else { &draft.prompt_editor },
            editor.height(Length::Fixed(120.0)).style(|theme, _| chat_editor_style(theme, false, None)),
        ),
    )
    .padding(Padding::from(5).bottom(if shell { 5 } else { 0 }));
    if shell {
        return composer_surface(
            editor,
            Some(container(workspace).padding([4, 10]).into()),
            false,
            Default::default(),
            None,
        )
        .into();
    }

    let open = draft.editor_picker == Some(Picker::Permission);
    let permission = permission_mode(
        i18n,
        !draft.submitting,
        draft.full_access,
        open,
        if open { close.clone() } else { action(Action::Open(Picker::Permission)) },
        close,
        action(Action::PermissionSelected(!draft.full_access)),
    );
    let mut composer = Composer::new(editor.into(), ComposerAppearance::default());
    composer.context = vec![workspace, permission];
    composer.toolbar = super::composer_picker::controls(app, draft, editing);
    let skill_names = draft
        .skills
        .iter()
        .map(|id| {
            app.skills.iter().find(|skill| &skill.id == id).map_or(id, |skill| &skill.label).clone()
        })
        .collect::<Vec<_>>();
    let tools = draft.tool_ids.as_deref().unwrap_or_default().iter()
        .map(|id| desktop_chat_tools::state::localized_tool_name(i18n, id))
        .collect::<Vec<_>>();
    let picker = if tools.is_empty() { Picker::Skills } else { Picker::Tools };
    composer.context_card = selected_context_summary(i18n, &tools, &skill_names, &[]).map(|summary| {
        selected_context_card(
            i18n,
            summary,
            &composer.appearance.chrome,
            action(Action::Open(picker)),
            action(Action::ClearReferences),
        )
    });
    composer.view().into()
}
